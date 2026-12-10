#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(unsafe_op_in_unsafe_fn)]
mod artwork;
mod assistant;
use assistant::image as assistant_image;
use assistant::ui as assistant_ui;
use assistant::voice as assistant_voice;
mod audio;
mod calendar;
mod cover_fallback;
mod dpi;
mod figma_ui;
mod focus;
mod host;
mod icons;
use host::*;
mod i18n;
mod input;
mod layout;
mod lyrics;
use lyrics::disk as lyrics_disk;
mod mascot;
mod media;
mod model;
mod monitor;
mod motion;
mod polish_checks;
mod power;
mod probes;
mod reminders;
mod render;
mod settings;
mod shelf;
mod shell_policy;
mod spotify;
use spotify::ui as spotify_ui;
use spotify_ui::{spotify_search_action, spotify_search_update};
mod startup;
mod surface;
mod taskbar;
mod tasks_ui;
mod tooltip;
mod ui;
use chrono::{Local, TimeZone};
use model::*;
use render::Canvas;
use std::{cell::RefCell, rc::Rc, time::Instant};
static APP_STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

mod window;
pub(crate) use window::*;

pub(crate) fn trace(message: &str) {
    if std::env::args().any(|a| a == "--trace") {
        eprintln!("{message}");
    }
}
/// Keep the process-wide MTA alive for the lifetime of the process.
///
/// windows-rs caches WinRT activation factories process-wide. Worker threads
/// that call `CoUninitialize`/`RoUninitialize` could otherwise tear down the
/// last MTA reference and free those cached factories, leaving dangling
/// pointers for any thread that activates the same class later.
pub(crate) fn keep_mta_alive() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // The cookie is intentionally never released.
        let _ = unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() };
    });
}

fn main() {
    let _ = APP_STARTED.set(Instant::now());
    keep_mta_alive();
    if let Err(error) = run() {
        if std::env::args().any(|a| a == "--offscreen") {
            eprintln!("{error}");
            std::process::exit(1);
        }
        unsafe {
            let _ = MessageBoxW(
                None,
                &HSTRING::from(i18n::message(&error.to_string()).as_ref()),
                w!("Horizon"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}
struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
fn run() -> Result<()> {
    if std::env::args().any(|arg| arg == "--cover-fallback-probe") {
        return probes::cover_fallback_diagnostics();
    }
    if std::env::args().any(|arg| arg == "--cover-fallback-on") {
        unsafe {
            PostMessageW(
                Some(FindWindowW(w!("Horizon.Native"), w!("Horizon"))?),
                WM_APP + 15,
                WPARAM(0),
                LPARAM(0),
            )?;
        }
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--taskbar-layout-on") {
        unsafe {
            PostMessageW(
                Some(FindWindowW(w!("Horizon.Native"), w!("Horizon"))?),
                WM_APP + 13,
                WPARAM(0),
                LPARAM(0),
            )?;
        }
        return Ok(());
    }
    if std::env::args().any(|arg| arg == "--inspect-running-media") {
        unsafe {
            let hwnd = FindWindowW(w!("Horizon.Native"), w!("Horizon"))?;
            PostMessageW(Some(hwnd), WM_APP + 12, WPARAM(0), LPARAM(0))?;
        }
        return Ok(());
    }
    if std::env::args().any(|a| a == "--media-probe") {
        return probes::media_diagnostics();
    }
    let _buffered_paint = input::BufferedPainting::new()?;
    let _instance = if !std::env::args().any(|a| a == "--offscreen") {
        unsafe {
            let handle = windows::Win32::System::Threading::CreateMutexW(
                None,
                false,
                w!("Local\\Horizon.Native.SingleInstance"),
            )?;
            let guard = Instance(handle);
            if GetLastError() == ERROR_ALREADY_EXISTS
                || FindWindowW(w!("Horizon.Native"), w!("Horizon")).is_ok()
            {
                if std::env::args().any(|arg| arg == "--autostart") {
                    return Ok(());
                }
                if let Ok(data) = Data::load(&Data::path()) {
                    i18n::set_language(data.settings.language);
                }
                return Err(Error::new(
                    E_FAIL,
                    i18n::tr(
                        "Horizon masih berjalan. Tutup versi sebelumnya lewat Settings > Tentang > Keluar, lalu buka versi ini.",
                    ),
                ));
            }
            Some(guard)
        }
    } else {
        None
    };
    unsafe {
        windows::Win32::System::WinRT::RoInitialize(
            windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED,
        )?;
        trace("create: module");
        let instance = GetModuleHandleW(None)?;
        let icon_resource = PCWSTR(std::ptr::without_provenance(1));
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: w!("Horizon.Native"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            // Win32 integer resource ID, never dereferenced as a string.
            hIcon: LoadIconW(Some(instance.into()), icon_resource)?,
            hIconSm: HICON(
                LoadImageW(
                    Some(instance.into()),
                    icon_resource,
                    IMAGE_ICON,
                    GetSystemMetrics(SM_CXSMICON),
                    GetSystemMetrics(SM_CYSMICON),
                    LR_SHARED,
                )?
                .0,
            ),
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let offscreen = std::env::args().any(|a| a == "--offscreen");
        let mut data = if offscreen {
            Data::default()
        } else {
            Data::load(&Data::path())
                .map_err(|e| Error::new(E_FAIL, format!("Data tidak diubah: {e}")))?
        };
        if offscreen && std::env::args().any(|arg| arg == "--startup-island") {
            data.settings.dynamic_island = true;
        }
        i18n::set_language(data.settings.language);
        let focus_left = if data.focus.phase == focus::Phase::Work {
            data.focus_remaining
                .filter(|&seconds| seconds > 0)
                .unwrap_or(u64::from(data.settings.focus_minutes) * 60)
        } else {
            data.focus_remaining.unwrap_or(0)
        };
        let shared = Rc::new(RefCell::new(Shared {
            alert: data.reminders.current(),
            data,
            status: "Siap".into(),
            focus_left,
            running: None,
            focus_accounted: None,
            notch: HWND::default(),
            settings_window: HWND::default(),
            media: None,
            spotify_volume: None,
            store: if offscreen {
                std::env::temp_dir().join(format!("horizon-probe-{}.json", std::process::id()))
            } else {
                Data::path()
            },
        }));
        let _font = host::PrivateFont::load()?;
        let root = create(shared.clone(), false, offscreen)?;
        if !offscreen {
            let mut state = shared.borrow_mut();
            let media = media::Media::start(
                state.data.settings.show_lyrics,
                state.data.settings.cover_fallback,
            );
            media
                .notify
                .store(root.0 as usize, std::sync::atomic::Ordering::Relaxed);
            state.media = Some(media);
            state.spotify_volume = Some(audio::SpotifyVolume::start(root.0 as usize));
        }
        if offscreen && std::env::args().any(|a| a == "--startup-probe") {
            let state = &mut *(GetWindowLongPtrW(root, GWLP_USERDATA) as *mut Window);
            probes::startup_checks(root, state)?;
            return Ok(());
        }
        if offscreen && std::env::args().any(|a| a == "--render") {
            std::fs::create_dir_all("artifacts/previews")
                .map_err(|e| Error::new(E_FAIL, e.to_string()))?;
            let state = &mut *(GetWindowLongPtrW(root, GWLP_USERDATA) as *mut Window);
            shared.borrow_mut().media = Some(media::Media::fixture(media::Track {
                source_app: "Spotify.exe".into(),
                title: "Night Drive".into(),
                cover: Some(std::sync::Arc::new(
                    include_bytes!("../assets/fixtures/cover.png").to_vec(),
                )),
                artist: "Aster · Midnight Sessions".into(),
                position: 108.,
                duration: 251.,
                playing: true,
                palette: artwork::palette(include_bytes!("../assets/fixtures/cover.png")),
                lyrics: std::sync::Arc::new(lyrics::parse(
                    "[00:00]Tarik napas, pelan saja\n[01:00]Esok kita mulai sekali lagi\n[02:00]Masih ada waktu untuk bermimpi",
                )),
                ..Default::default()
            }));
            shared.borrow_mut().spotify_volume = Some(audio::SpotifyVolume::fixture(0.65));
            state.expanded = true;
            state.expansion = 1.;
            state.peek = 1.;
            shared.borrow_mut().data.water = 1250;
            state.monitor.populate_now();
            for page in [0, 1, 2, 3, 4, 5, assistant::PAGE, monitor::PAGE] {
                state.page = page;
                let settings = state.shared.borrow().data.settings.clone();
                state.canvas = Some(Canvas::image(settings.width as u32, host_height() as u32)?);
                state.paint()?;
                state
                    .canvas
                    .as_ref()
                    .ok_or_else(|| Error::new(E_FAIL, "No canvas"))?
                    .save_bmp(std::path::Path::new(&format!(
                        "artifacts/previews/page-{page}.bmp"
                    )))?;
            }
            for (name, title) in [
                ("two-line", "Somewhere Beyond The City"),
                (
                    "long-title",
                    "A Very Long Song Title That Must Not Move The Artist Or Spotify Link",
                ),
            ] {
                if let Some(media) = &shared.borrow().media
                    && let Ok(mut track) = media.snapshot.lock()
                {
                    track.title = title.into();
                }
                state.page = 0;
                let width = shared.borrow().data.settings.width as u32;
                state.canvas = Some(Canvas::image(width, host_height() as u32)?);
                state.paint()?;
                state
                    .canvas
                    .as_ref()
                    .ok_or_else(|| Error::new(E_FAIL, "No canvas"))?
                    .save_bmp(std::path::Path::new(&format!(
                        "artifacts/previews/music-{name}.bmp"
                    )))?;
            }
            if let Some(media) = &shared.borrow().media
                && let Ok(mut track) = media.snapshot.lock()
            {
                track.title = "Night Drive".into();
                track.playing = false;
            }
            state.page = 0;
            state.canvas = Some(Canvas::image(
                shared.borrow().data.settings.width as u32,
                host_height() as u32,
            )?);
            state.paint()?;
            state
                .canvas
                .as_ref()
                .ok_or_else(|| Error::new(E_FAIL, "No paused canvas"))?
                .save_bmp(std::path::Path::new("artifacts/previews/paused.bmp"))?;
            {
                let prev_monitor = shared.borrow().data.settings.monitor_in_compact;
                let prev_island = shared.borrow().data.settings.dynamic_island;
                shared.borrow_mut().data.settings.monitor_in_compact = true;
                shared.borrow_mut().data.settings.dynamic_island = true;
                state.expanded = false;
                state.expansion = 0.;
                state.peek = 0.;
                state.mode = shell_policy::Mode::Compact;
                state.idle_transition = None;
                state.island_style = motion::Tween::new(1., Instant::now());
                let preview_dpi = dpi::Scale::new(192);
                let prev_dpi = state.dpi;
                state.dpi = preview_dpi;
                let width = state.client_width(&shared.borrow().data.settings);
                state.canvas = Some(Canvas::image_at_dpi(
                    preview_dpi.px(width) as u32,
                    preview_dpi.px(layout::COMPACT_BUFFER_HEIGHT as i32) as u32,
                    preview_dpi,
                )?);
                state.paint()?;
                state
                    .canvas
                    .as_ref()
                    .ok_or_else(|| Error::new(E_FAIL, "No compact canvas"))?
                    .save_bmp(std::path::Path::new(
                        "artifacts/previews/compact-badges.bmp",
                    ))?;
                state.dpi = prev_dpi;
                shared.borrow_mut().data.settings.monitor_in_compact = prev_monitor;
                shared.borrow_mut().data.settings.dynamic_island = prev_island;
            }
            {
                let prev_monitor = shared.borrow().data.settings.monitor_in_compact;
                let prev_island = shared.borrow().data.settings.dynamic_island;
                shared.borrow_mut().data.settings.monitor_in_compact = true;
                shared.borrow_mut().data.settings.dynamic_island = true;
                state.expanded = false;
                state.expansion = 0.;
                state.peek = 0.;
                state.mode = shell_policy::Mode::Compact;
                state.idle_transition = None;
                state.island_style = motion::Tween::new(1., Instant::now());
                let preview_dpi = dpi::Scale::new(192);
                let prev_dpi = state.dpi;
                state.dpi = preview_dpi;
                let width = state.client_width(&shared.borrow().data.settings);
                state.canvas = Some(Canvas::image_at_dpi(
                    preview_dpi.px(width) as u32,
                    preview_dpi.px(layout::COMPACT_BUFFER_HEIGHT as i32) as u32,
                    preview_dpi,
                )?);
                state.paint()?;
                state
                    .canvas
                    .as_ref()
                    .ok_or_else(|| Error::new(E_FAIL, "No compact canvas"))?
                    .save_bmp(std::path::Path::new(
                        "artifacts/previews/compact-badges.bmp",
                    ))?;
                state.dpi = prev_dpi;
                shared.borrow_mut().data.settings.monitor_in_compact = prev_monitor;
                shared.borrow_mut().data.settings.dynamic_island = prev_island;
            }
            let dialog = create(shared.clone(), true, true)?;
            let state = &mut *(GetWindowLongPtrW(dialog, GWLP_USERDATA) as *mut Window);
            for page in 0..=assistant::SETTINGS_PAGE {
                state.page = page;
                state.canvas = Some(Canvas::image(710, 550)?);
                state.paint()?;
                state
                    .canvas
                    .as_ref()
                    .ok_or_else(|| Error::new(E_FAIL, "No canvas"))?
                    .save_bmp(std::path::Path::new(&format!(
                        "artifacts/previews/settings-{page}.bmp"
                    )))?;
            }
            return Ok(());
        }
        if offscreen {
            SetTimer(Some(root), 3, 15000, None);
            let raw = GetWindowLongPtrW(root, GWLP_USERDATA) as *mut Window;
            let mut bounds = RECT::default();
            GetClientRect(root, &mut bounds)?;
            (*raw).canvas = Some(Canvas::new(
                root,
                bounds.right as u32,
                bounds.bottom as u32,
                (*raw).alpha_shell,
                (*raw).dpi,
            )?);
            (*raw).paint()?;
            if std::env::args().any(|a| a == "--settings") {
                let dialog = create(shared.clone(), true, true)?;
                let raw = GetWindowLongPtrW(dialog, GWLP_USERDATA) as *mut Window;
                for p in 0..=assistant::SETTINGS_PAGE {
                    (*raw).page = p;
                    if (*raw).canvas.is_none() {
                        (*raw).canvas = Some(Canvas::new(dialog, 710, 550, false, (*raw).dpi)?);
                    }
                    (*raw).paint()?;
                }
            }
        }
        if offscreen && std::env::args().any(|a| a == "--verify") {
            let dialog = create(shared.clone(), true, true)?;
            let settings = &mut *(GetWindowLongPtrW(dialog, GWLP_USERDATA) as *mut Window);
            let mut wired = std::collections::BTreeSet::new();
            for page in 0..=assistant::SETTINGS_PAGE {
                settings.page = page;
                settings.canvas = Some(Canvas::image(710, 550)?);
                settings.paint()?;
                for h in &settings.hits {
                    if h.x < 0 || h.y < 0 || h.x + h.w > 710 || h.y + h.h > 495 {
                        return Err(Error::new(
                            E_FAIL,
                            "Settings action is outside its content area",
                        ));
                    }
                    if let Action::Setting(key, _) = h.action {
                        wired.insert(key);
                    }
                }
            }
            sync_inputs(dialog, settings);
            if settings.ai_input.is_invalid()
                || (GetWindowLongPtrW(settings.ai_input, GWL_STYLE) & 0x20) == 0
                || !settings
                    .hits
                    .iter()
                    .any(|hit| hit.action == Action::AiSaveKey)
                || !settings
                    .hits
                    .iter()
                    .any(|hit| hit.action == Action::AiProvider(assistant::CUSTOM))
                || settings.ai_model_input.is_invalid()
            {
                return Err(Error::new(
                    E_FAIL,
                    "AI Settings needs a masked key field and model controls",
                ));
            }
            settings.pointer = (30, 110);
            settings.paint()?;
            if frame_interval(settings).is_none() {
                return Err(Error::new(
                    E_FAIL,
                    "Settings hover did not schedule animation frames",
                ));
            }
            settings.pointer = (-1, -1);
            if wired != (0..SETTINGS_COUNT).collect() {
                return Err(Error::new(E_FAIL, "Some settings controls are missing"));
            }
            // Exercise a width change below the configured maximum, including
            // when the current default already starts at that maximum.
            shared.borrow_mut().data.settings.width = 591;
            let before = shared.borrow().data.settings.width;
            for key in 0..SETTINGS_COUNT {
                action(dialog, settings, Action::Setting(key, 1));
            }
            let store = shared.borrow().store.clone();
            let loaded = Data::load(&store).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
            if loaded.settings.language != i18n::Language::English
                || i18n::tr("Tampilan") != "Appearance"
            {
                return Err(Error::new(E_FAIL, "Language selection did not round-trip"));
            }
            if loaded.settings.width != before + 1 {
                return Err(Error::new(E_FAIL, "Settings did not round-trip"));
            }
            let root_state = &mut *(GetWindowLongPtrW(root, GWLP_USERDATA) as *mut Window);
            apply_frame(root, root_state);
            if !loaded.settings.dynamic_island
                || root_state.island_style.sample(Instant::now()) != 1.
            {
                return Err(Error::new(
                    E_FAIL,
                    "Dynamic Island selection did not persist/apply",
                ));
            }
            let mut client = RECT::default();
            GetClientRect(root, &mut client)?;
            if client.right - client.left != shared.borrow().data.settings.width {
                return Err(Error::new(E_FAIL, "Width was not applied to HWND"));
            }
            let mut alpha = 0;
            GetLayeredWindowAttributes(root, None, Some(&mut alpha), None)?;
            if alpha != surface_opacity(root_state, &shared.borrow().data.settings) {
                return Err(Error::new(E_FAIL, "Opacity was not applied to HWND"));
            }
            let saved_shell = (root_state.expanded, root_state.mode, root_state.page);
            for surface in 0..OPACITY_SURFACES {
                let expected = 80 + surface as u8 * 17;
                shared.borrow_mut().data.settings.opacity_overrides[surface] = Some(expected);
                let target = if surface == 8 {
                    apply_frame(dialog, settings);
                    dialog
                } else {
                    root_state.expanded = !(6..ASSISTANT_OPACITY).contains(&surface);
                    root_state.page = match surface {
                        ASSISTANT_OPACITY => assistant::PAGE,
                        MONITOR_OPACITY => monitor::PAGE,
                        _ => surface.min(5),
                    };
                    root_state.mode = if surface == 7 {
                        shell_policy::Mode::Peek
                    } else {
                        shell_policy::Mode::Compact
                    };
                    apply_frame(root, root_state);
                    root
                };
                GetLayeredWindowAttributes(target, None, Some(&mut alpha), None)?;
                let expected_hwnd = if matches!(surface, 6 | 7) && root_state.alpha_shell {
                    255
                } else {
                    expected
                };
                if alpha != expected_hwnd {
                    return Err(Error::new(
                        E_FAIL,
                        "Independent surface opacity was not applied",
                    ));
                }
            }
            (root_state.expanded, root_state.mode, root_state.page) = saved_shell;
            shared.borrow_mut().data.settings.opacity_overrides = loaded.settings.opacity_overrides;
            apply_frame(root, root_state);
            apply_frame(dialog, settings);
            for language in [i18n::Language::Indonesian, i18n::Language::English] {
                shared.borrow_mut().data.settings.language = language;
                i18n::set_language(language);
                root_state.input_layout = None;
                sync_inputs(root, root_state);
                let mut cue = [0u16; 128];
                SendMessageW(
                    root_state.input,
                    0x1502,
                    Some(WPARAM(cue.as_mut_ptr() as usize)),
                    Some(LPARAM(cue.len() as isize)),
                );
                let end = cue.iter().position(|c| *c == 0).unwrap_or(cue.len());
                if String::from_utf16_lossy(&cue[..end]) != i18n::tr("Tambah tugas") {
                    return Err(Error::new(
                        E_FAIL,
                        format!(
                            "Input cue language did not refresh: got {:?}, expected {:?}",
                            String::from_utf16_lossy(&cue[..end]),
                            i18n::tr("Tambah tugas")
                        ),
                    ));
                }
                for page in 0..=assistant::SETTINGS_PAGE {
                    settings.page = page;
                    settings.paint()?;
                }
            }
            SetWindowTextW(root_state.input, w!("Tugas pengujian @23:59"))?;
            action(root, root_state, Action::AddTask);
            if shared.borrow().data.tasks.len() != 1 {
                return Err(Error::new(E_FAIL, "Task add failed"));
            }
            action(root, root_state, Action::ToggleTask(0));
            if !shared.borrow().data.tasks[0].done {
                return Err(Error::new(E_FAIL, "Task completion failed"));
            }
            action(root, root_state, Action::DeleteTask(0));
            if !shared.borrow().data.tasks.is_empty() {
                return Err(Error::new(E_FAIL, "Task deletion failed"));
            }
            SetWindowTextW(root_state.input, w!("Focus fixture"))?;
            action(root, root_state, Action::AddTask);
            action(root, root_state, Action::FocusTask(Some(0)));
            action(root, root_state, Action::SetBreakMinutes(3));
            action(root, root_state, Action::Focus);
            if shared.borrow().running.is_none() {
                return Err(Error::new(E_FAIL, "Focus start failed"));
            }
            {
                let mut state = shared.borrow_mut();
                state.running =
                    Some(Instant::now() - std::time::Duration::from_secs(focus::duration(&state)));
                if focus::complete_if_due(&mut state).is_none()
                    || state.data.focus.task != Some(0)
                    || focus::complete_if_due(&mut state).is_some()
                {
                    return Err(Error::new(
                        E_FAIL,
                        "Focus did not complete exactly once with the linked task",
                    ));
                }
            }
            action(root, root_state, Action::FinishFocusTask);
            if !shared.borrow().data.tasks[0].done {
                return Err(Error::new(E_FAIL, "Linked task was not completed"));
            }
            action(root, root_state, Action::ExtendFocus);
            {
                let mut state = shared.borrow_mut();
                if state.data.focus.phase != focus::Phase::Extension || state.focus_left != 300 {
                    return Err(Error::new(E_FAIL, "Focus extension did not start"));
                }
                state.running = Some(Instant::now() - std::time::Duration::from_secs(300));
                focus::complete_if_due(&mut state);
                let today = Local::now().format("%Y-%m-%d").to_string();
                if state.data.focus.completed.get(&today) != Some(&1) {
                    return Err(Error::new(
                        E_FAIL,
                        "Extension was counted as a separate session",
                    ));
                }
            }
            action(root, root_state, Action::StartFocusBreak);
            {
                let mut state = shared.borrow_mut();
                if state.data.focus.phase != focus::Phase::Break || state.focus_left != 180 {
                    return Err(Error::new(E_FAIL, "Configured break did not start"));
                }
                let history = state.data.focus_history.clone();
                state.running = Some(Instant::now() - std::time::Duration::from_secs(180));
                if focus::complete_if_due(&mut state).is_none()
                    || state.data.focus.phase != focus::Phase::BreakFinished
                    || history != state.data.focus_history
                {
                    return Err(Error::new(E_FAIL, "Break completion affected work history"));
                }
            }
            action(root, root_state, Action::Reset);
            action(root, root_state, Action::DeleteTask(0));
            if shared.borrow().running.is_some() {
                return Err(Error::new(E_FAIL, "Focus reset failed"));
            }
            std::fs::create_dir_all("artifacts").map_err(|e| Error::new(E_FAIL, e.to_string()))?;
            probes::calendar_checks(root, root_state)?;
            polish_checks::run(root, root_state)?;
            probes::mascot_checks(root, root_state)?;
            probes::volume_input_checks(root)?;
            std::fs::write("artifacts/ui-checks.json",r#"{"settings_roundtrip":true,"all_32_setting_controls_rendered":true,"bilingual_settings_pages_rendered":18,"native_input_cues_switch_language":true,"independent_surface_opacity":true,"native_width_and_opacity":true,"task_create_complete_delete":true,"focus_start_reset":true,"calendar_month_grid_and_form_roundtrip":true,"monitor_toggle_and_compact_region":true,"desktop_input_used":false,"startup_modified":false}"#).map_err(|e|Error::new(E_FAIL,e.to_string()))?;
        }
        let mut motion_probe = if offscreen && std::env::args().any(|a| a == "--motion-probe") {
            let w = &mut *(GetWindowLongPtrW(root, GWLP_USERDATA) as *mut Window);
            Some(probes::MotionProbe::start(root, w)?)
        } else {
            None
        };
        let clock = motion::FrameClock::new()?;
        let mut armed = None::<Instant>;
        let mut msg = MSG::default();
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let state = &mut *(GetWindowLongPtrW(root, GWLP_USERDATA) as *mut Window);
            if !state.offscreen
                && state.last_policy_check.elapsed() >= std::time::Duration::from_millis(250)
            {
                state.last_policy_check = Instant::now();
                update_policy(root, state);
            }
            let settings_hwnd = state.shared.borrow().settings_window;
            let settings_ptr =
                if !settings_hwnd.is_invalid() && IsWindow(Some(settings_hwnd)).as_bool() {
                    GetWindowLongPtrW(settings_hwnd, GWLP_USERDATA) as *mut Window
                } else {
                    std::ptr::null_mut()
                };
            let settings_interval = if settings_ptr.is_null() {
                None
            } else {
                frame_interval(&*settings_ptr)
            };
            if let Some(interval) = match (frame_interval(state), settings_interval) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            } {
                if armed.is_none() {
                    state.frame_tick = Instant::now();
                    let deadline = Instant::now() + interval;
                    clock.arm(interval)?;
                    armed = Some(deadline);
                }
                let result = MsgWaitForMultipleObjectsEx(
                    Some(&[clock.handle()]),
                    u32::MAX,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
                if result == WAIT_FAILED {
                    return Err(Error::from_thread());
                }
                if result == WAIT_OBJECT_0 {
                    let previous = armed.take().unwrap_or_else(Instant::now);
                    frame_step(root, state);
                    if settings_interval.is_some() && IsWindow(Some(settings_hwnd)).as_bool() {
                        let live = GetWindowLongPtrW(settings_hwnd, GWLP_USERDATA) as *mut Window;
                        if !live.is_null() {
                            frame_step(settings_hwnd, &mut *live);
                        }
                    }
                    if let Some(probe) = &mut motion_probe
                        && probe.frame(root, state)?
                    {
                        PostQuitMessage(0);
                    }
                    if let Some(next) = frame_interval(state) {
                        let now = Instant::now();
                        let deadline =
                            (previous + next).max(now + std::time::Duration::from_micros(100));
                        clock.arm(deadline.duration_since(now))?;
                        armed = Some(deadline);
                    }
                }
            } else {
                if armed.take().is_some() {
                    clock.cancel();
                }
                WaitMessage()?;
            }
        }
    }
}

#[cfg(test)]
mod settings_regressions {
    use super::*;
    #[test]
    fn opacity_is_independent_per_surface_and_global_reset_is_explicit() {
        let mut s = Settings::default();
        s.adjust(21, -104).unwrap();
        s.adjust(27, -52).unwrap();
        s.adjust(OPACITY_SETTING_START + ASSISTANT_OPACITY, -80)
            .unwrap();
        assert_eq!(s.opacity_for(0), 151);
        assert_eq!(s.opacity_for(6), 203);
        for index in [1, 2, 3, 4, 5, 7, 8] {
            assert_eq!(s.opacity_for(index), 255);
        }
        let saved: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(saved.opacity_for(0), 151);
        assert_eq!(saved.opacity_for(ASSISTANT_OPACITY), 175);
        s.adjust(1, -26).unwrap();
        assert!((0..OPACITY_SURFACES).all(|i| s.opacity_for(i) == 229));
        let legacy: Settings = serde_json::from_str(r#"{"opacity":242}"#).unwrap();
        assert!((0..OPACITY_SURFACES).all(|i| legacy.opacity_for(i) == 242));
        let legacy: Settings = serde_json::from_str(
            r#"{"opacity":242,"opacity_overrides":[151,null,null,null,null,null,203,null,null]}"#,
        )
        .unwrap();
        assert_eq!(legacy.opacity_for(0), 151);
        assert_eq!(legacy.opacity_for(6), 203);
        assert_eq!(legacy.opacity_for(ASSISTANT_OPACITY), 242);
    }
    #[test]
    fn island_selection_is_explicit_persistent_and_legacy_defaults_to_notch() {
        let mut s: Settings = serde_json::from_str(r#"{"width":680}"#).unwrap();
        assert!(!s.dynamic_island);
        s.adjust(19, 1).unwrap();
        s.adjust(19, 1).unwrap();
        let mut saved: Settings =
            serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(saved.dynamic_island);
        saved.adjust(19, -1).unwrap();
        assert!(!saved.dynamic_island);
        assert_eq!(saved.width, 680);
    }
    fn app() -> Shared {
        Shared {
            data: Data::default(),
            focus_left: 1500,
            ..Default::default()
        }
    }
    #[test]
    fn every_numeric_setting_changes_and_persists() {
        let mut state = app();
        state.data.settings.width = 591;
        for (key, delta) in [
            (0, 20),
            (1, -26),
            (2, -4),
            (3, 1),
            (6, 5),
            (7, 250),
            (8, 50),
            (9, -59),
            (12, 1),
            (13, -1),
            (14, 3),
        ] {
            update_setting(&mut state, key, delta, |_| Ok(())).expect("setting");
        }
        let roundtrip: Data =
            serde_json::from_slice(&serde_json::to_vec(&state.data).expect("serialize"))
                .expect("deserialize");
        let s = roundtrip.settings;
        assert_eq!((s.width, s.opacity, s.radius, s.theme), (611, 229, 17, 1));
        assert_eq!(
            (s.focus_minutes, s.water_goal, s.cup, s.water_interval),
            (30, 2250, 300, 1)
        );
        assert_eq!(
            (s.water_start_hour, s.water_end_hour, s.event_lead_minutes),
            (9, 21, 8)
        );
        assert_eq!(state.focus_left, 1800);
    }
    #[test]
    fn focus_duration_preserves_elapsed_and_updates_timer() {
        let mut state = app();
        state.running = Instant::now().checked_sub(std::time::Duration::from_secs(120));
        update_setting(&mut state, 6, 5, |_| Ok(())).expect("duration");
        assert!((1679..=1680).contains(&remaining(&state)));
        assert!(state.running.is_some());
        state.running = None;
        let before = remaining(&state);
        update_setting(&mut state, 6, -10, |_| Ok(())).expect("duration");
        assert!(
            (before.saturating_sub(601)..=before.saturating_sub(599)).contains(&remaining(&state))
        );
    }
    #[test]
    fn failed_startup_keeps_previous_checkbox_state() {
        let mut state = app();
        let result = update_setting(&mut state, 5, 1, |_| {
            Err(Error::new(E_ACCESSDENIED, "fixture failure"))
        });
        assert!(result.is_err());
        assert!(!state.data.settings.startup);
    }
    #[test]
    fn toggles_and_overnight_schedule_work() {
        let mut state = app();
        for key in [4, 5, 10, 11, 15, 16] {
            update_setting(&mut state, key, 1, |_| Ok(())).expect("toggle");
        }
        assert!(
            !state.data.settings.motion
                && state.data.settings.startup
                && !state.data.settings.sound
                && !state.data.settings.water_enabled
                && !state.data.settings.album_colors
                && !state.data.settings.show_lyrics
        );
        assert!(active_hours(23, 22, 6) && active_hours(5, 22, 6));
        assert!(!active_hours(12, 22, 6));
        assert!(active_hours(12, 8, 8));
    }
    #[test]
    fn invalid_setting_is_rejected() {
        let mut state = app();
        assert!(update_setting(&mut state, 99, 1, |_| Ok(())).is_err());
        assert_eq!(state.data.settings.width, 680);
    }
    #[test]
    fn focus_statistics_exclude_pauses_and_count_completion_once() {
        let mut state = app();
        state.focus_left = 120;
        state.running = Some(Instant::now() - std::time::Duration::from_secs(180));
        record_focus(&mut state);
        let day = Local::now().format("%Y-%m-%d").to_string();
        assert_eq!(state.data.focus_history[&day], 120);
        record_focus(&mut state);
        assert_eq!(state.data.focus_history[&day], 120);
        state.running = None;
        record_focus(&mut state);
        state.focus_left = 1500;
        state.running = Some(Instant::now() - std::time::Duration::from_secs(10));
        record_focus(&mut state);
        assert_eq!(state.data.focus_history[&day], 130);
    }
    #[test]
    fn figma_migration_preserves_legacy_opacity_and_only_runs_once() {
        let mut s: Settings =
            serde_json::from_str(r#"{"width":540,"opacity":242,"radius":28}"#).unwrap();
        s.normalize();
        assert_eq!(
            (s.width, s.opacity, s.radius, s.design_revision),
            (680, 242, 28, 2)
        );
        s.width = 600;
        s.normalize();
        assert_eq!(s.width, 600);
    }
}
