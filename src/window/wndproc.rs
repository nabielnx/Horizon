//! Main window procedure.
use super::*;

pub(crate) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lp.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Window;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let w = &mut *ptr;
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut ps);
            if w.canvas.is_none() {
                let mut bounds = RECT::default();
                if GetClientRect(hwnd, &mut bounds).is_ok() && bounds.right > 0 && bounds.bottom > 0
                {
                    w.canvas = Canvas::new(
                        hwnd,
                        bounds.right as u32,
                        bounds.bottom as u32,
                        w.alpha_shell,
                        w.dpi,
                    )
                    .ok();
                }
            }
            sample_companion_cursor(hwnd, w);
            if w.paint().is_err() {
                w.canvas = None;
                w.overlay = None;
            }
            sync_inputs(hwnd, w);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        // The notch has no system frame. In particular, the initial non-client
        // paint/activation must not insert a light border around its region.
        WM_NCPAINT if !w.settings => LRESULT(0),
        WM_NCACTIVATE if !w.settings => LRESULT(1),
        WM_NCHITTEST if !w.settings => {
            let x = (lp.0 as u16) as i16 as i32;
            let y = ((lp.0 >> 16) as u16) as i16 as i32;
            if w.show_monitor_badges() {
                let mut bounds = RECT::default();
                if GetWindowRect(hwnd, &mut bounds).is_ok() {
                    let (x, y) = w.dpi.point(x - bounds.left, y - bounds.top);
                    if monitor::Badges::new(shell_outline(w)).contains(x, y) {
                        return LRESULT(HTTRANSPARENT as isize);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_KILLFOCUS => {
            w.focused = None;
            let _ = InvalidateRect(Some(hwnd), None, false);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_KEYDOWN => {
            match wp.0 {
                9 => {
                    let count = w.hits.len();
                    if count > 0 {
                        let backwards = GetKeyState(VK_SHIFT.0 as i32) < 0;
                        let index = w.focused.unwrap_or(if backwards { 0 } else { count - 1 });
                        w.focused = Some(if backwards {
                            (index + count - 1) % count
                        } else {
                            (index + 1) % count
                        });
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                13 | 32 => {
                    if let Some(a) = w.focused.and_then(|i| w.hits.get(i).map(|h| h.action)) {
                        action(hwnd, w, a);
                    }
                }
                38 | 40 if !w.settings && w.page == 4 => {
                    if w.priority_open {
                        let selected = match w.task_priority {
                            1 => 0,
                            2 => 2,
                            _ => 1,
                        };
                        w.focused = Some(
                            w.focused
                                .filter(|i| *i < 3)
                                .map_or(selected, |i| (i + if wp.0 == 38 { 2 } else { 1 }) % 3),
                        );
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    } else if w
                        .focused
                        .and_then(|i| w.hits.get(i))
                        .is_some_and(|h| matches!(h.action, Action::TaskPriorityMenu))
                    {
                        action(hwnd, w, Action::TaskPriorityMenu);
                    }
                }
                37 | 39 => {
                    if w.focused
                        .and_then(|i| w.hits.get(i))
                        .is_some_and(|hit| hit.action == Action::SpotifyVolume)
                    {
                        if let Some(volume) = &w.shared.borrow().spotify_volume {
                            let level = volume.snapshot.lock().ok().and_then(|s| s.level);
                            if let Some(level) = level {
                                volume.set_level(level + if wp.0 == 37 { -0.05 } else { 0.05 });
                            }
                        }
                        let _ = InvalidateRect(Some(hwnd), None, false);
                        return LRESULT(0);
                    }
                    if let Some(Action::Setting(key, step)) =
                        w.focused.and_then(|i| w.hits.get(i).map(|h| h.action))
                        && !matches!(key, 4 | 5 | 10 | 11 | 15 | 16)
                    {
                        action(
                            hwnd,
                            w,
                            Action::Setting(key, if wp.0 == 37 { -step.abs() } else { step.abs() }),
                        );
                    }
                }
                27 => {
                    if !w.settings && w.page == 0 && w.spotify_search.open && w.expanded {
                        action(hwnd, w, Action::SpotifySearchPanel);
                    } else if w.deadline_open {
                        w.deadline_open = false;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    } else if w.priority_open {
                        w.priority_open = false;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    } else if !w.settings && w.page == 4 && w.task_composer != TaskComposer::Add {
                        action(hwnd, w, Action::CancelTaskComposer);
                    } else if w.settings {
                        let _ = DestroyWindow(hwnd);
                    } else {
                        w.expanded = false;
                        let mode = if w.hovered {
                            shell_policy::Mode::Peek
                        } else {
                            shell_policy::Mode::Compact
                        };
                        set_mode(w, mode);
                        animate(hwnd, w);
                        apply_frame(hwnd, w);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let hit_test = (lp.0 & 0xffff) as i16;
            if hit_test == HTCLIENT as i16 {
                let (x, y) = w.pointer;
                let hand = w.scrubbing.is_some()
                    || w.workspace_drag.is_some()
                    || w.hits
                        .iter()
                        .any(|h| x >= h.x && x < h.x + h.w && y >= h.y && y < h.y + h.h);
                let cursor_name = if hand { IDC_HAND } else { IDC_ARROW };
                unsafe {
                    let _ = SetCursor(LoadCursorW(None, cursor_name).ok());
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_LBUTTONDOWN => {
            // The outline marks keyboard navigation, not pointer dragging.
            w.focused = None;
            w.pressed = true;
            w.tooltip.hide(hwnd);
            let _ = InvalidateRect(Some(hwnd), None, false);
            let (x, y) = w.mouse_point(lp);
            w.pointer = (x, y);
            // Present the physical press before a fast release can overtake it.
            let _ = UpdateWindow(hwnd);
            if let Some(h) = w.hits.iter().find(|h| {
                x >= h.x
                    && x < h.x + h.w
                    && y >= h.y
                    && y < h.y + h.h
                    && matches!(h.action, Action::Seek | Action::SpotifyVolume)
            }) {
                if h.action == Action::SpotifyVolume {
                    let (hit_x, hit_w) = (h.x, h.w);
                    w.volume_drag = Some((hit_x, hit_w));
                    let _ = SetCapture(hwnd);
                    spotify_volume_to(w, x, hit_x, hit_w);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
                w.scrubbing = start_scrub(w, h.x, h.w);
                if w.scrubbing.is_some() {
                    let _ = SetCapture(hwnd);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if !w.settings && w.expanded && w.page == 4 && w.workspace_scroll_max > 0.5 {
                let (rx, ry, rw, rh) = w.workspace_rail;
                if x >= rx && x < rx + rw && y >= ry && y < ry + rh {
                    w.workspace_drag = Some((x, w.workspace_scroll, false));
                    let _ = SetCapture(hwnd);
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let p = w.mouse_point(lp);
            if p != w.pointer {
                w.pointer = p;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            if let Some((start_x, start_scroll, ref mut moved)) = w.workspace_drag {
                let dx = p.0 - start_x;
                if dx.abs() >= 5 {
                    *moved = true;
                }
                if *moved {
                    w.workspace_scroll =
                        (start_scroll - dx as f32).clamp(0., w.workspace_scroll_max);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            if let Some((hit_x, hit_w)) = w.volume_drag {
                spotify_volume_to(w, p.0, hit_x, hit_w);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if w.scrubbing.is_some() {
                return LRESULT(0);
            }
            if !w.settings {
                w.hover_tick = None;
                if !w.hovered && !w.expanded {
                    w.hovered = true;
                    update_policy(hwnd, w);
                }
            }
            sync_tooltip(hwnd, w);
            let mut tracking = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                ..Default::default()
            };
            let _ = TrackMouseEvent(&mut tracking);
            LRESULT(0)
        }
        0x02A3 => {
            w.pressed = false;
            w.pointer = (-1, -1);
            w.tooltip.hide(hwnd);
            if !w.settings {
                w.hover_tick = Some(Instant::now());
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        spotify::READY => {
            spotify_search_update(hwnd, w);
            LRESULT(0)
        }
        spotify::EDIT_ACTION => {
            action(
                hwnd,
                w,
                if wp.0 == 27 {
                    Action::SpotifySearchPanel
                } else {
                    Action::SpotifySearchSubmit
                },
            );
            LRESULT(0)
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
            let dc = HDC(wp.0 as *mut _);
            SetTextColor(dc, input::TEXT_COLORREF);
            if !w.settings && w.page == 4 {
                SetBkColor(dc, input::TASK_FIELD_COLORREF);
                return LRESULT(w.task_input_brush.0 as isize);
            }
            SetBkColor(dc, input::FIELD_COLORREF);
            LRESULT(w.input_brush.0 as isize)
        }
        m if m == WM_APP + 7 => {
            if wp.0 == 27 && !w.settings && w.page == 4 {
                if w.deadline_open {
                    w.deadline_open = false;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                } else if w.task_composer != TaskComposer::Add {
                    action(hwnd, w, Action::CancelTaskComposer);
                }
                return LRESULT(0);
            }
            action(
                hwnd,
                w,
                match (w.settings, w.page) {
                    (true, assistant::SETTINGS_PAGE) => Action::AiSaveKey,
                    (false, assistant::PAGE) => Action::AiSend,
                    (false, 2) => Action::AddEvent,
                    _ => Action::AddTask,
                },
            );
            LRESULT(0)
        }
        m if m == WM_APP + 8 => {
            sync_compact_activity(w);
            if !w.shared.borrow().data.settings.motion {
                w.entrance = None;
                apply_frame(hwnd, w);
                let _ = KillTimer(Some(hwnd), 2);
                w.expansion = if w.expanded { 1. } else { 0. };
                w.peek = if w.expanded || w.mode == shell_policy::Mode::Peek {
                    1.
                } else {
                    0.
                };
                w.overlay = None;
                region(hwnd, w);
            }
            LRESULT(0)
        }
        0x0233 => {
            let hdrop = wp.0 as isize;
            let count = unsafe { DragQueryFileW(hdrop, 0xFFFFFFFF, std::ptr::null_mut(), 0) };
            let mut added = false;
            for i in 0..count {
                let length = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0);
                if length == 0 || length > 32767 {
                    continue;
                }
                let mut buf = vec![0u16; length as usize + 1];
                let len = unsafe { DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32) };
                if len > 0 {
                    let path = String::from_utf16_lossy(&buf[..len as usize]);
                    w.shared.borrow_mut().data.add_shelf_file(path);
                    added = true;
                }
            }
            unsafe {
                DragFinish(hdrop);
            }
            if added {
                persist(w);
                w.page = 5;
                w.expanded = true;
                w.list_offset = 0;
                w.feedback = Some((5, Instant::now()));
                animate(hwnd, w);
                update_policy(hwnd, w);
                apply_frame(hwnd, w);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL if w.expanded && (0..62).contains(&w.pointer.0) => {
            let max_scroll = sidebar_max_scroll(figma_ui::SIDEBAR_ICONS.len());
            if max_scroll > 0. {
                let delta = ((wp.0 >> 16) as u16) as i16;
                w.sidebar_target_scroll = (w.sidebar_target_scroll
                    - (delta as f32 / 120.) * SIDEBAR_STEP)
                    .clamp(0., max_scroll);
                if !w.shared.borrow().data.settings.motion {
                    w.sidebar_scroll = w.sidebar_target_scroll;
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL if w.expanded && w.page == 2 => {
            let delta = ((wp.0 >> 16) as u16) as i16;
            let viewport = panel_height(&w.shared.borrow().data.settings) as f32 - 34.;
            w.calendar.wheel(-(delta as f32 / 120.) * 66., viewport);
            if !w.shared.borrow().data.settings.motion {
                w.calendar.scroll = w.calendar.target_scroll;
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL if w.expanded && w.page == 0 && w.spotify_search.open => {
            let delta = ((wp.0 >> 16) as u16) as i16;
            if w.spotify_search_contains(w.pointer.0, w.pointer.1) {
                action(
                    hwnd,
                    w,
                    Action::SpotifySearchScroll(-i32::from(delta.signum())),
                );
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL if w.expanded && w.page == assistant::PAGE => {
            let delta = ((wp.0 >> 16) as u16) as i16;
            if w.assistant.history_open {
                w.assistant.history_offset = w
                    .assistant
                    .history_offset
                    .saturating_add_signed(-(delta.signum() as isize));
            } else {
                w.assistant.scroll = (w.assistant.scroll - delta as f32 / 120. * 42.)
                    .clamp(0., w.assistant.scroll_max);
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL if w.expanded && w.page == 1 && w.focus_task_menu => {
            let delta = ((wp.0 >> 16) as u16) as i16;
            action(hwnd, w, Action::FocusTaskScroll(-i32::from(delta.signum())));
            LRESULT(0)
        }
        WM_MOUSEWHEEL | 0x020E if w.expanded && w.page == 4 => {
            let delta = ((wp.0 >> 16) as u16) as i16;
            let mut pt = POINT {
                x: (lp.0 as u16) as i16 as i32,
                y: ((lp.0 >> 16) as u16) as i16 as i32,
            };
            let (px, py) = if ScreenToClient(hwnd, &mut pt).as_bool() {
                let mapped = w.dpi.point(pt.x, pt.y);
                w.pointer = mapped;
                mapped
            } else {
                w.pointer
            };
            let width = w.shared.borrow().data.settings.width;
            if w.deadline_open && input::deadline_popup(width).contains(px, py) {
                if msg == WM_MOUSEWHEEL && delta != 0 {
                    action(
                        hwnd,
                        w,
                        Action::TaskDeadlineMonth(if delta < 0 { 1 } else { -1 }),
                    );
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if msg == 0x020E {
                w.workspace_scroll = (w.workspace_scroll + (delta as f32 / 120.) * 64.)
                    .clamp(0., w.workspace_scroll_max);
            } else if py < 62 || GetKeyState(VK_SHIFT.0 as i32) < 0 {
                w.workspace_scroll = (w.workspace_scroll - (delta as f32 / 120.) * 64.)
                    .clamp(0., w.workspace_scroll_max);
            } else {
                let count = w
                    .shared
                    .borrow()
                    .data
                    .workspace_task_indices(w.task_workspace)
                    .len();
                begin_transition(w, false, motion::CONTENT);
                if delta < 0 {
                    w.list_offset = (w.list_offset + 1).min(count.saturating_sub(4));
                } else {
                    w.list_offset = w.list_offset.saturating_sub(1);
                }
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL if w.expanded && w.page == 5 => {
            let count = w.shared.borrow().data.shelf_files.len();
            let delta = ((wp.0 >> 16) as u16) as i16;
            begin_transition(w, false, motion::CONTENT);
            if delta < 0 {
                w.list_offset = (w.list_offset + 1).min(count.saturating_sub(4));
            } else {
                w.list_offset = w.list_offset.saturating_sub(1);
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_SIZE => {
            let width = (lp.0 & 0xffff) as u32;
            let height = ((lp.0 >> 16) & 0xffff) as u32;
            if w.canvas
                .as_mut()
                .is_some_and(|canvas| w.settings || canvas.resize_shell(width, height).is_err())
            {
                w.canvas = None;
                w.overlay = None;
            }
            LRESULT(0)
        }
        m if m == WM_APP + 5 => {
            w.overlay = None;
            apply_frame(hwnd, w);
            LRESULT(0)
        }
        m if m == WM_APP + 9 => {
            if sync_compact_activity(w) {
                region(hwnd, w);
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        m if m == assistant_voice::READY => {
            if let Some(receiver) = w.assistant.dictation.take() {
                match receiver.try_recv() {
                    Ok(Ok(text)) if !w.ai_input.is_invalid() => {
                        let existing = text_input(w.ai_input);
                        let combined = if existing.trim().is_empty() {
                            text
                        } else {
                            format!("{} {text}", existing.trim_end())
                        };
                        let limited: Vec<_> = combined.encode_utf16().take(1500).collect();
                        let _ = SetWindowTextW(
                            w.ai_input,
                            &HSTRING::from(String::from_utf16_lossy(&limited)),
                        );
                    }
                    Ok(Err(message)) => w.assistant.notice = message,
                    _ => w.assistant.notice = "Dikte belum bisa dimulai.",
                }
                w.assistant.scroll_to_end = true;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        m if m == assistant::READY => {
            let saved = w.assistant.finish();
            if saved {
                let path = w
                    .shared
                    .borrow()
                    .store
                    .with_file_name("assistant-chats.json");
                w.assistant.save_history(&path);
            }
            if !saved
                && !w.assistant.notice.is_empty()
                && !w.ai_input.is_invalid()
                && text_input(w.ai_input).is_empty()
            {
                let _ = SetWindowTextW(w.ai_input, &HSTRING::from(&w.assistant.prompt));
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        m if m == assistant::READY + 1 => {
            w.assistant.configured = None;
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        m if m == WM_APP + 12 => {
            let _ = probes::running_media_diagnostics(hwnd, w);
            LRESULT(0)
        }
        m if m == WM_APP + 13 => {
            if !w.settings && !w.shared.borrow().data.settings.taskbar_layout {
                action(hwnd, w, Action::Setting(17, 1));
            }
            LRESULT(0)
        }
        m if m == WM_APP + 14 => {
            if !w.settings {
                update_policy(hwnd, w);
            }
            LRESULT(0)
        }
        m if m == WM_APP + 15 => {
            if !w.settings && !w.shared.borrow().data.settings.cover_fallback {
                action(hwnd, w, Action::Setting(18, 1));
            }
            LRESULT(0)
        }
        m if m == WM_APP + 10 => {
            if w.expanded {
                w.expanded = false;
                let mode = if w.hovered {
                    shell_policy::Mode::Peek
                } else {
                    shell_policy::Mode::Compact
                };
                set_mode(w, mode);
                animate(hwnd, w);
                update_policy(hwnd, w);
                apply_frame(hwnd, w);
            }
            LRESULT(0)
        }
        WM_TIMER if wp.0 == 3 => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == tooltip::TIMER_ID => {
            if w.tooltip.on_timer(hwnd, Instant::now()) {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            w.expanded = !w.expanded;
            let mode = if w.expanded {
                shell_policy::Mode::Expanded
            } else if w.hovered {
                shell_policy::Mode::Peek
            } else {
                shell_policy::Mode::Compact
            };
            set_mode(w, mode);
            animate(hwnd, w);
            apply_frame(hwnd, w);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let _ = create(w.shared.clone(), true, w.offscreen);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            w.pressed = false;
            let (x, y) = w.mouse_point(lp);
            if w.priority_open {
                let width = w.shared.borrow().data.settings.width;
                if !input::priority_popup(width).contains(x, y)
                    && !input::priority_pill(width).contains(x, y)
                {
                    w.priority_open = false;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            if w.deadline_open {
                let width = w.shared.borrow().data.settings.width;
                if !input::deadline_popup(width).contains(x, y)
                    && !input::task_deadline_button(width, w.task_due.is_some()).contains(x, y)
                {
                    w.deadline_open = false;
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            if let Some((hit_x, hit_w)) = w.volume_drag.take() {
                let _ = ReleaseCapture();
                spotify_volume_to(w, x, hit_x, hit_w);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if let Some(scrub) = w.scrubbing.take() {
                let _ = ReleaseCapture();
                if let Some(m) = &w.shared.borrow().media {
                    let _ = m.send.send(media::Command::Seek {
                        fraction: scrub.fraction(x),
                        generation: scrub.generation,
                    });
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if let Some((_, _, moved)) = w.workspace_drag.take() {
                let _ = ReleaseCapture();
                if moved {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    return LRESULT(0);
                }
            }
            if let Some(h) = w
                .hits
                .iter()
                .find(|h| x >= h.x && x < h.x + h.w && y >= h.y && y < h.y + h.h)
            {
                if h.action != Action::Seek {
                    let a = h.action;
                    action(hwnd, w, a);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            } else if !w.settings {
                let width = w.shared.borrow().data.settings.width;
                let in_ws_rail = w.expanded && w.page == 4 && {
                    let (rx, ry, rw, rh) = w.workspace_rail;
                    x >= rx && x < rx + rw && y >= ry && y < ry + rh
                };
                let in_deadline = w.expanded
                    && w.page == 4
                    && w.deadline_open
                    && input::deadline_popup(width).contains(x, y);
                if in_ws_rail
                    || in_deadline
                    || input::focus_at(w, x, y)
                    || w.spotify_search_contains(x, y)
                {
                    return LRESULT(0);
                }
                w.expanded = !w.expanded;
                let mode = if w.expanded {
                    shell_policy::Mode::Expanded
                } else if w.hovered {
                    shell_policy::Mode::Peek
                } else {
                    shell_policy::Mode::Compact
                };
                set_mode(w, mode);
                animate(hwnd, w);
                apply_frame(hwnd, w);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            w.pressed = false;
            w.scrubbing = None;
            w.volume_drag = None;
            w.workspace_drag = None;
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            if w.startup_registration_pending && w.entrance.is_none() {
                w.startup_registration_pending = false;
                let enabled = w.shared.borrow().data.settings.startup;
                if enabled && let Err(error) = startup::apply(true) {
                    w.shared.borrow_mut().status = format!("Startup belum diperbarui: {error}");
                }
            }
            let mut power_changed = false;
            if w.power_notice
                .as_ref()
                .is_some_and(|notice| notice.expired(Instant::now()))
            {
                w.power_notice = None;
                power_changed = true;
            }
            if !w.settings && !w.offscreen && w.battery_checked.elapsed().as_secs() >= 1 {
                w.battery_checked = Instant::now();
                if let Some(battery) = power::Battery::read() {
                    power_changed |= update_battery(w, battery);
                }
            }
            let mut s = w.shared.borrow_mut();
            record_focus(&mut s);
            let minute = Local::now().timestamp() / 60;
            let mut changed = power_changed || (w.expanded && w.page == 0) || minute != w.minute;
            w.minute = minute;
            s.data.reset_day();
            if s.running.is_some() {
                changed = true;
                if let Some(message) = focus::complete_if_due(&mut s) {
                    focus::notify_completion(&mut s, message, w.expanded && w.page == 1);
                    let _ = s.data.save(&s.store);
                    if s.data.settings.sound && !w.offscreen {
                        let _ = MessageBeep(MB_OK);
                    }
                }
            }
            let mut alerts = reminders::collect(&mut s.data, Local::now().timestamp());
            if s.data.water_tick() {
                alerts.push(Alert {
                    text: format!("{} / {} ml", s.data.water, s.data.settings.water_goal),
                    is_water: true,
                    page: 3,
                    url: String::new(),
                    workspace: String::new(),
                });
            }
            let alert = !alerts.is_empty();
            for alert in alerts {
                s.enqueue_alert(alert);
            }
            if alert {
                s.status = "Ada pengingat. Ambil jeda sebentar.".into();
                if s.data.settings.sound && !w.offscreen {
                    let _ = MessageBeep(MB_ICONASTERISK);
                }
                let _ = s.data.save(&s.store);
                changed = true;
            }
            drop(s);
            if sync_compact_activity(w) {
                region(hwnd, w);
            }
            if !w.settings {
                update_policy(hwnd, w);
                let page_visible = w.expanded && w.page == monitor::PAGE;
                let compact_enabled = !w.expanded
                    && matches!(
                        w.mode,
                        shell_policy::Mode::Compact | shell_policy::Mode::Peek
                    )
                    && w.shared.borrow().data.settings.monitor_in_compact;
                changed |= w.monitor.poll(page_visible, compact_enabled);
            }
            if changed {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            if !w.settings
                && !w.offscreen
                && let Some(battery) = power::Battery::read()
            {
                update_battery(w, battery);
                if sync_compact_activity(w) {
                    region(hwnd, w);
                }
                update_policy(hwnd, w);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(1)
        }
        WM_CLOSE => {
            if w.settings {
                let _ = DestroyWindow(hwnd);
            } else {
                persist(w);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            w.preview_notify
                .store(0, std::sync::atomic::Ordering::Relaxed);
            if w.settings {
                w.shared.borrow_mut().settings_window = HWND::default();
            } else {
                let hook = MOUSE_HOOK.swap(0, std::sync::atomic::Ordering::Relaxed);
                if hook != 0 {
                    let _ = UnhookWindowsHookEx(HHOOK(hook as _));
                }
                NOTCH_HWND.store(0, std::sync::atomic::Ordering::Relaxed);
                if let Some(m) = &w.shared.borrow().media {
                    m.notify.store(0, std::sync::atomic::Ordering::Relaxed);
                }
            }
            let _ = KillTimer(Some(hwnd), 1);
            let _ = KillTimer(Some(hwnd), 2);
            w.tooltip.hide(hwnd);
            let _ = UnregisterHotKey(Some(hwnd), 1);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            if !w.input_brush.is_invalid() {
                let _ = DeleteObject(w.input_brush.into());
            }
            if !w.task_input_brush.is_invalid() {
                let _ = DeleteObject(w.task_input_brush.into());
            }
            if !w.input_font.is_invalid() {
                let _ = DeleteObject(w.input_font.into());
            }
            drop(Box::from_raw(ptr));
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
