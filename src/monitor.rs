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

const QS_TYPE_ADAPTER: u32 = 0;
const QS_TYPE_SEGMENT: u32 = 3;
const QS_TYPE_NODE: u32 = 5;
const QS_RESULT_OFFSET: usize = if cfg!(target_pointer_width = "64") {
    24
} else {
    16
};
const QS_INPUT_OFFSET: usize = QS_RESULT_OFFSET + 776;
const KMTQAITYPE_ADAPTERTYPE: u32 = 15;
const MAX_D3DKMT_ENTRIES: usize = 64;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct AdapterLuid {
    low: u32,
    high: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct D3dKmtAdapterInfo {
    handle: u32,
    luid: AdapterLuid,
    num_sources: u32,
    present_move_preferred: i32,
}

#[repr(C)]
struct D3dKmtEnumAdapters2 {
    num_adapters: u32,
    adapters: *mut D3dKmtAdapterInfo,
}

#[repr(C)]
struct D3dKmtCloseAdapter {
    handle: u32,
}

#[repr(C)]
struct D3dKmtQueryAdapterInfo {
    handle: u32,
    kind: u32,
    data: *mut std::ffi::c_void,
    data_size: u32,
}

struct GdiLibrary(HMODULE);

impl Drop for GdiLibrary {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

struct D3dKmtApi {
    _library: GdiLibrary,
    enum_adapters: unsafe extern "system" fn(*mut D3dKmtEnumAdapters2) -> i32,
    close_adapter: unsafe extern "system" fn(*const D3dKmtCloseAdapter) -> i32,
    query_adapter_info: unsafe extern "system" fn(*const D3dKmtQueryAdapterInfo) -> i32,
    query_statistics: unsafe extern "system" fn(*mut std::ffi::c_void) -> i32,
}

impl D3dKmtApi {
    #[allow(clippy::missing_transmute_annotations)]
    unsafe fn load() -> Option<Self> {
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

    unsafe fn query_stat(&self, luid: AdapterLuid, kind: u32, input: u32) -> Option<[u8; 1024]> {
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

struct GpuAdapter {
    luid: AdapterLuid,
    segments: u32,
    nodes: u32,
    prev_running: Vec<i64>,
}

struct GpuQuery {
    api: D3dKmtApi,
    adapters: Vec<GpuAdapter>,
    last_sample: Instant,
}

fn gpu_node_utilization(prev: i64, next: i64, elapsed_100ns: f64) -> Option<f32> {
    if elapsed_100ns <= 0. || next < prev {
        return None;
    }
    let busy = (next - prev) as f64;
    Some(((busy / elapsed_100ns) * 100.).clamp(0., 100.) as f32)
}

const ADAPTER_RENDER_SUPPORTED: u32 = 0x1;
const ADAPTER_SOFTWARE_DEVICE: u32 = 0x4;
const ADAPTER_HYBRID_DISCRETE: u32 = 0x10;

fn select_poll_luids(candidates: &[(AdapterLuid, u32)]) -> Vec<AdapterLuid> {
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
    fn open() -> Option<Self> {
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

    fn sample(&mut self, include_vram: bool) -> (Option<f32>, Option<u64>) {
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

impl Window {
    pub(super) unsafe fn draw_monitor(&mut self, c: &Canvas, settings: &Settings) {
        let x = 70.;
        let w = settings.width as f32 - x - 18.;
        c.design_text("Monitor", (x, 21., 86., 26.), (18., 700, 0), INK);

        let mut header_parts = Vec::new();
        if let Some(mem) = self.monitor.memory {
            header_parts.push(i18n::format!(
                "{} proses",
                "{} processes",
                mem.process_count
            ));
        }
        if let Some(disk) = self.monitor.disk {
            header_parts.push(i18n::format!(
                "{}: {} bebas",
                "{}: {} free",
                disk.drive,
                format_gib(disk.free_bytes)
            ));
        }
        if !header_parts.is_empty() {
            let summary = header_parts.join(" · ");
            c.design_text(
                &summary,
                (x + 86., 27., (w - 216.).max(1.), 16.),
                (9.5, 500, 0),
                MUTED,
            );
        }

        let toggle = (x + w - 122., 24., 122., 25.);
        let enabled = settings.monitor_in_compact;
        let toggle_hover = c.hover_amount(toggle, self.figma_hover(toggle));
        if toggle_hover > 0.01 {
            let a = (toggle_hover * 255.).round().clamp(1., 255.) as u32;
            c.rect(
                toggle.0,
                toggle.1,
                toggle.2,
                toggle.3,
                8.,
                (a << 24) | surface::GHOST_HOVER_FILL,
            );
        }
        c.design_text(
            i18n::tr("Tampil saat idle"),
            (toggle.0 + 7., toggle.1 + 5.5, 84., 15.),
            (9.5, 600, 0),
            if enabled {
                INK
            } else {
                motion::mix(surface::GHOST_INK, INK, toggle_hover)
            },
        );
        let switch_x = toggle.0 + 95.;
        let switch_y = toggle.1 + 6.5;
        c.rect(
            switch_x,
            switch_y,
            21.,
            12.,
            6.,
            if enabled { CPU_COLOR } else { 0x3b4352 },
        );
        let knob = c.animate_value(toggle, 2, f32::from(enabled), motion::STATE);
        c.ellipse(
            switch_x + 2. + 9. * knob,
            switch_y + 2.,
            8.,
            8.,
            if enabled { 0x0e221a } else { INK },
        );
        self.figma_hit(toggle, Action::ToggleMonitorCompact);

        let card_w = (w - 24.) / 4.;
        let usage = self.monitor.usage();
        let hero_size = if card_w >= 116. {
            19.5
        } else if card_w >= 86. {
            15.5
        } else {
            12.
        };
        let show_top_right = card_w >= 96.;
        let show_sub_right = card_w >= 118.;
        for (index, value) in usage.into_iter().enumerate() {
            let cx = x + index as f32 * (card_w + 8.);
            let accent = metric_color(value, COLORS[index]);
            c.rect(cx, 56., card_w, 86., 10., surface::TONAL);
            c.design_text(
                METRICS[index],
                (cx + 10., 63., 34., 14.),
                (9.5, 700, 0),
                accent,
            );
            let top_right = if !show_top_right {
                String::new()
            } else {
                match index {
                    0 if self.monitor.logical_cores > 0 => {
                        format!("{}T", self.monitor.logical_cores)
                    }
                    1 => self.monitor.memory.map_or_else(String::new, |m| {
                        format!(
                            "{}/{}",
                            format_gib(m.used_bytes).trim_end_matches(" GB"),
                            format_gib(m.total_bytes)
                        )
                    }),
                    2 => self.monitor.vram_bytes.map_or_else(String::new, |v| {
                        if card_w >= 132. {
                            format!("{} VRAM", format_bytes_compact(v))
                        } else {
                            format_bytes_compact(v)
                        }
                    }),
                    _ => String::new(),
                }
            };
            if !top_right.is_empty() {
                c.design_text(
                    &top_right,
                    (cx + 38., 63.5, (card_w - 48.).max(1.), 13.),
                    (8., 600, 4),
                    0x9da8b5,
                );
            }

            c.design_text(
                &percent(value),
                (cx + 10., 77., (card_w - 20.).min(68.), 26.),
                (hero_size, 700, 0),
                if value.is_some() { INK } else { MUTED },
            );
            let sub_right = if !show_sub_right {
                String::new()
            } else {
                match index {
                    0 | 2 => self.monitor.peak(index).map_or_else(String::new, |p| {
                        i18n::format!("maks {p:.0}%", "peak {p:.0}%")
                    }),
                    1 => self.monitor.memory.map_or_else(String::new, |m| {
                        i18n::format!("{} bebas", "{} free", format_gib(m.available_bytes))
                    }),
                    _ => String::new(),
                }
            };
            if !sub_right.is_empty() {
                c.design_text(
                    &sub_right,
                    (cx + 56., 87., (card_w - 66.).max(1.), 13.),
                    (8., 500, 4),
                    MUTED,
                );
            }

            let graph_x = cx + 10.;
            let graph_w = (card_w - 20.).max(1.);
            let graph_bottom = 133.;
            let graph_h = 24.;
            c.line(
                (graph_x, graph_bottom - graph_h * 0.5),
                (graph_x + graph_w, graph_bottom - graph_h * 0.5),
                1.,
                0x1d222c,
            );
            c.line(
                (graph_x, graph_bottom),
                (graph_x + graph_w, graph_bottom),
                1.,
                0x2c3442,
            );
            let mut previous = None;
            let start = HISTORY - self.monitor.history.len();
            for (sample, point) in self.monitor.history.iter().enumerate() {
                let next = point[index].map(|v| {
                    (
                        graph_x + (start + sample) as f32 * graph_w / (HISTORY - 1) as f32,
                        graph_bottom - (v / 100.).clamp(0., 1.) * graph_h,
                    )
                });
                if let (Some(from), Some(to)) = (previous, next) {
                    c.line(from, to, 1.6, accent);
                }
                previous = next;
            }
            if let Some((px, py)) = previous {
                c.ellipse(px - 2., py - 2., 4., 4., accent);
            }
        }

        let net_x = x + 3. * (card_w + 8.);
        let net = self.monitor.network();
        c.rect(net_x, 56., card_w, 86., 10., surface::TONAL);
        c.design_text(
            "NET",
            (net_x + 10., 63., 34., 14.),
            (9.5, 700, 0),
            NET_COLOR,
        );
        if show_top_right {
            let up_label = net.map_or_else(
                || "↑ —".into(),
                |sample| format!("↑ {}", format_speed(sample.up_bps)),
            );
            c.design_text(
                &up_label,
                (net_x + 36., 63.5, (card_w - 46.).max(1.), 13.),
                (8., 600, 4),
                0x9da8b5,
            );
        }
        let (down_val, down_unit) = format_speed_parts(net.map(|sample| sample.down_bps));
        let net_hero_size = if card_w >= 116. {
            18.
        } else if card_w >= 86. {
            14.5
        } else {
            11.5
        };
        let inner_w = (card_w - 20.).max(1.);
        let arrow_w = if card_w >= 96. { 11. } else { 0. };
        if arrow_w > 0. {
            c.design_text(
                "↓",
                (net_x + 10., 82.5, arrow_w, 16.),
                (11., 700, 0),
                if net.is_some() { NET_COLOR } else { MUTED },
            );
        }
        let num_style = (net_hero_size, 700, 0);
        let num_w = c
            .design_measure(&down_val, (inner_w - arrow_w).max(1.), num_style)
            .0
            .min((inner_w - arrow_w).max(1.));
        c.design_text(
            &down_val,
            (net_x + 10. + arrow_w, 77.5, num_w + 2., 25.),
            num_style,
            if net.is_some() { INK } else { MUTED },
        );
        if !down_unit.is_empty() && card_w >= 86. {
            let unit_x = net_x + 10. + arrow_w + num_w + 3.;
            let unit_w = (net_x + card_w - 10. - unit_x).max(1.);
            c.design_text(
                down_unit,
                (unit_x, 85.5, unit_w, 14.),
                (9., 600, 0),
                0x9da8b5,
            );
        }
        let graph_x = net_x + 10.;
        let graph_w = (card_w - 20.).max(1.);
        let graph_bottom = 133.;
        let graph_h = 24.;
        c.line(
            (graph_x, graph_bottom - graph_h * 0.5),
            (graph_x + graph_w, graph_bottom - graph_h * 0.5),
            1.,
            0x1d222c,
        );
        c.line(
            (graph_x, graph_bottom),
            (graph_x + graph_w, graph_bottom),
            1.,
            0x2c3442,
        );
        let scale_bps = self.monitor.peak_network_bps().max(64. * KIB);
        let mut previous = None;
        let start = HISTORY - self.monitor.net_history.len();
        for (sample, point) in self.monitor.net_history.iter().enumerate() {
            let next = point.map(|v| {
                let frac = (v.total_bps() / scale_bps).clamp(0., 1.) as f32;
                (
                    graph_x + (start + sample) as f32 * graph_w / (HISTORY - 1) as f32,
                    graph_bottom - frac * graph_h,
                )
            });
            if let (Some(from), Some(to)) = (previous, next) {
                c.line(from, to, 1.6, NET_COLOR);
            }
            previous = next;
        }
        if let Some((px, py)) = previous {
            c.ellipse(px - 2., py - 2., 4., 4., NET_COLOR);
        }

        let sys_w = (w * 0.36).clamp(112., 190.).round();
        let split_gap = if w < 380. { 12. } else { 20. };
        let proc_w = w - sys_w - split_gap;
        let lower_y = 156.;
        let lower_h = 108.;
        surface::hairline_h(c, x, lower_y - 6., w);

        let tm_w = if proc_w < 170. { 68. } else { 86. };
        let tm_label = if proc_w < 170. {
            "Task Mgr"
        } else {
            "Task Manager"
        };
        let proc_title = if proc_w < 210. {
            i18n::tr("Aplikasi")
        } else {
            i18n::tr("Aplikasi terbesar (RAM)")
        };
        c.design_text(
            proc_title,
            (x, lower_y + 4., (proc_w - tm_w - 6.).max(24.), 16.),
            (11., 700, 0),
            INK,
        );
        let task_manager = (x + proc_w - tm_w, lower_y + 1., tm_w, 22.);
        surface::ghost_button(
            self,
            c,
            task_manager,
            6.,
            tm_label,
            9.5,
            CPU_COLOR,
            0xffffff,
            surface::GHOST_HOVER_FILL,
            Action::OpenTaskManager,
        );

        if self.monitor.notice {
            c.design_text(
                i18n::tr("Task Manager gagal dibuka"),
                (x, lower_y + 34., proc_w, 18.),
                (10.5, 600, 0),
                0xe0858c,
            );
        } else if !self.monitor.processes_loaded {
            c.design_text(
                i18n::tr("Memindai proses aktif..."),
                (x, lower_y + 34., proc_w, 18.),
                (10., 500, 0),
                MUTED,
            );
        } else if self.monitor.processes.is_empty() {
            c.design_text(
                i18n::tr("Tidak ada proses terbaca"),
                (x, lower_y + 34., proc_w, 18.),
                (10., 500, 0),
                MUTED,
            );
        } else {
            let max_bytes = self
                .monitor
                .processes
                .first()
                .map_or(1, |group| group.bytes.max(1));
            let show_bar = proc_w >= 260.;
            let bar_w = 42.;
            let size_w = 56.;
            let name_w = proc_w - size_w - if show_bar { bar_w + 14. } else { 8. };
            for (index, group) in self.monitor.processes.iter().enumerate() {
                let ry = lower_y + 32. + index as f32 * 18.;
                let label = if group.count > 1 {
                    format!("{} ({})", group.name, group.count)
                } else {
                    group.name.clone()
                };
                c.design_text(&label, (x, ry, name_w, 15.), (10., 500, 0), INK);
                if show_bar {
                    let bar_x = x + proc_w - size_w - 8. - bar_w;
                    let fill_w =
                        (bar_w * (group.bytes as f32 / max_bytes as f32).clamp(0., 1.)).max(3.);
                    c.rect(bar_x, ry + 6., bar_w, 3., 1.5, TRACK_COLOR);
                    c.rect(bar_x, ry + 6., fill_w, 3., 1.5, COLORS[1]);
                }
                c.design_text(
                    &format_bytes_compact(group.bytes),
                    (x + proc_w - size_w, ry, size_w, 15.),
                    (9.5, 600, 4),
                    0xc4cde8,
                );
            }
        }

        let sys_x = x + proc_w + split_gap;
        surface::hairline_v(c, x + proc_w + split_gap * 0.5, lower_y + 2., lower_h - 6.);
        c.design_text(
            i18n::tr("Sistem"),
            (sys_x, lower_y + 4., sys_w, 16.),
            (11., 700, 0),
            INK,
        );

        let inner_x = sys_x;
        let inner_w = sys_w;
        let r1 = lower_y + 30.;
        let commit_pct = self.monitor.memory.and_then(|m| {
            (m.commit_limit_bytes > 0)
                .then(|| 100. * m.commit_used_bytes as f32 / m.commit_limit_bytes as f32)
        });
        let commit_val = self.monitor.memory.map_or_else(
            || "—".into(),
            |m| {
                format!(
                    "{} / {}",
                    format_gib(m.commit_used_bytes).trim_end_matches(" GB"),
                    format_gib(m.commit_limit_bytes)
                )
            },
        );
        c.design_text(
            i18n::tr("Commit"),
            (inner_x, r1, 56., 13.),
            (9., 600, 0),
            MUTED,
        );
        c.design_text(
            &commit_val,
            (inner_x + 48., r1, inner_w - 48., 13.),
            (9., 600, 4),
            INK,
        );
        draw_bar(c, (inner_x, r1 + 14.5, inner_w, 2.5), commit_pct, COLORS[1]);

        let r2 = lower_y + 56.;
        let (disk_label, disk_val, disk_pct) = self.monitor.disk.map_or_else(
            || (i18n::tr("Disk C:").to_owned(), "—".into(), None),
            |d| {
                let used = d.total_bytes.saturating_sub(d.free_bytes);
                let pct = 100. * used as f32 / d.total_bytes.max(1) as f32;
                (
                    format!("Disk {}:", d.drive),
                    i18n::format!("{} bebas", "{} free", format_gib(d.free_bytes)),
                    Some(pct),
                )
            },
        );
        c.design_text(&disk_label, (inner_x, r2, 54., 13.), (9., 600, 0), MUTED);
        c.design_text(
            &disk_val,
            (inner_x + 48., r2, inner_w - 48., 13.),
            (9., 600, 4),
            INK,
        );
        draw_bar(c, (inner_x, r2 + 14.5, inner_w, 2.5), disk_pct, 0x5cb8d1);

        let r3 = lower_y + 82.;
        if let Some(battery) = self.monitor.battery
            && let Some(pct) = battery.percent
        {
            let source = if battery.energized() {
                "AC"
            } else {
                i18n::tr("Baterai")
            };
            c.design_text(
                i18n::tr("Daya"),
                (inner_x, r3, 44., 13.),
                (9., 600, 0),
                MUTED,
            );
            c.design_text(
                &format!("{pct}% · {source}"),
                (inner_x + 40., r3, inner_w - 40., 13.),
                (9., 600, 4),
                INK,
            );
            let bat_color = if pct <= 20 && !battery.energized() {
                0xe0858c
            } else {
                CPU_COLOR
            };
            draw_bar(
                c,
                (inner_x, r3 + 14.5, inner_w, 2.5),
                Some(f32::from(pct)),
                bat_color,
            );
        } else {
            let counts = self.monitor.memory.map_or_else(
                || "—".into(),
                |m| {
                    format!(
                        "{} · {}",
                        format_count(m.thread_count),
                        format_count(m.handle_count)
                    )
                },
            );
            c.design_text(
                i18n::tr("Handle"),
                (inner_x, r3, 52., 13.),
                (9., 600, 0),
                MUTED,
            );
            c.design_text(
                &counts,
                (inner_x + 48., r3, inner_w - 48., 13.),
                (9., 600, 4),
                INK,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_stay_separate_at_minimum_compact_width() {
        for height in [34., 42.] {
            for width in [148., 250., 310.] {
                let offset = (COMPACT_CLIENT_WIDTH as f32 - width) / 2.;
                let outline = render::ShellOutline {
                    floating: 0.,
                    width,
                    height,
                    shape: 0.,
                    radius: 0.,
                    offset,
                };
                let badges = Badges::new(outline);
                assert_eq!(offset - badges.cpu.0 - badges.cpu.2, 6.);
                assert_eq!(badges.cpu.0 - badges.net.0 - badges.net.2, 6.);
                assert_eq!(badges.net.2, badges.net.3);
                assert!(badges.net.0 > 1.);
                assert_eq!(badges.memory.0 - offset - width, 6.);
                assert!(badges.memory.0 + badges.memory.2 + 1. < COMPACT_CLIENT_WIDTH as f32);
            }
        }
    }

    #[test]
    fn network_adapter_summing_prefers_hardware_and_skips_filters_and_loopback() {
        let rows = [
            AdapterCounters {
                hardware: true,
                filter: false,
                active: true,
                loopback_or_tunnel: false,
                in_bytes: 5000,
                out_bytes: 1200,
            },
            AdapterCounters {
                hardware: true,
                filter: true,
                active: true,
                loopback_or_tunnel: false,
                in_bytes: 5000,
                out_bytes: 1200,
            },
            AdapterCounters {
                hardware: false,
                filter: false,
                active: true,
                loopback_or_tunnel: false,
                in_bytes: 4900,
                out_bytes: 1100,
            },
            AdapterCounters {
                hardware: false,
                filter: false,
                active: true,
                loopback_or_tunnel: true,
                in_bytes: 99999,
                out_bytes: 99999,
            },
        ];
        assert_eq!(sum_adapter_octets(&rows), Some((5000, 1200)));
        assert_eq!(sum_adapter_octets(&rows[2..]), Some((4900, 1100)));
        assert_eq!(sum_adapter_octets(&rows[3..]), None);
    }

    #[test]
    fn network_speed_formatting_and_ring_scale_stay_compact_and_bounded() {
        assert_eq!(format_speed_compact(None), ("—".into(), "NET"));
        assert_eq!(format_speed_compact(Some(0.)), ("0".into(), "B/s"));
        assert_eq!(format_speed_compact(Some(512.)), ("512".into(), "B/s"));
        assert_eq!(format_speed_compact(Some(4.2 * KIB)), ("4.2".into(), "KB"));
        assert_eq!(format_speed_compact(Some(48. * KIB)), ("48".into(), "KB"));
        assert_eq!(
            format_speed_compact(Some(2.4 * KIB * KIB)),
            ("2.4".into(), "MB")
        );
        assert_eq!(
            format_speed_compact(Some(125. * KIB * KIB)),
            ("125".into(), "MB")
        );
        assert_eq!(format_speed(2.4 * KIB * KIB), "2.4 MB/s");
        assert_eq!(format_speed(48. * KIB), "48 KB/s");
        assert_eq!(net_ring_percent(None), None);
        assert_eq!(net_ring_percent(Some(0.)), Some(0.));
        assert!(net_ring_percent(Some(10. * KIB)).unwrap() > 20.);
        assert!(net_ring_percent(Some(10. * KIB * KIB)).unwrap() > 75.);
        assert_eq!(net_ring_percent(Some(200. * KIB * KIB)), Some(100.));
        let rate = network_rate((1000, 500), (1000 + 2048, 500 + 512), 2.0).unwrap();
        assert_eq!(rate.down_bps, 1024.);
        assert_eq!(rate.up_bps, 256.);
        let reset = network_rate((5000, 5000), (100, 100), 1.0).unwrap();
        assert_eq!(reset.down_bps, 0.);
        assert_eq!(reset.up_bps, 0.);
    }

    #[test]
    fn badge_metrics_handle_threshold_and_low_usage_bars() {
        assert_eq!(metric_color(None, COLORS[0]), COLORS[0]);
        assert_eq!(metric_color(Some(84.9), COLORS[1]), COLORS[1]);
        assert_eq!(metric_color(Some(85.0), COLORS[1]), HIGH_LOAD_COLOR);
        assert_eq!(bar_fill_width(34., 2., None), None);
        assert_eq!(bar_fill_width(34., 2., Some(0.)), None);
        assert_eq!(bar_fill_width(34., 2., Some(2.)), Some(2.));
        assert_eq!(bar_fill_width(34., 2., Some(50.)), Some(17.));
        assert_eq!(bar_fill_width(34., 2., Some(120.)), Some(34.));
    }

    #[test]
    fn cpu_calculates_busy_time_across_samples() {
        assert_eq!(cpu_usage(Some((80, 100)), Some((140, 200))), Some(40.));
        assert_eq!(cpu_usage(Some((80, 100)), Some((80, 100))), None);
    }

    #[test]
    fn gpu_node_utilization_handles_deltas_and_clamps() {
        assert_eq!(gpu_node_utilization(1_000, 3_500, 10_000.), Some(25.));
        assert_eq!(gpu_node_utilization(1_000, 20_000, 10_000.), Some(100.));
        assert_eq!(gpu_node_utilization(5_000, 4_000, 10_000.), None);
        assert_eq!(gpu_node_utilization(1_000, 2_000, 0.), None);
    }

    #[test]
    fn hybrid_discrete_is_skipped_when_integrated_gpu_is_present() {
        let igpu = AdapterLuid { low: 1, high: 0 };
        let dgpu = AdapterLuid { low: 2, high: 0 };
        let warp = AdapterLuid { low: 3, high: 0 };
        let chosen = select_poll_luids(&[
            (dgpu, ADAPTER_RENDER_SUPPORTED | ADAPTER_HYBRID_DISCRETE),
            (igpu, ADAPTER_RENDER_SUPPORTED | 0x20),
            (warp, ADAPTER_RENDER_SUPPORTED | ADAPTER_SOFTWARE_DEVICE),
        ]);
        assert_eq!(chosen, vec![igpu]);

        let desktop_only = select_poll_luids(&[(dgpu, ADAPTER_RENDER_SUPPORTED)]);
        assert_eq!(desktop_only, vec![dgpu]);
    }

    #[test]
    fn process_grouping_combines_instances_and_keeps_top_four() {
        let grouped = group_processes(vec![
            ("chrome.exe".into(), 400 * MIB),
            ("Code.exe".into(), 700 * MIB),
            ("CHROME.EXE".into(), 600 * MIB),
            ("Discord.exe".into(), 300 * MIB),
            ("Spotify.exe".into(), 200 * MIB),
            ("notepad.exe".into(), 50 * MIB),
        ]);
        assert_eq!(grouped.len(), 4);
        assert_eq!(
            grouped[0],
            ProcessGroup {
                name: "chrome.exe".into(),
                bytes: 1000 * MIB,
                count: 2,
            }
        );
        assert_eq!(grouped[1].name, "Code.exe");
        assert_eq!(grouped[1].count, 1);
        assert_eq!(format_bytes_compact(2 * GIB + 512 * MIB), "2.50 GB");
        assert_eq!(format_bytes_compact(420 * MIB), "420 MB");
        assert_eq!(format_count(3420), "3.4k");
    }
}
