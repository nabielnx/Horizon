//! Main window and child control creation.
use super::*;

pub(crate) unsafe fn create(
    shared: Rc<RefCell<Shared>>,
    settings: bool,
    offscreen: bool,
) -> Result<HWND> {
    if settings {
        let existing = shared.borrow().settings_window;
        if !existing.is_invalid() && IsWindow(Some(existing)).as_bool() {
            if !offscreen {
                let _ = ShowWindow(existing, SW_RESTORE);
                let _ = SetForegroundWindow(existing);
            }
            return Ok(existing);
        }
    }
    trace("create: module");
    let instance = GetModuleHandleW(None)?;
    let initial_island = f32::from(shared.borrow().data.settings.dynamic_island);
    let initial_activity = f32::from(shared.borrow().alert.is_some());
    let startup_registration_pending =
        !settings && !offscreen && shared.borrow().data.settings.startup;
    let w = Box::new(Window {
        shared,
        canvas: None,
        alpha_shell: false,
        dpi: if offscreen {
            dpi::Scale::STANDARD
        } else {
            dpi::Scale::system()
        },
        settings,
        expanded: false,
        hovered: false,
        hover_tick: None,
        mode: shell_policy::Mode::Compact,
        idle_transition: None,
        island_style: motion::Tween::new(initial_island, Instant::now()),
        compact_activity_size: motion::Tween::new(initial_activity, Instant::now()),
        compact_activity_progress: initial_activity,
        entrance: None,
        startup_registration_pending,
        first_frame_ms: 0.,
        cover_render_error: RefCell::new(String::new()),
        battery: if offscreen {
            power::Battery::default()
        } else {
            power::Battery::read().unwrap_or_default()
        },
        battery_checked: Instant::now(),
        power_notice: None,
        power_notification: None,
        taskbar_watch: None,
        power_changes: 0,
        last_power_change: None,
        compact_activity: figma_ui::CompactActivity::default(),
        companion: mascot::Companion::default(),
        companion_pointer: None,
        last_policy_check: Instant::now(),
        page: if settings { 0 } else { 1 },
        hits: vec![],
        input: HWND::default(),
        ai_input: HWND::default(),
        ai_model_input: HWND::default(),
        ai_url_input: HWND::default(),
        ai_input_visible: false,
        spotify_search: spotify::Search::default(),
        spotify_search_reveal: motion::Tween::new(0., Instant::now()),
        assistant: assistant::Assistant::default(),
        monitor: monitor::Monitor::default(),
        event_inputs: [HWND::default(); 4],
        input_layout: None,
        calendar: calendar::Calendar::default(),
        palette: motion::Palette::default(),
        lyric_glow_phase: 0.,
        lyric_glow_seed: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos() as u64),
        lyric_key: None,
        overlay: None,
        expansion_velocity: 0.,
        frame_tick: Instant::now(),
        offscreen,
        minute: Local::now().timestamp() / 60,
        list_offset: 0,
        expansion: 0.,
        peek: 0.,
        peek_velocity: 0.,
        pointer: (-1, -1),
        focused: None,
        marquee_text: String::new(),
        marquee_tick: Instant::now(),
        title_text: String::new(),
        title_tick: Instant::now(),
        input_brush: HBRUSH::default(),
        task_input_brush: HBRUSH::default(),
        input_font: HFONT::default(),
        input_proc: None,
        scrubbing: None,
        volume_drag: None,
        task_priority: 0,
        task_workspace: 0,
        task_composer: TaskComposer::Add,
        task_due: None,
        task_remind_minutes: 15,
        deadline_open: false,
        deadline_month: {
            use chrono::Datelike;
            Local::now().date_naive().with_day(1).unwrap()
        },
        deadline_tab: 0,
        workspace_scroll: 0.,
        workspace_scroll_max: 0.,
        workspace_rail: (0, 0, 0, 0),
        workspace_drag: None,
        workspace_reveal: false,
        focus_task_menu: false,
        focus_task_offset: 0,
        sidebar_scroll: 0.,
        sidebar_target_scroll: 0.,
        shelf_selected: 0,
        shelf_preview_open: false,
        priority_open: false,
        preview_worker: None,
        preview_notify: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        pressed: false,
        feedback: None,
        water_fill: -1.,
        shelf_detail: false,
        tooltip: tooltip::State::default(),
    });
    let raw = Box::into_raw(w);
    trace("create: hwnd");
    let hwnd = CreateWindowExW(
        if settings {
            WS_EX_LAYERED
        } else {
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED
        },
        w!("Horizon.Native"),
        if settings {
            w!("Horizon Settings")
        } else {
            w!("Horizon")
        },
        if settings {
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX
        } else {
            WS_POPUP | WS_CLIPCHILDREN
        },
        -20000,
        -20000,
        710,
        550,
        None,
        None,
        Some(instance.into()),
        Some(raw.cast()),
    )?;
    trace("create: hwnd ready");
    let w = &mut *raw;
    if !settings {
        w.preview_notify
            .store(hwnd.0 as usize, std::sync::atomic::Ordering::Relaxed);
    }
    if !settings {
        use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
        use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
        use windows::Win32::UI::Controls::MARGINS;
        // Let DWM composite fractional edge coverage from the premultiplied
        // Direct2D surface. The interior remains opaque, including native edits.
        w.alpha_shell = DwmExtendFrameIntoClientArea(
            hwnd,
            &MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            },
        )
        .is_ok();
        // Windows 11: disable the system border before the first show. Older
        // Windows versions retain the non-client message handling above.
        let no_border = COLORREF(0xfffffffe);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &no_border as *const _ as *const _,
            std::mem::size_of::<COLORREF>() as u32,
        );
    }
    if !settings && !offscreen {
        w.power_notification = power::Notification::register(hwnd);
        w.taskbar_watch = taskbar::ForegroundWatch::register(hwnd);
        unsafe {
            DragAcceptFiles(hwnd, BOOL(1));
        }
    }
    if settings {
        w.shared.borrow_mut().settings_window = hwnd;
        let dark = 1i32;
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(20),
            &dark as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }
    if !settings {
        trace("create: edit");
        w.input = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("EDIT"),
            w!(""),
            input::style(),
            84,
            268,
            280,
            29,
            Some(hwnd),
            None,
            Some(instance.into()),
            None,
        )?;
        trace("create: edit style");
        w.input_brush = CreateSolidBrush(input::FIELD_COLORREF);
        w.task_input_brush = CreateSolidBrush(input::TASK_FIELD_COLORREF);
        let mut font = LOGFONTW {
            lfHeight: w.dpi.px(-14),
            lfWeight: 500,
            ..Default::default()
        };
        for (a, b) in font
            .lfFaceName
            .iter_mut()
            .zip("Plus Jakarta Sans".encode_utf16())
        {
            *a = b;
        }
        w.input_font = CreateFontIndirectW(&font);
        let _ = SendMessageW(
            w.input,
            WM_SETFONT,
            Some(WPARAM(w.input_font.0 as usize)),
            Some(LPARAM(1)),
        );
        trace("create: subclass");
        let old = SetWindowLongPtrW(w.input, GWLP_WNDPROC, edit_proc as *const () as isize);
        w.input_proc = std::mem::transmute::<isize, WNDPROC>(old);
        SetTimer(Some(hwnd), 1, 250, None);
        if !offscreen {
            NOTCH_HWND.store(hwnd.0 as usize, std::sync::atomic::Ordering::Relaxed);
            if let Ok(hook) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0) {
                MOUSE_HOOK.store(hook.0 as usize, std::sync::atomic::Ordering::Relaxed);
            }
            let _ = RegisterHotKey(Some(hwnd), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x48);
        }
        create_event_inputs(hwnd, w)?;
        w.shared.borrow_mut().notch = hwnd;
        if let Some(m) = &w.shared.borrow().media {
            m.notify
                .store(hwnd.0 as usize, std::sync::atomic::Ordering::Relaxed);
        }
    }
    if !settings && !offscreen {
        // Resolve visibility before the first presentation, rather than showing
        // Compact and correcting it on the first policy timer.
        w.mode = desired_mode(hwnd, w);
        w.idle_transition = None;
    }
    apply_frame(hwnd, w);
    prepare_first_frame(hwnd, w)?;
    if !settings
        && !offscreen
        && w.shared.borrow().data.settings.motion
        && w.mode != shell_policy::Mode::Hidden
    {
        w.entrance = Some(Instant::now());
        apply_frame(hwnd, w);
    }
    if settings || w.mode != shell_policy::Mode::Hidden {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
    let _ = UpdateWindow(hwnd);
    Ok(hwnd)
}
