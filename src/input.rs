//! A native EDIT inside a painted rounded field. Windows retains keyboard,
//! selection and IME behavior; only its stock non-client frame is removed.
use crate::*;
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETLIMITTEXT, EM_SETMARGINS};

pub(super) struct BufferedPainting;
impl BufferedPainting {
    pub fn new() -> Result<Self> {
        unsafe {
            windows::Win32::UI::Controls::BufferedPaintInit()?;
        }
        Ok(Self)
    }
}
impl Drop for BufferedPainting {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::UI::Controls::BufferedPaintUnInit();
        }
    }
}

/// GDI's dark EDIT background has zero alpha on an extended DWM frame.
/// Retain the native text/selection/IME renderer, then make its buffer opaque.
pub(super) unsafe fn paint_opaque(edit: HWND, original: WNDPROC) -> bool {
    use windows::Win32::UI::Controls::*;
    unsafe {
        if !GetUpdateRect(edit, None, false).as_bool() {
            return false;
        }
        let mut client = RECT::default();
        if GetClientRect(edit, &mut client).is_err() {
            return false;
        }
        let focused = GetFocus() == edit;
        if focused {
            let _ = HideCaret(Some(edit));
        }
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(edit, &mut paint);
        let mut buffered_dc = HDC::default();
        let buffer = BeginBufferedPaint(dc, &client, BPBF_TOPDOWNDIB, None, &mut buffered_dc);
        let target = if buffer != 0 { buffered_dc } else { dc };
        CallWindowProcW(
            original,
            edit,
            WM_PRINTCLIENT,
            WPARAM(target.0 as usize),
            LPARAM((PRF_CLIENT | PRF_ERASEBKGND) as isize),
        );
        if buffer != 0 {
            let _ = BufferedPaintSetAlpha(buffer, None, 255);
            let _ = EndBufferedPaint(buffer, true);
        }
        let _ = EndPaint(edit, &paint);
        if focused {
            let _ = ShowCaret(Some(edit));
        }
        true
    }
}

/// Prevent native EDIT from painting zero-alpha GDI pixels directly to the
/// extended DWM surface during rapid typing, selection, or IME updates.
/// Every visible change is routed atomically through `paint_opaque`.
pub(super) unsafe fn call_opaque(
    edit: HWND,
    original: WNDPROC,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    use windows::Win32::UI::Controls::{EM_REPLACESEL, EM_SETSEL};
    const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
    const WM_IME_COMPOSITION: u32 = 0x010F;
    let suppress_direct_gdi = matches!(
        msg,
        WM_CHAR
            | WM_UNICHAR
            | WM_KEYDOWN
            | WM_SETTEXT
            | WM_CUT
            | WM_CLEAR
            | WM_PASTE
            | WM_UNDO
            | WM_HSCROLL
            | EM_SETSEL
            | EM_REPLACESEL
            | WM_LBUTTONDOWN
            | WM_LBUTTONDBLCLK
            | WM_LBUTTONUP
            | WM_IME_COMPOSITION
            | WM_IME_ENDCOMPOSITION
    ) || (msg == WM_MOUSEMOVE && (wp.0 & 1) != 0);
    unsafe {
        if suppress_direct_gdi {
            CallWindowProcW(original, edit, WM_SETREDRAW, WPARAM(0), LPARAM(0));
            let result = CallWindowProcW(original, edit, msg, wp, lp);
            CallWindowProcW(original, edit, WM_SETREDRAW, WPARAM(1), LPARAM(0));
            let _ = InvalidateRect(Some(edit), None, false);
            return result;
        }
        let result = CallWindowProcW(original, edit, msg, wp, lp);
        if matches!(msg, WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE) {
            let _ = InvalidateRect(Some(edit), None, false);
        }
        result
    }
}

pub(super) const FIELD: u32 = 0x141820;
pub(super) const FIELD_COLORREF: COLORREF = COLORREF(0x00201814);
pub(super) const TASK_FIELD: u32 = 0x141820;
pub(super) const TASK_FIELD_COLORREF: COLORREF = COLORREF(0x00201814);
pub(super) const TEXT_COLORREF: COLORREF = COLORREF(0x00f6f4f2);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
impl Bounds {
    pub fn edit(self) -> Self {
        Self {
            x: self.x + 12,
            y: self.y + 8,
            width: (self.width - 24).max(1),
            height: (self.height - 16).max(1),
        }
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}
pub(super) fn style() -> WINDOW_STYLE {
    WS_CHILD | WS_TABSTOP | WINDOW_STYLE(0x80)
}

pub(super) unsafe fn configure(edit: HWND, font: HFONT, cue: &str, max_length: usize) {
    unsafe {
        // Also sanitizes the task edit made by the root constructor.
        let style = GetWindowLongPtrW(edit, GWL_STYLE) as u32 & !WS_BORDER.0;
        let extended = GetWindowLongPtrW(edit, GWL_EXSTYLE) as u32 & !WS_EX_CLIENTEDGE.0;
        SetWindowLongPtrW(edit, GWL_STYLE, style as isize);
        SetWindowLongPtrW(edit, GWL_EXSTYLE, extended as isize);
        let _ = SetWindowPos(
            edit,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        SendMessageW(
            edit,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
        SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(max_length)), None);
        // The parent provides the full field padding; Windows adds no extra edge.
        SendMessageW(
            edit,
            EM_SETMARGINS,
            Some(WPARAM((EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize)),
            Some(LPARAM(0)),
        );
        let text = HSTRING::from(cue);
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            Some(WPARAM(0)),
            Some(LPARAM(text.as_ptr() as isize)),
        );
    }
}

pub(super) fn task_columns(width: i32) -> (Bounds, Bounds) {
    let content = width - 88;
    let (summary, gap) = if content < 352 { (92, 8) } else { (118, 14) };
    (
        Bounds {
            x: 70,
            y: 64,
            width: content - summary - gap,
            height: 156,
        },
        Bounds {
            x: width - 18 - summary,
            y: 64,
            width: summary,
            height: 156,
        },
    )
}
pub(super) fn task_bounds(width: i32) -> Bounds {
    let (list, _) = task_columns(width);
    Bounds {
        x: list.x,
        y: 230,
        width: list.width,
        height: 38,
    }
}
pub(super) fn task_deadline_button(width: i32, has_deadline: bool) -> Bounds {
    let field = task_bounds(width);
    let btn_w = if has_deadline && field.width >= 260 {
        66
    } else {
        28
    };
    Bounds {
        x: field.x + field.width - btn_w - 5,
        y: field.y + 5,
        width: btn_w,
        height: 28,
    }
}
pub(super) fn task_input_box(width: i32, show_deadline: bool, has_deadline: bool) -> Bounds {
    let field = task_bounds(width);
    if !show_deadline {
        return field;
    }
    let btn = task_deadline_button(width, has_deadline);
    Bounds {
        x: field.x,
        y: field.y,
        width: (btn.x - field.x).max(40),
        height: field.height,
    }
}
pub(super) fn deadline_popup(width: i32) -> Bounds {
    let field = task_bounds(width);
    let pop_w = if width >= 480 { 384 } else { 260 };
    let pop_h = 194;
    let max_x = (width - 18 - pop_w).max(70);
    Bounds {
        x: (field.x + field.width - pop_w).clamp(70, max_x),
        y: field.y - pop_h - 8,
        width: pop_w,
        height: pop_h,
    }
}
pub(super) fn priority_pill(width: i32) -> Bounds {
    let (_, summary) = task_columns(width);
    Bounds {
        x: summary.x,
        y: 230,
        width: summary.width - 46,
        height: 38,
    }
}
pub(super) fn priority_popup(width: i32) -> Bounds {
    let pill = priority_pill(width);
    Bounds {
        x: pill.x + pill.width - 132,
        y: pill.y - 116,
        width: 132,
        height: 108,
    }
}
pub(super) fn figma_event_bounds(width: i32, index: usize) -> Bounds {
    let scale = (width as f32 / 591.).min(1.);
    let extra = (width as f32 - 591.).max(0.);
    let (x, y, w) = match index {
        0 => (388., 74, 171. + extra),
        1 => (388., 126, 81. + extra / 2.),
        2 => (478. + extra / 2., 126, 81. + extra / 2.),
        _ => (388., 178, 171. + extra),
    };
    Bounds {
        x: (x * scale).round() as i32,
        y,
        width: (w * scale).round() as i32,
        height: 30,
    }
}
pub(super) fn in_view(bounds: Bounds, panel_height: i32) -> bool {
    bounds.y >= 22 && bounds.y + bounds.height <= panel_height - 12
}

pub(super) unsafe fn place(edit: HWND, bounds: Bounds, visible: bool, dpi: dpi::Scale) {
    unsafe {
        // Move before showing so a new control never flashes at its old position.
        if visible {
            let b = bounds.edit();
            let x = dpi.px(b.x);
            let y = dpi.px(b.y);
            let _ = MoveWindow(
                edit,
                x,
                y,
                dpi.px(b.x + b.width) - x,
                dpi.px(b.y + b.height) - y,
                true,
            );
            let _ = ShowWindow(edit, SW_SHOW);
            let _ = InvalidateRect(Some(edit), None, false);
        } else {
            let _ = ShowWindow(edit, SW_HIDE);
            let _ = MoveWindow(edit, -2000, -2000, 10, 10, false);
        }
    }
}

fn fields(w: &Window) -> [Option<(HWND, Bounds)>; 4] {
    let mut fields = [None; 4];
    if w.settings || !w.expanded || w.expansion < 0.95 {
        return fields;
    }
    let settings = &w.shared.borrow().data.settings;
    if w.page == 0
        && w.spotify_search_input_ready(settings.motion)
        && !w.spotify_search.edit.is_invalid()
        && w.overlay.as_ref().is_none_or(|overlay| !overlay.shell)
    {
        fields[0] = Some((
            w.spotify_search.edit,
            spotify_ui::edit_bounds(settings.width, w.spotify_search.mode),
        ));
        return fields;
    }
    if w.page == 4 {
        fields[0] = Some((w.input, task_bounds(settings.width)));
        return fields;
    }
    if w.page == assistant::PAGE && !w.ai_input.is_invalid() {
        fields[0] = Some((w.ai_input, assistant_ui::prompt_bounds(settings.width)));
        return fields;
    }
    if w.page != 2 || !w.calendar.form {
        return fields;
    }
    for (i, &edit) in w.event_inputs.iter().enumerate() {
        let bounds = figma_event_bounds(settings.width, i);
        fields[i] = in_view(bounds, host_height()).then_some((edit, bounds));
    }
    fields
}

pub(super) unsafe fn draw_fields(c: &Canvas, w: &Window) {
    if !w.settings && matches!(w.page, 0 | 4 | assistant::PAGE) {
        return;
    }
    unsafe {
        let focused = GetFocus();
        for (edit, b) in fields(w).into_iter().flatten() {
            c.rect(
                b.x as f32,
                b.y as f32,
                b.width as f32,
                b.height as f32,
                9.,
                FIELD,
            );
            c.outline(
                b.x as f32,
                b.y as f32,
                b.width as f32,
                b.height as f32,
                9.,
                if edit == focused { 0x6e7b8b } else { 0x242a34 },
            );
        }
    }
}

/// Padding is part of the input's click target, rather than an empty shell area.
pub(super) unsafe fn focus_at(w: &Window, x: i32, y: i32) -> bool {
    for (edit, bounds) in fields(w).into_iter().flatten() {
        if bounds.contains(x, y) {
            unsafe {
                let _ = SetFocus(Some(edit));
            }
            return true;
        }
    }
    false
}

/// Call from edit_proc on WM_SETFOCUS / WM_KILLFOCUS. This repaints only the
/// rounded field edge; it never rebuilds layout or changes the edit contents.
pub(super) unsafe fn focus_changed(edit: HWND) {
    unsafe {
        if let Ok(parent) = GetParent(edit) {
            let _ = InvalidateRect(Some(parent), None, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn task_input_and_priority_follow_the_two_columns() {
        for width in [360, 480, 540, 560, 680] {
            let (list, summary) = task_columns(width);
            let field = task_bounds(width);
            let pill = priority_pill(width);
            let menu = priority_popup(width);
            assert!(list.width > summary.width);
            assert_eq!(field.x + field.width, list.x + list.width);
            assert_eq!(pill.x, summary.x);
            assert_eq!(pill.x + pill.width + 8 + 38, summary.x + summary.width);
            assert_eq!(menu.y + menu.height + 8, pill.y);
            assert_eq!(menu.x + menu.width, pill.x + pill.width);
        }
        assert_eq!(task_bounds(540).width, 320);
        assert_eq!(priority_pill(540).width, 72);
    }
    #[test]
    fn text_rect_stays_inside_round_corners_at_narrow_and_wide_sizes() {
        for width in [360, 560, 680] {
            for outer in [
                task_bounds(width),
                figma_event_bounds(width, 0),
                figma_event_bounds(width, 1),
                figma_event_bounds(width, 2),
            ] {
                let inner = outer.edit();
                assert!(inner.x >= outer.x + 9 && inner.y >= outer.y + 8);
                assert!(inner.x + inner.width <= outer.x + outer.width - 9);
                assert!(inner.y + inner.height <= outer.y + outer.height - 8);
                assert!(inner.width > 20 && inner.height == outer.height - 16);
            }
            let time = figma_event_bounds(width, 1);
            let lead = figma_event_bounds(width, 2);
            assert!(time.x + time.width + 4 <= lead.x);
        }
    }
    #[test]
    fn calendar_editor_fields_fit_card_without_scrolling() {
        for width in [360, 480, 591, 680] {
            for index in 0..4 {
                let field = figma_event_bounds(width, index);
                let scale = (width as f32 / 591.).min(1.);
                let extra = (width as f32 - 591.).max(0.);
                assert!(in_view(field, host_height()));
                assert!(field.x >= (375. * scale) as i32);
                assert!(field.x + field.width <= ((572. + extra) * scale).ceil() as i32);
                assert!(field.y + field.height < 226);
            }
        }
    }
    #[test]
    fn opaque_edit_typing_updates_text_and_caret_position() {
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::Controls::EM_GETSEL;
        unsafe {
            let _bp = BufferedPainting::new().unwrap();
            let instance = GetModuleHandleW(None).unwrap();
            let parent = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                -20000,
                -20000,
                320,
                60,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .unwrap();
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!(""),
                style() | WS_VISIBLE,
                10,
                10,
                280,
                28,
                Some(parent),
                None,
                Some(instance.into()),
                None,
            )
            .unwrap();
            let orig_ptr = GetWindowLongPtrW(edit, GWLP_WNDPROC);
            let orig: WNDPROC = std::mem::transmute::<isize, WNDPROC>(orig_ptr);
            let _ = ShowWindow(parent, SW_SHOWNOACTIVATE);
            let _ = SetFocus(Some(edit));
            let mut before = POINT::default();
            let _ = GetCaretPos(&mut before);
            for ch in "Horizon".encode_utf16() {
                call_opaque(edit, orig, WM_CHAR, WPARAM(ch as usize), LPARAM(1));
            }
            let _ = paint_opaque(edit, orig);
            let mut after_type = POINT::default();
            let _ = GetCaretPos(&mut after_type);
            let mut start = 0u32;
            let mut end = 0u32;
            SendMessageW(
                edit,
                EM_GETSEL,
                Some(WPARAM(&mut start as *mut u32 as usize)),
                Some(LPARAM(&mut end as *mut u32 as isize)),
            );
            assert_eq!((start, end), (7, 7));
            assert_eq!(text_input(edit), "Horizon");
            assert!(after_type.x > before.x);
            call_opaque(
                edit,
                orig,
                WM_KEYDOWN,
                WPARAM(VK_LEFT.0 as usize),
                LPARAM(1),
            );
            let _ = paint_opaque(edit, orig);
            let mut after_left = POINT::default();
            let _ = GetCaretPos(&mut after_left);
            assert!(after_left.x < after_type.x);
            let _ = DestroyWindow(parent);
        }
    }
}
