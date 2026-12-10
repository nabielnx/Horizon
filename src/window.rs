use crate::*;
use std::{cell::RefCell, rc::Rc, time::Instant};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

mod actions;
mod create;
mod edit;
mod frame;
mod wndproc;
pub(crate) use actions::action;
pub(crate) use create::create;
pub(crate) use edit::edit_proc;
pub(crate) use frame::{apply_frame, region, shell_outline, shell_top, surface_opacity};
pub(crate) use wndproc::wndproc;

pub(crate) static NOTCH_HWND: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(crate) static MOUSE_HOOK: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

unsafe extern "system" {
    fn DragAcceptFiles(hwnd: HWND, f_accept: BOOL);
    fn DragQueryFileW(hdrop: isize, ifile: u32, lpsz_file: *mut u16, cch: u32) -> u32;
    fn DragFinish(hdrop: isize);
}

pub(crate) unsafe extern "system" fn mouse_hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && wp.0 == WM_LBUTTONDOWN as usize {
        let root = NOTCH_HWND.load(std::sync::atomic::Ordering::Relaxed);
        if root != 0 {
            let hwnd = HWND(root as _);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Window;
            if !ptr.is_null() && (*ptr).expanded && !(*ptr).assistant.choosing_file {
                let ms = &*(lp.0 as *const MSLLHOOKSTRUCT);
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_ok() {
                    let inside_notch = ms.pt.x >= rect.left
                        && ms.pt.x < rect.right
                        && ms.pt.y >= rect.top
                        && ms.pt.y < rect.bottom;
                    if !inside_notch {
                        let settings_wnd = (*ptr).shared.borrow().settings_window;
                        let inside_settings = if !settings_wnd.is_invalid()
                            && IsWindow(Some(settings_wnd)).as_bool()
                        {
                            let mut sr = RECT::default();
                            GetWindowRect(settings_wnd, &mut sr).is_ok()
                                && ms.pt.x >= sr.left
                                && ms.pt.x < sr.right
                                && ms.pt.y >= sr.top
                                && ms.pt.y < sr.bottom
                        } else {
                            false
                        };
                        if !inside_settings {
                            let _ = PostMessageW(Some(hwnd), WM_APP + 10, WPARAM(0), LPARAM(0));
                        }
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    AiSend,
    AiVoice,
    AiHistory,
    AiOpenChat(usize),
    AiDeleteChat(usize),
    AiAttach,
    AiFromShelf(usize),
    AiDetach(usize),
    AiScrollAttachments(i32),
    AiClear,
    AiCopy,
    AiAddTask,
    AiSaveKey,
    AiDeleteKey,
    AiProvider(usize),
    Page(usize),
    ToggleMonitorCompact,
    OpenTaskManager,
    Setting(usize, i32),
    Settings,
    SettingsAt(usize),
    TestSound,
    Focus,
    Reset,
    Media(u8),
    Seek,
    SpotifyVolume,
    SpotifyMute,
    SpotifySearchPanel,
    SpotifySearchSubmit,
    SpotifySearchWeb,
    SpotifySearchSetup,
    SpotifySearchPlay(usize),
    SpotifySearchLink(usize),
    SpotifySearchScroll(i32),
    SpotifySearchDisconnect,
    SpotifySearchCopyRedirect,
    SpotifySearchHelp,
    Favorite,
    CoverSource,
    Drink,
    DrinkAmount(u32),
    SubtractWater(u32),
    ResetWater,
    SetFocusMinutes(u32),
    SetBreakMinutes(u32),
    FocusTaskMenu,
    FocusTask(Option<usize>),
    FocusTaskScroll(i32),
    StartFocusBreak,
    ExtendFocus,
    FinishFocusTask,
    ToggleTask(usize),
    DeleteTask(usize),
    EditTask(usize),
    SetTaskPriority(u8),
    TaskPriorityMenu,
    TaskDeadlineMenu,
    TaskDeadlineMonth(i32),
    PickTaskDeadlineDate(i32),
    SetDeadlineTab(u8),
    SetTaskDeadlinePreset(u8),
    AdjustTaskDeadline(i32),
    SetTaskRemindMinutes(u32),
    ClearTaskDeadline,
    SelectTaskWorkspace(usize),
    StartNewWorkspace,
    StartRenameWorkspace(usize),
    CancelTaskComposer,
    DeleteTaskWorkspace(usize),
    ScrollTaskWorkspaces(i32),
    AgendaPage(i32),
    CalendarAgenda,
    AddTask,
    AddEvent,
    Month(i32),
    Date(i32),
    Today,
    EventForm,
    EditEvent(usize),
    CancelEditEvent,
    DeleteEvent(usize),
    EventLink(usize),
    PickShelfFiles,
    RemoveShelfFile(usize),
    ClearShelfFiles,
    OpenShelfFile(usize),
    SelectShelfFile(usize),
    ToggleShelfPreview(usize),
    ShelfList,
    OpenFileFolder(usize),
    CopyFilePath(usize),
    DismissAlert,
    OpenAlert,
    PetMascot,
    Exit,
}
pub(crate) struct Hit {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) w: i32,
    pub(crate) h: i32,
    pub(crate) action: Action,
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Alert {
    pub text: String,
    pub is_water: bool,
    pub page: usize,
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub workspace: String,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TaskComposer {
    #[default]
    Add,
    NewWorkspace,
    RenameWorkspace(usize),
    EditTask(usize),
}
#[derive(Default)]
pub(crate) struct Shared {
    pub(crate) data: Data,
    pub(crate) status: String,
    pub(crate) focus_left: u64,
    pub(crate) running: Option<Instant>,
    pub(crate) focus_accounted: Option<Instant>,
    pub(crate) notch: HWND,
    pub(crate) settings_window: HWND,
    pub(crate) media: Option<media::Media>,
    pub(crate) spotify_volume: Option<audio::SpotifyVolume>,
    pub(crate) store: std::path::PathBuf,
    pub(crate) alert: Option<Alert>,
}
pub(crate) struct Window {
    pub(crate) shared: Rc<RefCell<Shared>>,
    pub(crate) canvas: Option<Canvas>,
    pub(crate) alpha_shell: bool,
    pub(crate) dpi: dpi::Scale,
    pub(crate) settings: bool,
    pub(crate) expanded: bool,
    pub(crate) hovered: bool,
    pub(crate) hover_tick: Option<Instant>,
    pub(crate) mode: shell_policy::Mode,
    pub(crate) idle_transition: Option<shell_policy::Transition>,
    pub(crate) island_style: motion::Tween,
    pub(crate) compact_activity_size: motion::Tween,
    pub(crate) compact_activity_progress: f32,
    pub(crate) entrance: Option<Instant>,
    pub(crate) startup_registration_pending: bool,
    pub(crate) first_frame_ms: f64,
    pub(crate) cover_render_error: RefCell<String>,
    pub(crate) battery: power::Battery,
    pub(crate) battery_checked: Instant,
    pub(crate) power_notice: Option<power::Notice>,
    pub(crate) power_notification: Option<power::Notification>,
    pub(crate) taskbar_watch: Option<taskbar::ForegroundWatch>,
    pub(crate) power_changes: u64,
    pub(crate) last_power_change: Option<power::ConnectionChange>,
    pub(crate) compact_activity: figma_ui::CompactActivity,
    pub(crate) companion: mascot::Companion,
    pub(crate) companion_pointer: Option<(i32, i32)>,
    pub(crate) last_policy_check: Instant,
    pub(crate) page: usize,
    pub(crate) hits: Vec<Hit>,
    pub(crate) input: HWND,
    pub(crate) ai_input: HWND,
    pub(crate) ai_model_input: HWND,
    pub(crate) ai_url_input: HWND,
    pub(crate) ai_input_visible: bool,
    pub(crate) spotify_search: spotify::Search,
    pub(crate) spotify_search_reveal: motion::Tween,
    pub(crate) assistant: assistant::Assistant,
    pub(crate) monitor: monitor::Monitor,
    pub(crate) event_inputs: [HWND; 4],
    pub(crate) input_layout: Option<[i32; 13]>,
    pub(crate) calendar: calendar::Calendar,
    pub(crate) palette: motion::Palette,
    pub(crate) lyric_glow_phase: f64,
    pub(crate) lyric_glow_seed: u64,
    pub(crate) lyric_key: Option<String>,
    pub(crate) overlay: Option<Overlay>,
    pub(crate) expansion_velocity: f32,
    pub(crate) frame_tick: Instant,
    pub(crate) offscreen: bool,
    pub(crate) minute: i64,
    pub(crate) list_offset: usize,
    pub(crate) expansion: f32,
    pub(crate) peek: f32,
    pub(crate) peek_velocity: f32,
    pub(crate) pointer: (i32, i32),
    pub(crate) focused: Option<usize>,
    pub(crate) marquee_text: String,
    pub(crate) marquee_tick: Instant,
    pub(crate) title_text: String,
    pub(crate) title_tick: Instant,
    pub(crate) input_brush: HBRUSH,
    pub(crate) task_input_brush: HBRUSH,
    pub(crate) input_font: HFONT,
    pub(crate) input_proc: WNDPROC,
    pub(crate) scrubbing: Option<Scrub>,
    pub(crate) volume_drag: Option<(i32, i32)>,
    pub(crate) task_priority: u8,
    pub(crate) task_workspace: usize,
    pub(crate) task_composer: TaskComposer,
    pub(crate) task_due: Option<i64>,
    pub(crate) task_remind_minutes: u32,
    pub(crate) deadline_open: bool,
    pub(crate) deadline_month: chrono::NaiveDate,
    pub(crate) deadline_tab: u8,
    pub(crate) workspace_scroll: f32,
    pub(crate) workspace_scroll_max: f32,
    pub(crate) workspace_rail: (i32, i32, i32, i32),
    pub(crate) workspace_drag: Option<(i32, f32, bool)>,
    pub(crate) workspace_reveal: bool,
    pub(crate) focus_task_menu: bool,
    pub(crate) focus_task_offset: usize,
    pub(crate) sidebar_scroll: f32,
    pub(crate) sidebar_target_scroll: f32,
    pub(crate) shelf_selected: usize,
    pub(crate) shelf_preview_open: bool,
    pub(crate) priority_open: bool,
    pub(crate) preview_worker: Option<shelf::Worker>,
    pub(crate) preview_notify: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub(crate) pressed: bool,
    pub(crate) feedback: Option<(usize, Instant)>,
    pub(crate) water_fill: f32,
    pub(crate) shelf_detail: bool,
    pub(crate) tooltip: tooltip::State,
}

impl Shared {
    pub(crate) fn enqueue_alert(&mut self, alert: Alert) {
        self.data.reminders.push(alert);
        self.alert = self.data.reminders.current();
    }
    pub(crate) fn dismiss_alert(&mut self) {
        self.data.reminders.next();
        self.alert = self.data.reminders.current();
    }
    pub(crate) fn clear_water_alerts(&mut self) {
        self.data.reminders.remove_water();
        self.alert = self.data.reminders.current();
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Scrub {
    pub(crate) x: i32,
    pub(crate) width: i32,
    pub(crate) generation: u64,
}
impl Scrub {
    pub(crate) fn fraction(self, mouse_x: i32) -> f64 {
        ((mouse_x - self.x) as f64 / self.width as f64).clamp(0., 1.)
    }
}
pub(crate) fn start_scrub(w: &Window, x: i32, width: i32) -> Option<Scrub> {
    let state = w.shared.borrow();
    let track = state.media.as_ref()?.snapshot.lock().ok()?;
    (width > 0 && track.can_seek).then_some(Scrub {
        x,
        width,
        generation: track.generation,
    })
}
pub(crate) fn spotify_volume_to(w: &Window, mouse_x: i32, hit_x: i32, hit_w: i32) {
    if let Some(level) = audio::slider_level(mouse_x, hit_x, hit_w)
        && let Some(volume) = &w.shared.borrow().spotify_volume
    {
        volume.set_level(level);
    }
}
pub(crate) fn sync_tooltip(hwnd: HWND, w: &mut Window) {
    let suppress = (!w.settings && (!w.expanded || w.expansion < 0.98))
        || w.pressed
        || w.scrubbing.is_some()
        || w.volume_drag.is_some()
        || w.workspace_drag.is_some();
    let hit = if suppress {
        None
    } else {
        let (x, y) = w.pointer;
        let state = w.shared.borrow();
        w.hits
            .iter()
            .find(|h| {
                x >= h.x
                    && x < h.x + h.w
                    && y >= h.y
                    && y < h.y + h.h
                    && tooltip::resolve(h.action, w, &state).is_some()
            })
            .map(|h| (h.x, h.y, h.w, h.h, h.action))
    };
    let hit_ref = hit.map(|(x, y, w, h, action)| Hit { x, y, w, h, action });
    if unsafe {
        w.tooltip
            .observe(hwnd, hit_ref.as_ref(), suppress, Instant::now())
    } {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}
pub(crate) struct Overlay {
    pub(crate) bitmap: windows::Win32::Graphics::Direct2D::ID2D1Bitmap,
    pub(crate) started: Instant,
    pub(crate) duration: f32,
    pub(crate) shell: bool,
    pub(crate) direction: f32,
}
pub(crate) const INK: u32 = 0xf2f4f6;
pub(crate) const MUTED: u32 = 0x8e9aa7;
pub(crate) fn parse_task(input: &str) -> (String, Option<i64>) {
    use chrono::Datelike;
    if let Some((text, raw)) = input.rsplit_once('@') {
        let trimmed = raw.trim();
        let now = Local::now();
        if let Ok(time) = chrono::NaiveTime::parse_from_str(trimmed, "%H:%M")
            && let Some(mut due) = Local
                .from_local_datetime(&now.date_naive().and_time(time))
                .single()
        {
            if due <= now {
                due += chrono::Duration::days(1);
            }
            return (text.trim().into(), Some(due.timestamp()));
        }
        let mut parts = trimmed.split_whitespace();
        if let (Some(date_part), Some(time_part), None) = (parts.next(), parts.next(), parts.next())
            && let Ok(time) = chrono::NaiveTime::parse_from_str(time_part, "%H:%M")
        {
            let sep = if date_part.contains('/') { '/' } else { '-' };
            let mut dm = date_part.split(sep);
            if let (Some(d), Some(m), None) = (dm.next(), dm.next(), dm.next())
                && let (Ok(day), Ok(month)) = (d.parse::<u32>(), m.parse::<u32>())
            {
                let mut year = now.year();
                let candidate = chrono::NaiveDate::from_ymd_opt(year, month, day)
                    .and_then(|date| Local.from_local_datetime(&date.and_time(time)).single());
                if let Some(mut due) = candidate {
                    if due <= now {
                        year += 1;
                        if let Some(next_year) = chrono::NaiveDate::from_ymd_opt(year, month, day)
                            .and_then(|date| {
                                Local.from_local_datetime(&date.and_time(time)).single()
                            })
                        {
                            due = next_year;
                        }
                    }
                    return (text.trim().into(), Some(due.timestamp()));
                }
            }
        }
    }
    (input.trim().into(), None)
}
pub(crate) fn default_deadline_ts(now_ts: i64) -> i64 {
    use chrono::Timelike;
    if let Some(now) = Local.timestamp_opt(now_ts, 0).single() {
        let base = now + chrono::Duration::hours(1);
        if let Some(t) = base.date_naive().and_hms_opt(base.hour(), 0, 0)
            && let Some(dt) = Local.from_local_datetime(&t).single()
        {
            return dt.timestamp();
        }
    }
    now_ts + 3600
}
fn deadline_preset_ts(preset: u8, now_ts: i64) -> i64 {
    let now = Local
        .timestamp_opt(now_ts, 0)
        .single()
        .unwrap_or_else(Local::now);
    let rounded = (now_ts / 60) * 60;
    match preset {
        0 => rounded + 30 * 60,
        1 => rounded + 60 * 60,
        2 => now
            .date_naive()
            .and_hms_opt(23, 59, 0)
            .and_then(|t| Local.from_local_datetime(&t).single())
            .map(|dt| dt.timestamp())
            .filter(|&ts| ts > now_ts + 60)
            .unwrap_or(rounded + 30 * 60),
        _ => (now.date_naive() + chrono::Duration::days(1))
            .and_hms_opt(9, 0, 0)
            .and_then(|t| Local.from_local_datetime(&t).single())
            .map_or(rounded + 24 * 3600, |dt| dt.timestamp()),
    }
}
pub(crate) const EXPANDED_HEIGHT: i32 = 280;
pub(crate) const EXPANDED_RADIUS: f32 = 32.;
pub(crate) const SIDEBAR_TOP: f32 = 10.;
pub(crate) const SIDEBAR_ACTIVE: f32 = 34.;
pub(crate) const SIDEBAR_INACTIVE: f32 = 22.;
pub(crate) const SIDEBAR_GAP: f32 = 5.;
pub(crate) const SIDEBAR_STEP: f32 = SIDEBAR_INACTIVE + SIDEBAR_GAP;
pub(crate) const SIDEBAR_SETTINGS_SIZE: f32 = 26.;
pub(crate) const SIDEBAR_SETTINGS_GAP: f32 = 11.;
pub(crate) fn expanded_radius(settings: &Settings) -> f32 {
    (EXPANDED_RADIUS + (settings.radius - 21) as f32).clamp(14., 48.)
}
pub(crate) const AGENDA_PAGE_SIZE: usize = 2;
pub(crate) fn panel_height(_s: &Settings) -> i32 {
    EXPANDED_HEIGHT
}
pub(crate) fn host_height() -> i32 {
    EXPANDED_HEIGHT
}
pub(crate) fn sidebar_settings_y() -> f32 {
    host_height() as f32 - SIDEBAR_SETTINGS_SIZE - 10.
}
pub(crate) fn sidebar_bottom() -> f32 {
    sidebar_settings_y() - SIDEBAR_SETTINGS_GAP
}
pub(crate) fn sidebar_max_scroll(page_count: usize) -> f32 {
    if page_count == 0 {
        return 0.;
    }
    let rest = page_count.saturating_sub(1) as f32;
    let content = SIDEBAR_ACTIVE + rest * (SIDEBAR_INACTIVE + SIDEBAR_GAP);
    (SIDEBAR_TOP + content - sidebar_bottom()).max(0.)
}
pub(crate) fn shell_buffer_height(w: &Window) -> i32 {
    if w.mode == shell_policy::Mode::Compact
        && !w.expanded
        && w.expansion == 0.
        && w.idle_transition.is_none()
    {
        // Keep the same one-pixel guard as the antialiased window region.
        layout::COMPACT_BUFFER_HEIGHT as i32
    } else {
        host_height()
    }
}
pub(crate) fn record_focus(s: &mut Shared) {
    if s.data.focus.phase == focus::Phase::Break {
        return;
    }
    let Some(start) = s.running else {
        s.focus_accounted = None;
        return;
    };
    let now = Instant::now();
    let accounted = s.focus_accounted.unwrap_or(start).max(start);
    let available = s
        .focus_left
        .saturating_sub(accounted.saturating_duration_since(start).as_secs());
    let seconds = now
        .saturating_duration_since(accounted)
        .as_secs()
        .min(available);
    if seconds > 0 {
        *s.data
            .focus_history
            .entry(Local::now().format("%Y-%m-%d").to_string())
            .or_default() += seconds;
        s.focus_accounted = Some(accounted + std::time::Duration::from_secs(seconds));
        while s.data.focus_history.len() > 90 {
            s.data.focus_history.pop_first();
        }
    }
}
pub(crate) fn remaining(s: &Shared) -> u64 {
    s.focus_left
        .saturating_sub(s.running.map(|t| t.elapsed().as_secs()).unwrap_or(0))
}
pub(crate) fn copy_to_clipboard(text: &str) {
    if let Ok(mut child) = std::process::Command::new("clip")
        .stdin(std::process::Stdio::piped())
        .spawn()
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = std::io::Write::write_all(&mut stdin, text.as_bytes());
    }
}
pub(crate) unsafe fn text_input(hwnd: HWND) -> String {
    let length = GetWindowTextLengthW(hwnd);
    let mut buf = vec![0u16; length as usize + 1];
    let n = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..n as usize])
}
impl Window {
    pub(crate) fn client_width(&self, s: &Settings) -> i32 {
        if self.mode == shell_policy::Mode::Compact && !self.expanded && s.monitor_in_compact {
            s.width.max(monitor::COMPACT_CLIENT_WIDTH)
        } else {
            s.width
        }
    }

    pub(crate) fn show_monitor_badges(&self) -> bool {
        !self.settings
            && self.mode == shell_policy::Mode::Compact
            && !self.expanded
            && self.expansion <= 0.001
            && self.idle_transition.is_none()
            && self.shared.borrow().data.settings.monitor_in_compact
    }

    pub(crate) fn mouse_point(&self, position: LPARAM) -> (i32, i32) {
        let x = position.0 as i16 as i32;
        let y = (position.0 >> 16) as i16 as i32;
        self.dpi.point(x, y)
    }

    pub(crate) fn compact_width(&self, floating: f32) -> f32 {
        layout::compact_activity_width(floating, self.compact_activity_progress)
    }

    pub(crate) fn idle_glass(&self) -> f32 {
        if self.settings || !self.alpha_shell {
            return 0.;
        }
        (1. - self.expansion).clamp(0., 1.)
    }

    pub(crate) fn idle_geometry(&self) -> shell_policy::Size {
        let mut size = self.base_idle_geometry();
        let compact =
            ((591. - size.width) / 281.).clamp(0., 1.) * ((size.width - 54.) / 256.).clamp(0., 1.);
        size.width -=
            (310. - self.compact_width(self.island_style.sample(Instant::now()))) * compact;
        size.height -= (layout::COMPACT_HEIGHT
            - layout::compact_height(self.island_style.sample(Instant::now())))
            * compact;
        size
    }
    pub(crate) fn base_idle_geometry(&self) -> shell_policy::Size {
        self.idle_transition
            .as_ref()
            .map(|t| t.current)
            .unwrap_or_else(|| {
                self.mode
                    .idle_geometry(self.shared.borrow().data.settings.width as f32)
            })
    }
}
pub(crate) fn set_mode(w: &mut Window, next: shell_policy::Mode) {
    if next == w.mode {
        return;
    }
    let from = w.base_idle_geometry();
    let settings = &w.shared.borrow().data.settings;
    let to = next.idle_geometry(settings.width as f32);
    if settings.motion && from != to {
        if let Some(transition) = &mut w.idle_transition {
            transition.retarget(to, Instant::now());
        } else {
            w.idle_transition = Some(shell_policy::Transition::new(from, to, Instant::now()));
        }
    } else {
        w.idle_transition = None;
    }
    w.mode = next;
    if matches!(
        next,
        shell_policy::Mode::Hidden | shell_policy::Mode::Indicator
    ) {
        w.companion.hide();
    }
}
pub(crate) fn update_battery(w: &mut Window, next: power::Battery) -> bool {
    w.battery_checked = Instant::now();
    if next == w.battery {
        return false;
    }
    if let Some(change) = w.battery.connection_change(next) {
        w.power_notice = Some(power::Notice::new(change, next.percent, Instant::now()));
        w.power_changes += 1;
        w.last_power_change = Some(change);
        w.overlay = None;
    }
    w.battery = next;
    true
}
pub(crate) fn sync_compact_activity(w: &mut Window) -> bool {
    let state = w.shared.borrow();
    let track = state
        .media
        .as_ref()
        .and_then(|media| media.snapshot.lock().ok().map(|track| track.clone()))
        .unwrap_or_default();
    w.compact_activity
        .observe_track(&track, state.running.is_some());
    w.compact_activity.observe_alert(state.alert.as_ref());
    let active = track.playing
        || state.running.is_some()
        || state.alert.is_some()
        || w.power_notice.is_some();
    w.compact_activity_size.retarget(
        f32::from(active),
        motion::SHELL,
        state.data.settings.motion,
        Instant::now(),
    );
    if !state.data.settings.motion {
        let progress = f32::from(active);
        return std::mem::replace(&mut w.compact_activity_progress, progress) != progress;
    }
    false
}
pub(crate) unsafe fn desired_mode(hwnd: HWND, w: &Window) -> shell_policy::Mode {
    let fg = shell_policy::foreground(hwnd, w.shared.borrow().settings_window);
    let state = w.shared.borrow();
    let playing = state.media.as_ref().is_some_and(|m| {
        m.snapshot
            .lock()
            .ok()
            .is_some_and(|s| s.playing && !s.title.is_empty())
    });
    let inputs = shell_policy::Inputs {
        expanded: w.expanded,
        hovered: w.hovered,
        other_app: fg.other_app,
        fullscreen: fg.fullscreen,
        lyrics_pinned: state.data.settings.show_lyrics && playing,
        monitor_pinned: state.data.settings.monitor_in_compact,
        hide_fullscreen: true,
        has_alert: state.alert.is_some() || w.power_notice.is_some(),
        taskbar_overlay: state.data.settings.taskbar_layout,
    };
    drop(state);
    shell_policy::decide(inputs)
}
pub(crate) unsafe fn update_policy(hwnd: HWND, w: &mut Window) {
    if w.settings || w.offscreen {
        return;
    }
    let next_mode = desired_mode(hwnd, w);
    if next_mode != w.mode {
        let was_hidden = w.mode == shell_policy::Mode::Hidden;
        set_mode(w, next_mode);
        if !w.shared.borrow().data.settings.motion {
            w.peek_velocity = 0.;
            w.peek = if w.expanded || w.mode == shell_policy::Mode::Peek {
                1.
            } else {
                0.
            };
        }
        if next_mode == shell_policy::Mode::Hidden {
            let _ = ShowWindow(hwnd, SW_HIDE);
        } else {
            if was_hidden {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            apply_frame(hwnd, w);
        }
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
    if w.shared.borrow().data.settings.taskbar_layout && w.mode != shell_policy::Mode::Hidden {
        let bar = taskbar::primary();
        let mut bounds = RECT::default();
        let top = shell_top(w, bar.map(|(_, height)| height), Instant::now());
        if GetWindowRect(hwnd, &mut bounds).is_ok() && bounds.top != top {
            apply_frame(hwnd, w);
        }
        let active = GetForegroundWindow();
        let lost_topmost = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0;
        let covered = !active.is_invalid()
            && active != hwnd
            && active != w.shared.borrow().settings_window
            && IsWindowVisible(active).as_bool()
            && taskbar::above(active, hwnd);
        if lost_topmost || covered || bar.is_some_and(|(bar, _)| taskbar::above(bar, hwnd)) {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}
pub(crate) unsafe fn persist(w: &Window) -> bool {
    let mut state = w.shared.borrow_mut();
    state.data.focus_remaining = Some(remaining(&state));
    match state.data.save(&state.store) {
        Ok(()) => {
            state.status = "Tersimpan di perangkat ini.".into();
            true
        }
        Err(error) => {
            state.status = format!("Belum tersimpan: {error}");
            false
        }
    }
}
pub(crate) fn update_setting(
    state: &mut Shared,
    key: usize,
    delta: i32,
    mut startup: impl FnMut(bool) -> Result<()>,
) -> Result<()> {
    let original = state.data.settings.clone();
    state
        .data
        .settings
        .adjust(key, delta)
        .map_err(|e| Error::new(E_INVALIDARG, e))?;
    i18n::set_language(state.data.settings.language);
    if key == 5
        && let Err(error) = startup(state.data.settings.startup)
    {
        state.data.settings = original;
        return Err(error);
    }
    if key == 6 && state.data.focus.phase == focus::Phase::Work {
        record_focus(state);
        let elapsed = (original.focus_minutes as u64 * 60).saturating_sub(remaining(state));
        state.focus_left = (state.data.settings.focus_minutes as u64 * 60).saturating_sub(elapsed);
        if state.running.is_some() {
            state.running = Some(Instant::now());
            state.focus_accounted = None;
        }
    }
    if matches!(key, 9 | 11 | 12 | 13) {
        state.data.water_due =
            Local::now().timestamp() + state.data.settings.water_interval as i64 * 60;
    }
    Ok(())
}
