//! GPU utilisation and VRAM sampling through the D3DKMT adapter API.

use super::*;

pub(super) const QS_TYPE_ADAPTER: u32 = 0;
pub(super) const QS_TYPE_SEGMENT: u32 = 3;
pub(super) const QS_TYPE_NODE: u32 = 5;
pub(super) const QS_RESULT_OFFSET: usize = if cfg!(target_pointer_width = "64") {
    24
} else {
    16
};
pub(super) const QS_INPUT_OFFSET: usize = QS_RESULT_OFFSET + 776;
pub(super) const KMTQAITYPE_ADAPTERTYPE: u32 = 15;
pub(super) const MAX_D3DKMT_ENTRIES: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct AdapterLuid {
    pub(super) low: u32,
    pub(super) high: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct D3dKmtAdapterInfo {
    handle: u32,
    luid: AdapterLuid,
    num_sources: u32,
    present_move_preferred: i32,
}

#[repr(C)]
pub(super) struct D3dKmtEnumAdapters2 {
    num_adapters: u32,
    adapters: *mut D3dKmtAdapterInfo,
}

#[repr(C)]
pub(super) struct D3dKmtCloseAdapter {
    handle: u32,
}

#[repr(C)]
pub(super) struct D3dKmtQueryAdapterInfo {
    handle: u32,
    kind: u32,
    data: *mut std::ffi::c_void,
    data_size: u32,
}

pub(super) struct GdiLibrary(HMODULE);

impl Drop for GdiLibrary {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

pub(super) struct D3dKmtApi {
    _library: GdiLibrary,
    enum_adapters: unsafe extern "system" fn(*mut D3dKmtEnumAdapters2) -> i32,
    close_adapter: unsafe extern "system" fn(*const D3dKmtCloseAdapter) -> i32,
    query_adapter_info: unsafe extern "system" fn(*const D3dKmtQueryAdapterInfo) -> i32,
    query_statistics: unsafe extern "system" fn(*mut std::ffi::c_void) -> i32,
}

impl D3dKmtApi {
    #[allow(clippy::missing_transmute_annotations)]
    pub(super) unsafe fn load() -> Option<Self> {
        let library =
            GdiLibrary(LoadLibraryExW(w!("gdi32.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?);
        let handle = library.0;
        Some(Self {
            _library: library,
            enum_adapters: std::mem::transmute(GetProcAddress(handle, s!("D3DKMTEnumAdapters2"))?),
            close_adapter: std::mem::transmute(GetProcAddress(handle, s!("D3DKMTCloseAdapter"))?),
            query_adapter_info: std::mem::transmute(GetProcAddress(
                handle,
                s!("D3DKMTQueryAdapterInfo"),
            )?),
            query_statistics: std::mem::transmute(GetProcAddress(
                handle,
                s!("D3DKMTQueryStatistics"),
            )?),
        })
    }

    pub(super) unsafe fn query_stat(
        &self,
        luid: AdapterLuid,
        kind: u32,
        input: u32,
    ) -> Option<[u8; 1024]> {
        let mut aligned = [0_u64; 128];
        let buf = std::slice::from_raw_parts_mut(aligned.as_mut_ptr().cast::<u8>(), 1024);
        buf[0..4].copy_from_slice(&kind.to_le_bytes());
        buf[4..8].copy_from_slice(&luid.low.to_le_bytes());
        buf[8..12].copy_from_slice(&luid.high.to_le_bytes());
        buf[QS_INPUT_OFFSET..QS_INPUT_OFFSET + 4].copy_from_slice(&input.to_le_bytes());
        let status = (self.query_statistics)(buf.as_mut_ptr().cast());
        if status != 0 {
            return None;
        }
        let mut out = [0_u8; 1024];
        out.copy_from_slice(buf);
        Some(out)
    }
}

pub(super) struct GpuAdapter {
    luid: AdapterLuid,
    segments: u32,
    nodes: u32,
    prev_running: Vec<i64>,
}

pub(super) struct GpuQuery {
    api: D3dKmtApi,
    adapters: Vec<GpuAdapter>,
    last_sample: Instant,
}

pub(super) fn gpu_node_utilization(prev: i64, next: i64, elapsed_100ns: f64) -> Option<f32> {
    if elapsed_100ns <= 0. || next < prev {
        return None;
    }
    let busy = (next - prev) as f64;
    Some(((busy / elapsed_100ns) * 100.).clamp(0., 100.) as f32)
}

pub(super) const ADAPTER_RENDER_SUPPORTED: u32 = 0x1;
pub(super) const ADAPTER_SOFTWARE_DEVICE: u32 = 0x4;
pub(super) const ADAPTER_HYBRID_DISCRETE: u32 = 0x10;

pub(super) fn select_poll_luids(candidates: &[(AdapterLuid, u32)]) -> Vec<AdapterLuid> {
    // Polling a sleeping HybridDiscrete dGPU via D3DKMTQueryStatistics wakes it out of
    // D3cold across PCIe and stalls DWM system-wide on hybrid laptops; prefer non-hybrid GPUs.
    let mut primary = Vec::new();
    let mut hybrid_discrete = Vec::new();
    for &(luid, atype) in candidates {
        let render = (atype & ADAPTER_RENDER_SUPPORTED) != 0;
        let software = (atype & ADAPTER_SOFTWARE_DEVICE) != 0;
        if !render || software {
            continue;
        }
        let target = if (atype & ADAPTER_HYBRID_DISCRETE) != 0 {
            &mut hybrid_discrete
        } else {
            &mut primary
        };
        if !target.contains(&luid) {
            target.push(luid);
        }
    }
    if primary.is_empty() {
        hybrid_discrete
    } else {
        primary
    }
}

impl GpuQuery {
    pub(super) fn open() -> Option<Self> {
        unsafe {
            let api = D3dKmtApi::load()?;
            let mut probe = D3dKmtEnumAdapters2 {
                num_adapters: 0,
                adapters: std::ptr::null_mut(),
            };
            if (api.enum_adapters)(&mut probe) != 0 || probe.num_adapters == 0 {
                return None;
            }
            let count = (probe.num_adapters as usize).min(MAX_D3DKMT_ENTRIES);
            let mut raw = vec![D3dKmtAdapterInfo::default(); count];
            let mut fetch = D3dKmtEnumAdapters2 {
                num_adapters: count as u32,
                adapters: raw.as_mut_ptr(),
            };
            if (api.enum_adapters)(&mut fetch) != 0 {
                return None;
            }
            raw.truncate((fetch.num_adapters as usize).min(count));

            let mut candidates = Vec::with_capacity(raw.len());
            for info in raw {
                let mut atype = 0_u32;
                let req = D3dKmtQueryAdapterInfo {
                    handle: info.handle,
                    kind: KMTQAITYPE_ADAPTERTYPE,
                    data: (&mut atype as *mut u32).cast(),
                    data_size: std::mem::size_of::<u32>() as u32,
                };
                let ok = (api.query_adapter_info)(&req) == 0;
                (api.close_adapter)(&D3dKmtCloseAdapter {
                    handle: info.handle,
                });
                if ok {
                    candidates.push((info.luid, atype));
                }
            }

            let mut adapters = Vec::new();
            for luid in select_poll_luids(&candidates) {
                let Some(stat) = api.query_stat(luid, QS_TYPE_ADAPTER, 0) else {
                    continue;
                };
                let segments = u32::from_le_bytes(
                    stat[QS_RESULT_OFFSET..QS_RESULT_OFFSET + 4]
                        .try_into()
                        .unwrap_or_default(),
                )
                .min(MAX_D3DKMT_ENTRIES as u32);
                let nodes = u32::from_le_bytes(
                    stat[QS_RESULT_OFFSET + 4..QS_RESULT_OFFSET + 8]
                        .try_into()
                        .unwrap_or_default(),
                )
                .min(MAX_D3DKMT_ENTRIES as u32);
                let mut prev_running = Vec::with_capacity(nodes as usize);
                for node in 0..nodes {
                    let running = api
                        .query_stat(luid, QS_TYPE_NODE, node)
                        .map(|buf| {
                            i64::from_le_bytes(
                                buf[QS_RESULT_OFFSET..QS_RESULT_OFFSET + 8]
                                    .try_into()
                                    .unwrap_or_default(),
                            )
                        })
                        .unwrap_or(0);
                    prev_running.push(running);
                }
                adapters.push(GpuAdapter {
                    luid,
                    segments,
                    nodes,
                    prev_running,
                });
            }
            (!adapters.is_empty()).then(|| Self {
                api,
                adapters,
                last_sample: Instant::now(),
            })
        }
    }

    pub(super) fn sample(&mut self, include_vram: bool) -> (Option<f32>, Option<u64>) {
        let now = Instant::now();
        let elapsed_100ns =
            now.saturating_duration_since(self.last_sample).as_nanos() as f64 / 100.;
        self.last_sample = now;

        let mut max_util: Option<f32> = None;
        let mut dedicated_vram: u64 = 0;

        unsafe {
            for adapter in &mut self.adapters {
                for node in 0..adapter.nodes {
                    let Some(buf) = self.api.query_stat(adapter.luid, QS_TYPE_NODE, node) else {
                        continue;
                    };
                    let running = i64::from_le_bytes(
                        buf[QS_RESULT_OFFSET..QS_RESULT_OFFSET + 8]
                            .try_into()
                            .unwrap_or_default(),
                    );
                    let slot = &mut adapter.prev_running[node as usize];
                    if let Some(pct) = gpu_node_utilization(*slot, running, elapsed_100ns) {
                        max_util = Some(max_util.map_or(pct, |cur| cur.max(pct)));
                    }
                    *slot = running;
                }
                if include_vram {
                    for seg in 0..adapter.segments {
                        let Some(buf) = self.api.query_stat(adapter.luid, QS_TYPE_SEGMENT, seg)
                        else {
                            continue;
                        };
                        let committed = u64::from_le_bytes(
                            buf[QS_RESULT_OFFSET + 8..QS_RESULT_OFFSET + 16]
                                .try_into()
                                .unwrap_or_default(),
                        );
                        let aperture = u32::from_le_bytes(
                            buf[QS_RESULT_OFFSET + 40..QS_RESULT_OFFSET + 44]
                                .try_into()
                                .unwrap_or_default(),
                        );
                        let flags = u32::from_le_bytes(
                            buf[QS_RESULT_OFFSET + 44..QS_RESULT_OFFSET + 48]
                                .try_into()
                                .unwrap_or_default(),
                        );
                        let sysmem = aperture != 0 || ((flags >> 6) & 1) != 0;
                        if !sysmem {
                            dedicated_vram = dedicated_vram.saturating_add(committed);
                        }
                    }
                }
            }
        }
        let vram = (include_vram && dedicated_vram >= MIB).then_some(dedicated_vram);
        (max_util, vram)
    }
}
