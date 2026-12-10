use crate::{Action, Canvas, INK, MUTED, Settings, Window, i18n, motion, power, render, surface};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME, FreeLibrary, HMODULE, NO_ERROR},
        NetworkManagement::{
            IpHelper::{
                FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_TABLE2,
            },
            Ndis::IfOperStatusUp,
        },
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            ProcessStatus::{
                K32EnumProcesses, K32GetPerformanceInfo, K32GetProcessMemoryInfo,
                PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS,
            },
            Threading::{
                GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
    core::{HSTRING, PWSTR, s, w},
};

mod draw;
mod gpu;
use gpu::*;

pub(super) const PAGE: usize = 7;
pub(super) const COMPACT_CLIENT_WIDTH: i32 = 550;
pub(super) const CPU_COLOR: u32 = 0x75e6ba;
const NET_COLOR: u32 = 0x5cb8d1;
const COLORS: [u32; 3] = [CPU_COLOR, 0x9da9d8, 0xb4a0d8];
const HIGH_LOAD: f32 = 85.;
const HIGH_LOAD_COLOR: u32 = 0xe5a95c;
const BADGE_GLASS_MUTED: u32 = 0xc7d0dc;
const BADGE_GLASS_TRACK: u32 = 0x2effffff;
const BADGE_GLASS_DIVIDER: u32 = 0x2affffff;
const TRACK_COLOR: u32 = 0x202530;
const DIVIDER_COLOR: u32 = 0x24272c;
const METRICS: [&str; 3] = ["CPU", "RAM", "GPU"];
const HISTORY: usize = 30;
const KIB: f64 = 1024.;
const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
type Bounds = (f32, f32, f32, f32);
type Usage = [Option<f32>; 3];

#[derive(Clone, Copy, Default)]
struct NetworkStats {
    down_bps: f64,
    up_bps: f64,
}

impl NetworkStats {
    fn total_bps(self) -> f64 {
        self.down_bps + self.up_bps
    }
}

#[derive(Clone, Copy, Default)]
struct MemoryStats {
    percent: Option<f32>,
    used_bytes: u64,
    total_bytes: u64,
    available_bytes: u64,
    commit_used_bytes: u64,
    commit_limit_bytes: u64,
    process_count: u32,
    thread_count: u32,
    handle_count: u32,
}

#[derive(Clone, Copy)]
struct DiskStats {
    drive: char,
    free_bytes: u64,
    total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ProcessGroup {
    name: String,
    bytes: u64,
    count: usize,
}

pub(super) struct Badges {
    pub net: Bounds,
    pub cpu: Bounds,
    pub memory: Bounds,
}

impl Badges {
    pub fn new(outline: render::ShellOutline) -> Self {
        let h = 28.;
        let y = (outline.height - h) / 2.;
        let cpu_x = outline.offset - 6. - h;
        Self {
            net: (cpu_x - 6. - h, y, h, h),
            cpu: (cpu_x, y, h, h),
            memory: (outline.offset + outline.width + 6., y, 108., h),
        }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        [self.net, self.cpu, self.memory]
            .into_iter()
            .any(|(left, top, w, h)| {
                let (x, y) = (x as f32, y as f32);
                x >= left.floor() - 1.
                    && x <= (left + w).ceil()
                    && y >= top.floor() - 1.
                    && y <= (top + h).ceil()
            })
    }
}

#[derive(Default)]
pub(super) struct Monitor {
    worker: Option<Worker>,
    history: VecDeque<Usage>,
    net_history: VecDeque<Option<NetworkStats>>,
    processes: Vec<ProcessGroup>,
    processes_loaded: bool,
    memory: Option<MemoryStats>,
    vram_bytes: Option<u64>,
    disk: Option<DiskStats>,
    battery: Option<power::Battery>,
    logical_cores: usize,
    pub(super) notice: bool,
}

struct Worker {
    data: Receiver<Reading>,
    _stop: mpsc::Sender<()>,
    process_details: Arc<AtomicBool>,
}

struct Reading {
    usage: Usage,
    network: Option<NetworkStats>,
    memory: Option<MemoryStats>,
    vram_bytes: Option<u64>,
    disk: Option<DiskStats>,
    battery: Option<power::Battery>,
    processes: Option<Vec<ProcessGroup>>,
}

impl Monitor {
    pub fn poll(&mut self, page_visible: bool, compact_enabled: bool) -> bool {
        if !page_visible && !compact_enabled {
            self.worker = None;
            self.history.clear();
            self.net_history.clear();
            self.processes.clear();
            self.processes_loaded = false;
            self.memory = None;
            self.vram_bytes = None;
            self.disk = None;
            self.battery = None;
            return false;
        }
        if self.logical_cores == 0 {
            self.logical_cores = std::thread::available_parallelism()
                .map(usize::from)
                .unwrap_or(0);
        }
        if self.worker.is_none() {
            self.worker = Worker::start(page_visible);
        }
        let Some(worker) = &self.worker else {
            return false;
        };
        worker.process_details.store(page_visible, Relaxed);
        let Ok(reading) = worker.data.try_recv() else {
            return false;
        };
        let prev_rounded = self.usage().map(|v| v.map(|n| n.round() as u32));
        let prev_net = self.network().map(NetworkStats::total_bps);
        let prev_net_label = format_speed_compact(prev_net);
        let prev_net_ring = net_ring_percent(prev_net).map(|v| v.round() as u32);
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(reading.usage);
        if self.net_history.len() == HISTORY {
            self.net_history.pop_front();
        }
        self.net_history.push_back(reading.network);
        if let Some(memory) = reading.memory {
            self.memory = Some(memory);
        }
        if reading.vram_bytes.is_some() {
            self.vram_bytes = reading.vram_bytes;
        }
        if let Some(disk) = reading.disk {
            self.disk = Some(disk);
        }
        if reading.battery.is_some() {
            self.battery = reading.battery;
        }
        if let Some(processes) = reading.processes {
            self.processes = processes;
            self.processes_loaded = true;
        }
        if !page_visible {
            let next_rounded = reading.usage.map(|v| v.map(|n| n.round() as u32));
            let next_net = reading.network.map(NetworkStats::total_bps);
            let next_net_label = format_speed_compact(next_net);
            let next_net_ring = net_ring_percent(next_net).map(|v| v.round() as u32);
            return next_rounded != prev_rounded
                || next_net_label != prev_net_label
                || next_net_ring != prev_net_ring;
        }
        true
    }

    fn usage(&self) -> Usage {
        self.history.back().copied().unwrap_or_default()
    }

    fn network(&self) -> Option<NetworkStats> {
        self.net_history.back().copied().flatten()
    }

    fn peak(&self, index: usize) -> Option<f32> {
        self.history
            .iter()
            .filter_map(|sample| sample[index])
            .reduce(f32::max)
    }

    fn peak_network_bps(&self) -> f64 {
        self.net_history
            .iter()
            .filter_map(|sample| sample.map(NetworkStats::total_bps))
            .fold(0., f64::max)
    }

    pub(crate) fn populate_now(&mut self) {
        self.logical_cores = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(0);
        let first_cpu = cpu_times();
        let mut gpu = GpuQuery::open();
        let mut net = NetQuery::open();
        let mem = memory_snapshot();
        self.memory = mem;
        self.disk = disk_snapshot();
        self.battery = power::Battery::read().filter(|b| b.percent.is_some());
        self.processes = top_processes();
        self.processes_loaded = true;
        std::thread::sleep(Duration::from_millis(120));
        let cpu = cpu_usage(first_cpu, cpu_times());
        let (gpu_util, vram) = gpu.as_mut().map_or((None, None), |q| q.sample(true));
        let network = net.sample();
        self.vram_bytes = vram;
        self.history.clear();
        self.history
            .push_back([cpu, mem.and_then(|m| m.percent), gpu_util]);
        self.net_history.clear();
        self.net_history.push_back(network);
    }

    #[cfg(test)]
    pub(crate) fn with_usage(usage: Usage) -> Self {
        let mut monitor = Self::default();
        monitor.history.push_back(usage);
        monitor
    }

    #[cfg(test)]
    pub(crate) fn with_network(mut self, down_bps: f64, up_bps: f64) -> Self {
        self.net_history
            .push_back(Some(NetworkStats { down_bps, up_bps }));
        self
    }

    #[cfg(test)]
    pub unsafe fn draw_badges(&self, c: &Canvas, badges: Badges) {
        unsafe { self.draw_badges_glass(c, badges, 0., 1.) }
    }

    pub unsafe fn draw_badges_glass(
        &self,
        c: &Canvas,
        badges: Badges,
        glass: f32,
        glass_alpha: f32,
    ) {
        let glass = glass.clamp(0., 1.);
        let muted_ink = motion::mix(MUTED, BADGE_GLASS_MUTED, glass);
        let track_ink = if glass > 0.001 {
            BADGE_GLASS_TRACK
        } else {
            TRACK_COLOR
        };
        let divider_ink = if glass > 0.001 {
            BADGE_GLASS_DIVIDER
        } else {
            DIVIDER_COLOR
        };
        let [cpu, ram, gpu] = self.usage();
        let net_total = self.network().map(NetworkStats::total_bps);
        let (nx, ny, nw, nh) = badges.net;
        c.compact_glass_capsule(badges.net, nh / 2., glass, glass_alpha);
        let net_center = (nx + nw / 2., ny + nh / 2.);
        let net_ring = net_ring_percent(net_total);
        draw_ring_tracked(c, net_ring, NET_COLOR, track_ink, |t| {
            let angle = std::f32::consts::TAU * t;
            (
                net_center.0 + 11.8 * angle.sin(),
                net_center.1 - 11.8 * angle.cos(),
            )
        });
        let (net_val, net_unit) = format_speed_compact(net_total);
        let net_val_size = if net_val.len() >= 3 { 7.2 } else { 8.0 };
        c.design_text(
            &net_val,
            (nx + 2.5, ny + 5.2, nw - 5., 10.5),
            (net_val_size, 700, render::DESIGN_CENTERED),
            if net_total.is_some() { INK } else { muted_ink },
        );
        let active_net_unit = motion::mix(NET_COLOR, 0x9be6f8, 0.38 * glass);
        c.design_text(
            net_unit,
            (nx + 3., ny + 14.4, nw - 6., 8.5),
            (5.6, 700, render::DESIGN_CENTERED),
            if net_total.is_some_and(|v| v >= 1.) {
                active_net_unit
            } else {
                muted_ink
            },
        );

        let (x, y, w, h) = badges.cpu;
        c.compact_glass_capsule(badges.cpu, h / 2., glass, glass_alpha);
        let center = (x + w / 2., y + h / 2.);
        let cpu_ring = metric_color(cpu, COLORS[0]);
        draw_ring_tracked(c, cpu, cpu_ring, track_ink, |t| {
            let angle = std::f32::consts::TAU * t;
            (center.0 + 11.8 * angle.sin(), center.1 - 11.8 * angle.cos())
        });
        let cpu_label = percent(cpu);
        let cpu_size = if cpu_label.len() >= 4 { 7.5 } else { 8.5 };
        c.design_text(
            &cpu_label,
            badges.cpu,
            (cpu_size, 700, render::DESIGN_CENTERED),
            if cpu.is_some() { INK } else { muted_ink },
        );

        let (x, y, w, h) = badges.memory;
        c.compact_glass_capsule(badges.memory, h / 2., glass, glass_alpha);
        let half = w / 2.;
        let baseline = y + 13.8;
        let bar_w = 34.;
        let bar_h = 2.;
        let bar_y = y + 18.3;
        for (index, usage) in [ram, gpu].into_iter().enumerate() {
            let slot_x = if index == 0 { x + 7.5 } else { x + half + 4.5 };
            let slot_w = half - 12.;
            let label = METRICS[index + 1];
            let value = percent(usage);
            let label_style = (7., 600, 0);
            let value_size = if value.len() >= 4 { 7.8 } else { 8.5 };
            let value_style = (value_size, 700, 0);
            let label_w = c.design_measure(label, slot_w, label_style).0;
            let value_w = c.design_measure(&value, slot_w, value_style).0;
            let gap = (slot_w - label_w - value_w).clamp(1.5, 2.5);
            let total_w = (label_w + gap + value_w).min(slot_w);
            let text_x = slot_x + ((slot_w - total_w) / 2.).max(0.);
            c.design_text(
                label,
                (text_x, baseline - 7. * 1.1, label_w + 1., 7. * 1.6),
                label_style,
                muted_ink,
            );
            c.design_text(
                &value,
                (
                    text_x + label_w + gap,
                    baseline - value_size * 1.1,
                    value_w + 1.,
                    value_size * 1.6,
                ),
                value_style,
                if usage.is_some() { INK } else { muted_ink },
            );

            let bar_x = slot_x + (slot_w - bar_w) / 2.;
            draw_bar_tracked(
                c,
                (bar_x, bar_y, bar_w, bar_h),
                usage,
                COLORS[index + 1],
                track_ink,
            );
        }
        c.line((x + half, y + 8.), (x + half, y + h - 8.), 1., divider_ink);
    }
}

impl Worker {
    fn start(page_visible: bool) -> Option<Self> {
        let (sender, data) = mpsc::sync_channel(1);
        let (stop, cancelled) = mpsc::channel::<()>();
        let process_details = Arc::new(AtomicBool::new(page_visible));
        let details = process_details.clone();
        std::thread::Builder::new()
            .name("horizon-monitor".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                // Publish RAM immediately. PDH initialization and process enumeration
                // can take longer, so they stay off the UI thread.
                let mut cpu = cpu_times();
                let mut net = NetQuery::open();
                let mem = memory_snapshot();
                let _ = sender.try_send(Reading {
                    usage: [None, mem.and_then(|m| m.percent), None],
                    network: None,
                    memory: mem,
                    vram_bytes: None,
                    disk: if page_visible { disk_snapshot() } else { None },
                    battery: if page_visible {
                        power::Battery::read().filter(|b| b.percent.is_some())
                    } else {
                        None
                    },
                    processes: None,
                });
                let mut gpu = GpuQuery::open();
                let mut process_wait = 0;
                let mut disk_wait = if page_visible { 15 } else { 0 };
                loop {
                    let wait = if details.load(Relaxed) {
                        Duration::from_secs(1)
                    } else {
                        Duration::from_secs(2)
                    };
                    if !matches!(
                        cancelled.recv_timeout(wait),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                    let next_cpu = cpu_times();
                    let network = net.sample();
                    let mem = memory_snapshot();
                    let visible = details.load(Relaxed);
                    let mut processes = None;
                    let mut disk = None;
                    let mut battery = None;
                    if visible {
                        if process_wait == 0 {
                            processes = Some(top_processes());
                            process_wait = 3;
                        }
                        process_wait -= 1;
                        if disk_wait == 0 {
                            disk = disk_snapshot();
                            disk_wait = 15;
                        }
                        disk_wait -= 1;
                        battery = power::Battery::read().filter(|b| b.percent.is_some());
                    } else {
                        process_wait = 0;
                        disk_wait = 0;
                    }
                    let (gpu_util, vram_bytes) = gpu
                        .as_mut()
                        .map_or((None, None), |query| query.sample(visible));
                    let reading = Reading {
                        usage: [
                            cpu_usage(cpu, next_cpu),
                            mem.and_then(|m| m.percent),
                            gpu_util,
                        ],
                        network,
                        memory: mem,
                        vram_bytes,
                        disk,
                        battery,
                        processes,
                    };
                    cpu = next_cpu;
                    if let Err(mpsc::TrySendError::Disconnected(_)) = sender.try_send(reading) {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            data,
            _stop: stop,
            process_details,
        })
    }
}

fn cpu_times() -> Option<(u64, u64)> {
    unsafe {
        let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        Some((ticks(idle), ticks(kernel) + ticks(user)))
    }
}

fn cpu_usage(previous: Option<(u64, u64)>, next: Option<(u64, u64)>) -> Option<f32> {
    let (idle, total) = previous?;
    let (next_idle, next_total) = next?;
    let delta = next_total.checked_sub(total)?;
    let idle_delta = next_idle.checked_sub(idle)?;
    (delta > 0).then(|| 100. * delta.saturating_sub(idle_delta) as f32 / delta as f32)
}

#[derive(Clone, Copy)]
struct AdapterCounters {
    hardware: bool,
    filter: bool,
    active: bool,
    loopback_or_tunnel: bool,
    in_bytes: u64,
    out_bytes: u64,
}

fn sum_adapter_octets(adapters: &[AdapterCounters]) -> Option<(u64, u64)> {
    // Prefer physical hardware NICs so NDIS filter drivers and VPN virtual tunnels
    // do not double-count traffic already traversing the underlying Wi-Fi/Ethernet NIC.
    let mut hw = (0_u64, 0_u64, false);
    let mut fallback = (0_u64, 0_u64, false);
    for a in adapters {
        if !a.active || a.filter || a.loopback_or_tunnel {
            continue;
        }
        if a.hardware {
            hw.0 = hw.0.saturating_add(a.in_bytes);
            hw.1 = hw.1.saturating_add(a.out_bytes);
            hw.2 = true;
        } else {
            fallback.0 = fallback.0.saturating_add(a.in_bytes);
            fallback.1 = fallback.1.saturating_add(a.out_bytes);
            fallback.2 = true;
        }
    }
    if hw.2 {
        Some((hw.0, hw.1))
    } else if fallback.2 {
        Some((fallback.0, fallback.1))
    } else {
        None
    }
}

fn network_octets() -> Option<(u64, u64)> {
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table) != NO_ERROR || table.is_null() {
            return None;
        }
        let count = (*table).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), count);
        let mut adapters = Vec::with_capacity(count.min(32));
        for row in rows {
            let flags = row.InterfaceAndOperStatusFlags._bitfield;
            adapters.push(AdapterCounters {
                hardware: (flags & 0x01) != 0,
                filter: (flags & 0x02) != 0,
                active: row.OperStatus == IfOperStatusUp,
                loopback_or_tunnel: row.Type == IF_TYPE_SOFTWARE_LOOPBACK
                    || row.Type == IF_TYPE_TUNNEL,
                in_bytes: row.InOctets,
                out_bytes: row.OutOctets,
            });
        }
        FreeMibTable(table.cast());
        sum_adapter_octets(&adapters)
    }
}

fn network_rate(prev: (u64, u64), next: (u64, u64), elapsed_secs: f64) -> Option<NetworkStats> {
    if elapsed_secs <= 0.05 {
        return None;
    }
    let down = next.0.saturating_sub(prev.0) as f64 / elapsed_secs;
    let up = next.1.saturating_sub(prev.1) as f64 / elapsed_secs;
    Some(NetworkStats {
        down_bps: down,
        up_bps: up,
    })
}

struct NetQuery {
    last: Option<(u64, u64, Instant)>,
}

impl NetQuery {
    fn open() -> Self {
        Self {
            last: network_octets().map(|(rx, tx)| (rx, tx, Instant::now())),
        }
    }

    fn sample(&mut self) -> Option<NetworkStats> {
        let now = Instant::now();
        let Some((rx, tx)) = network_octets() else {
            self.last = None;
            return None;
        };
        let result = self.last.and_then(|(prev_rx, prev_tx, at)| {
            let elapsed = now.saturating_duration_since(at).as_secs_f64();
            network_rate((prev_rx, prev_tx), (rx, tx), elapsed)
        });
        self.last = Some((rx, tx, now));
        result
    }
}

fn net_ring_percent(bps: Option<f64>) -> Option<f32> {
    let bps = bps?;
    if bps < 1. {
        return Some(0.);
    }
    let score = (((bps / KIB).max(0.25).log10() + 0.6) / 5.6 * 100.).clamp(4., 100.);
    Some(score as f32)
}

fn format_speed_compact(bps: Option<f64>) -> (String, &'static str) {
    let Some(bps) = bps else {
        return ("—".into(), "NET");
    };
    if bps < 1. {
        return ("0".into(), "B/s");
    }
    if bps < KIB {
        return (format!("{bps:.0}"), "B/s");
    }
    let kb = bps / KIB;
    if kb < 999.5 {
        let text = if kb >= 10. {
            format!("{kb:.0}")
        } else {
            format!("{kb:.1}")
        };
        return (text, "KB");
    }
    let mb = bps / (KIB * KIB);
    if mb < 999.5 {
        let text = if mb >= 10. {
            format!("{mb:.0}")
        } else {
            format!("{mb:.1}")
        };
        return (text, "MB");
    }
    let gb = bps / (KIB * KIB * KIB);
    let text = if gb >= 10. {
        format!("{gb:.0}")
    } else {
        format!("{gb:.1}")
    };
    (text, "GB")
}

fn format_speed_parts(bps: Option<f64>) -> (String, &'static str) {
    let Some(bps) = bps else {
        return ("—".into(), "");
    };
    if bps < KIB {
        return (format!("{:.0}", bps.max(0.)), "B/s");
    }
    let kb = bps / KIB;
    if kb < 999.5 {
        let text = if kb >= 10. {
            format!("{kb:.0}")
        } else {
            format!("{kb:.1}")
        };
        return (text, "KB/s");
    }
    let mb = bps / (KIB * KIB);
    if mb < 999.5 {
        let text = if mb >= 100. {
            format!("{mb:.0}")
        } else {
            format!("{mb:.1}")
        };
        return (text, "MB/s");
    }
    let gb = bps / (KIB * KIB * KIB);
    (format!("{gb:.1}"), "GB/s")
}

fn format_speed(bps: f64) -> String {
    let (val, unit) = format_speed_parts(Some(bps));
    format!("{val} {unit}")
}

fn memory_snapshot() -> Option<MemoryStats> {
    let mut status = PERFORMANCE_INFORMATION::default();
    let size = std::mem::size_of_val(&status) as u32;
    status.cb = size;
    if !unsafe { K32GetPerformanceInfo(&mut status, size) }.as_bool() {
        return None;
    }
    let page = status.PageSize as u64;
    let total_bytes = (status.PhysicalTotal as u64).saturating_mul(page);
    let available_bytes = (status.PhysicalAvailable as u64).saturating_mul(page);
    let used_bytes = total_bytes.saturating_sub(available_bytes);
    let percent = (status.PhysicalTotal > 0).then(|| {
        100. * status
            .PhysicalTotal
            .saturating_sub(status.PhysicalAvailable) as f32
            / status.PhysicalTotal as f32
    });
    Some(MemoryStats {
        percent,
        used_bytes,
        total_bytes,
        available_bytes,
        commit_used_bytes: (status.CommitTotal as u64).saturating_mul(page),
        commit_limit_bytes: (status.CommitLimit as u64).saturating_mul(page),
        process_count: status.ProcessCount,
        thread_count: status.ThreadCount,
        handle_count: status.HandleCount,
    })
}

fn disk_snapshot() -> Option<DiskStats> {
    let drive = std::env::var("SystemDrive")
        .ok()
        .and_then(|value| value.chars().next())
        .filter(char::is_ascii_alphabetic)
        .unwrap_or('C')
        .to_ascii_uppercase();
    let root = HSTRING::from(format!("{drive}:\\"));
    let mut free_bytes = 0;
    let mut total_bytes = 0;
    unsafe {
        GetDiskFreeSpaceExW(&root, Some(&mut free_bytes), Some(&mut total_bytes), None).ok()?;
    }
    (total_bytes > 0).then_some(DiskStats {
        drive,
        free_bytes,
        total_bytes,
    })
}

fn top_processes() -> Vec<ProcessGroup> {
    unsafe {
        let mut pids = vec![0_u32; 256];
        let mut bytes = 0;
        loop {
            let capacity = std::mem::size_of_val(pids.as_slice()) as u32;
            if !K32EnumProcesses(pids.as_mut_ptr(), capacity, &mut bytes).as_bool() {
                return Vec::new();
            }
            if bytes < capacity || pids.len() >= 4096 {
                break;
            }
            pids.resize(pids.len() * 2, 0);
        }
        pids.truncate(bytes as usize / std::mem::size_of::<u32>());
        let mut raw = Vec::new();
        for pid in pids {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                continue;
            };
            let mut counters = PROCESS_MEMORY_COUNTERS::default();
            let size = std::mem::size_of_val(&counters) as u32;
            counters.cb = size;
            let mem = K32GetProcessMemoryInfo(handle, &mut counters, size)
                .as_bool()
                .then_some(counters.WorkingSetSize as u64);
            let mut path = [0_u16; 1024];
            let mut len = path.len() as u32;
            let name = mem.and_then(|_| {
                QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(path.as_mut_ptr()),
                    &mut len,
                )
                .ok()?;
                let full = String::from_utf16_lossy(&path[..len as usize]);
                Some(full.rsplit('\\').next()?.to_owned())
            });
            let _ = CloseHandle(handle);
            if let (Some(name), Some(size)) = (name, mem) {
                raw.push((name, size));
            }
        }
        group_processes(raw)
    }
}

fn group_processes(raw: Vec<(String, u64)>) -> Vec<ProcessGroup> {
    let mut grouped: HashMap<String, ProcessGroup> = HashMap::new();
    for (name, bytes) in raw {
        let key = name.to_ascii_lowercase();
        grouped
            .entry(key)
            .and_modify(|group| {
                group.bytes = group.bytes.saturating_add(bytes);
                group.count += 1;
            })
            .or_insert(ProcessGroup {
                name,
                bytes,
                count: 1,
            });
    }
    let mut list: Vec<_> = grouped.into_values().collect();
    list.sort_unstable_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    list.truncate(4);
    list
}

fn format_gib(bytes: u64) -> String {
    let gib = bytes as f64 / GIB as f64;
    if gib >= 100. {
        format!("{gib:.0} GB")
    } else if gib >= 10. {
        format!("{gib:.1} GB")
    } else {
        format!("{gib:.2} GB")
    }
}

fn format_bytes_compact(bytes: u64) -> String {
    if bytes >= GIB {
        let gib = bytes as f64 / GIB as f64;
        if gib >= 10. {
            format!("{gib:.1} GB")
        } else {
            format!("{gib:.2} GB")
        }
    } else {
        format!("{} MB", bytes / MIB)
    }
}

fn format_count(count: u32) -> String {
    if count >= 10_000 {
        format!("{:.0}k", count as f64 / 1000.)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1000.)
    } else {
        count.to_string()
    }
}

pub(super) fn open_task_manager() -> std::io::Result<()> {
    let root = std::env::var_os("SystemRoot")
        .ok_or_else(|| std::io::Error::other("Windows system directory unavailable"))?;
    let path = std::path::PathBuf::from(root).join(r"System32\Taskmgr.exe");
    std::process::Command::new(path).spawn().map(drop)
}

fn percent(usage: Option<f32>) -> String {
    usage.map_or_else(|| "—".into(), |value| format!("{value:.0}%"))
}

fn metric_color(usage: Option<f32>, base: u32) -> u32 {
    if usage.is_some_and(|value| value >= HIGH_LOAD) {
        HIGH_LOAD_COLOR
    } else {
        base
    }
}

fn bar_fill_width(width: f32, height: f32, usage: Option<f32>) -> Option<f32> {
    let value = usage.filter(|value| *value > 0.)?;
    Some((width * (value / 100.).clamp(0., 1.)).max(height))
}

unsafe fn draw_bar(c: &Canvas, bounds: Bounds, usage: Option<f32>, base_color: u32) {
    unsafe { draw_bar_tracked(c, bounds, usage, base_color, TRACK_COLOR) }
}

unsafe fn draw_bar_tracked(
    c: &Canvas,
    (x, y, w, h): Bounds,
    usage: Option<f32>,
    base_color: u32,
    track_color: u32,
) {
    let radius = h / 2.;
    c.rect(x, y, w, h, radius, track_color);
    if let Some(fill_w) = bar_fill_width(w, h, usage) {
        c.rect(x, y, fill_w, h, radius, metric_color(usage, base_color));
    }
}

unsafe fn draw_ring_tracked(
    c: &Canvas,
    usage: Option<f32>,
    color: u32,
    track_color: u32,
    at: impl Fn(f32) -> (f32, f32),
) {
    let points: [(f32, f32); 49] = std::array::from_fn(|i| at(i as f32 / 48.));
    let _ = c.polyline(&points, 1.1, track_color);
    if let Some(usage) = usage.filter(|value| *value > 0.) {
        let fraction = (usage / 100.).clamp(0., 1.);
        let segments = (48. * fraction).ceil() as usize;
        let mut progress = [(0., 0.); 49];
        for (i, point) in progress[..=segments].iter_mut().enumerate() {
            *point = at(i as f32 * fraction / segments as f32);
        }
        let _ = c.polyline(&progress[..=segments], 1.65, color);
    }
}

#[cfg(test)]
mod tests;
