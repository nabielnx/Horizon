//! Subclass procedure for native EDIT controls.
use super::*;

pub(crate) unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if let Ok(parent) = GetParent(hwnd) {
        let ptr = GetWindowLongPtrW(parent, GWLP_USERDATA) as *mut Window;
        if !ptr.is_null() {
            if (*ptr).alpha_shell {
                if msg == WM_ERASEBKGND {
                    return LRESULT(1);
                }
                if msg == WM_PAINT && input::paint_opaque(hwnd, (*ptr).input_proc) {
                    return LRESULT(0);
                }
            }
            if matches!(msg, WM_MOUSEWHEEL | 0x020E) {
                let _ = SendMessageW(parent, msg, Some(wp), Some(lp));
                return LRESULT(0);
            }
            if msg == WM_LBUTTONDOWN && (*ptr).page == 4 {
                (*ptr).priority_open = false;
                (*ptr).deadline_open = false;
                let _ = InvalidateRect(Some(parent), None, false);
            }
            if msg == WM_SETFOCUS || msg == WM_KILLFOCUS {
                input::focus_changed(hwnd);
            }
            if (*ptr).spotify_search.edit == hwnd {
                if msg == WM_KEYDOWN && matches!(wp.0, 13 | 27) {
                    let _ = PostMessageW(Some(parent), spotify::EDIT_ACTION, wp, LPARAM(0));
                    return LRESULT(0);
                }
                if msg == WM_CHAR && matches!(wp.0, 13 | 27 | 9) {
                    return LRESULT(0);
                }
                if msg == WM_KEYDOWN && wp.0 == 9 {
                    (*ptr).focused = (*ptr)
                        .hits
                        .iter()
                        .position(|hit| hit.action == Action::SpotifySearchSubmit);
                    let _ = SetFocus(Some(parent));
                    let _ = InvalidateRect(Some(parent), None, false);
                    return LRESULT(0);
                }
            }
            if msg == WM_KEYDOWN
                && wp.0 == 27
                && !(*ptr).settings
                && (*ptr).page == 4
                && ((*ptr).deadline_open || (*ptr).task_composer != TaskComposer::Add)
                && hwnd == (*ptr).input
            {
                let _ = PostMessageW(Some(parent), WM_APP + 7, WPARAM(27), LPARAM(0));
                return LRESULT(0);
            }
            if msg == WM_CHAR
                && wp.0 == 27
                && !(*ptr).settings
                && (*ptr).page == 4
                && hwnd == (*ptr).input
            {
                return LRESULT(0);
            }
            if msg == WM_KEYDOWN && wp.0 == 9 && (*ptr).page == 4 {
                (*ptr).focused = (*ptr).hits.iter().position(|hit| {
                    matches!(
                        hit.action,
                        Action::TaskPriorityMenu | Action::CancelTaskComposer
                    )
                });
                let _ = SetFocus(Some(parent));
                let _ = InvalidateRect(Some(parent), None, false);
                return LRESULT(0);
            }
            let assistant_field =
                [(*ptr).ai_input, (*ptr).ai_model_input, (*ptr).ai_url_input].contains(&hwnd);
            if !(*ptr).settings
                && (*ptr).page == assistant::PAGE
                && (*ptr).ai_input == hwnd
                && !(*ptr).assistant.waiting()
                // TranslateMessage turns Ctrl+V into WM_CHAR. Handle it here
                // so the native EDIT cannot paste it again after WM_KEYDOWN.
                && (msg == WM_PASTE || msg == WM_CHAR && wp.0 == 0x16)
                && let Some(result) = assistant_image::paste(hwnd)
            {
                match result {
                    Ok(bytes) => {
                        (*ptr).assistant.attach_clipboard_image(bytes);
                    }
                    Err(_) => (*ptr).assistant.notice = "Gambar clipboard tidak dapat disiapkan.",
                }
                let _ = InvalidateRect(Some(parent), None, false);
                return LRESULT(0);
            }
            if msg == WM_KEYDOWN && wp.0 == 9 && assistant_field {
                if (*ptr).settings {
                    let fields = [(*ptr).ai_input, (*ptr).ai_model_input, (*ptr).ai_url_input];
                    let backwards = GetKeyState(VK_SHIFT.0 as i32) < 0;
                    let Some(index) = fields.iter().position(|field| *field == hwnd) else {
                        return CallWindowProcW((*ptr).input_proc, hwnd, msg, wp, lp);
                    };
                    let next = if backwards {
                        index.checked_sub(1)
                    } else {
                        Some(index + 1)
                    };
                    if let Some(next) = next.and_then(|index| fields.get(index))
                        && IsWindowVisible(*next).as_bool()
                    {
                        let _ = SetFocus(Some(*next));
                        return LRESULT(0);
                    }
                }
                (*ptr).focused = (*ptr).hits.iter().position(|hit| {
                    hit.action
                        == if (*ptr).settings {
                            Action::AiSaveKey
                        } else {
                            Action::AiSend
                        }
                });
                let _ = SetFocus(Some(parent));
                let _ = InvalidateRect(Some(parent), None, false);
                return LRESULT(0);
            }
            if msg == WM_KEYDOWN && wp.0 == 9 && (*ptr).page == 2 {
                let fields = (*ptr).event_inputs;
                if let Some(index) = fields.iter().position(|h| *h == hwnd) {
                    let next = if GetKeyState(VK_SHIFT.0 as i32) < 0 {
                        (index + 3) % 4
                    } else {
                        (index + 1) % 4
                    };
                    let _ = SetFocus(Some(fields[next]));
                    return LRESULT(0);
                }
            }
            if msg == WM_KEYDOWN && wp.0 == 13 {
                let _ = PostMessageW(Some(parent), WM_APP + 7, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            if msg == WM_CHAR && wp.0 == 13 {
                return LRESULT(0);
            }
            if (*ptr).alpha_shell {
                return input::call_opaque(hwnd, (*ptr).input_proc, msg, wp, lp);
            }
            return CallWindowProcW((*ptr).input_proc, hwnd, msg, wp, lp);
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
