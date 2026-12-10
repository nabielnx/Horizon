//! Window frame placement, shell geometry and the composited region.
use super::*;

pub(crate) unsafe fn apply_frame(hwnd: HWND, w: &mut Window) {
    {
        let state = w.shared.borrow();
        w.island_style.retarget(
            f32::from(state.data.settings.dynamic_island),
            motion::SHELL,
            state.data.settings.motion,
            Instant::now(),
        );
    }
    sync_inputs(hwnd, w);
    let s = &w.shared.borrow().data.settings;
    let (mut width, mut height) = if w.settings {
        (710, 550)
    } else {
        (w.client_width(s), shell_buffer_height(w))
    };
    width = w.dpi.px(width);
    height = w.dpi.px(height);
    if w.settings {
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let _ = AdjustWindowRectEx(
            &mut frame,
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            false,
            WINDOW_EX_STYLE(0),
        );
        width = frame.right - frame.left;
        height = frame.bottom - frame.top;
    }
    let x = if w.offscreen {
        -20000
    } else {
        (GetSystemMetrics(SM_CXSCREEN) - width) / 2
    };
    let y = if w.offscreen {
        -20000
    } else if w.settings {
        (GetSystemMetrics(SM_CYSCREEN) - height) / 2
    } else {
        let now = Instant::now();
        let bar_height = if w.island_style.sample(now) > 0. {
            cached_taskbar_height(now)
        } else {
            None
        };
        shell_top(w, bar_height, now)
    };
    let mut previous = RECT::default();
    let _ = GetWindowRect(hwnd, &mut previous);
    let moved = previous.left != x || previous.top != y;
    let resized =
        previous.right - previous.left != width || previous.bottom - previous.top != height;
    if moved || resized {
        let mut flags = SWP_NOACTIVATE;
        if !moved {
            flags |= SWP_NOMOVE;
        }
        if !resized {
            flags |= SWP_NOSIZE;
        }
        let _ = SetWindowPos(
            hwnd,
            if w.settings { None } else { Some(HWND_TOPMOST) },
            x,
            y,
            width,
            height,
            flags,
        );
    }
    if !w.settings {
        region(hwnd, w);
    }
    {
        let mut alpha = 0;
        let _ = GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), None);
        let opacity = (surface_opacity(w, s) as f32
            * if w.settings {
                1.
            } else {
                motion::entrance_progress(w.entrance, Instant::now())
            })
        .round() as u8;
        if alpha != opacity {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), opacity, LWA_ALPHA);
        }
    }
    let _ = InvalidateRect(Some(hwnd), None, false);
}
pub(super) fn cached_taskbar_height(now: Instant) -> Option<i32> {
    thread_local! {
        static CACHE: RefCell<Option<(Instant, Option<i32>)>> = const { RefCell::new(None) };
    }
    CACHE.with(|cell| {
        if let Some((at, height)) = *cell.borrow()
            && now.saturating_duration_since(at) < std::time::Duration::from_millis(500)
        {
            return height;
        }
        let height = unsafe { taskbar::primary().map(|(_, height)| height) };
        *cell.borrow_mut() = Some((now, height));
        height
    })
}
pub(crate) fn shell_top(w: &Window, taskbar_height: Option<i32>, now: Instant) -> i32 {
    let height = w.idle_geometry().height;
    let compact = ((101. - height) / (101. - layout::COMPACT_HEIGHT)).clamp(0., 1.);
    let taskbar_height = taskbar_height.map(|height| w.dpi.dip(height));
    let y = layout::island_gap(taskbar_height, compact * (1. - w.expansion))
        * w.island_style.sample(now)
        - 8. * (1. - motion::entrance_progress(w.entrance, now));
    w.dpi.physical(y).round() as i32
}
pub(crate) fn surface_opacity(w: &Window, s: &Settings) -> u8 {
    if !w.settings && w.expanded && w.page == monitor::PAGE {
        return s.opacity_for(MONITOR_OPACITY);
    }
    if !w.settings && w.expanded && w.page == assistant::PAGE {
        return s.opacity_for(ASSISTANT_OPACITY);
    }
    if !w.settings && !w.expanded && w.alpha_shell {
        return 255;
    }
    s.opacity_for(if w.settings {
        8
    } else if w.expanded {
        w.page.min(5)
    } else if w.mode == shell_policy::Mode::Peek {
        7
    } else {
        6
    })
}
pub(crate) fn shell_outline(w: &Window) -> render::ShellOutline {
    let s = &w.shared.borrow().data.settings;
    let p = w.expansion;
    let full_w = w.client_width(s) as f32;
    let full_h = if w.page <= 2 {
        host_height()
    } else {
        panel_height(s)
    } as f32;
    let idle = w.idle_geometry();
    let medium =
        ((idle.height - layout::COMPACT_HEIGHT) / (101. - layout::COMPACT_HEIGHT)).clamp(0., 1.);
    let radius = (37. - 5. * medium) * (1. - p) + expanded_radius(s) * p;
    let width = idle.width + (full_w - idle.width) * p;
    let height = idle.height + (full_h - idle.height) * p;
    let offset = (full_w - width) / 2.;
    // Compact's exported shoulder is 9px; peek has straight sides. Expansion
    // alone cannot distinguish those two contours, so include the peek phase.
    let shape = idle.shape + (1. - idle.shape) * p;
    render::ShellOutline {
        floating: w.island_style.sample(Instant::now()),
        width,
        height,
        shape,
        radius,
        offset,
    }
}
pub(crate) unsafe fn region(hwnd: HWND, w: &Window) {
    if w.mode == shell_policy::Mode::Hidden && w.expansion <= 0.0001 {
        return;
    }
    let outline = shell_outline(w);
    // Win32 regions only contain whole pixels. Leave a one-pixel guard around
    // the antialiased mask instead of cutting away its fractional coverage.
    let guard = if w.alpha_shell {
        w.dpi.logical(1.5)
    } else {
        0.
    };
    let raw_points: Vec<POINT> = layout::contour_styled(
        outline.width + guard * 2.,
        outline.height + guard,
        outline.shape,
        outline.radius + guard,
        outline.floating,
    )
    .into_iter()
    .map(|(x, y)| POINT {
        x: w.dpi.physical(x + outline.offset - guard).round() as i32,
        y: w.dpi.physical(y).round() as i32,
    })
    .collect();
    let mut points: Vec<POINT> = Vec::with_capacity(raw_points.len());
    for pt in raw_points {
        if points
            .last()
            .is_none_or(|last| last.x != pt.x || last.y != pt.y)
        {
            points.push(pt);
        }
    }
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    let rgn = CreatePolygonRgn(&points, WINDING);
    if w.show_monitor_badges() {
        let badges = monitor::Badges::new(outline);
        for (x, y, width, height) in [badges.net, badges.cpu, badges.memory] {
            let left = w.dpi.physical(x).floor() as i32;
            let top = w.dpi.physical(y).floor() as i32;
            let right = w.dpi.physical(x + width).ceil() as i32;
            let bottom = w.dpi.physical(y + height).ceil() as i32;
            let badge = if w.alpha_shell {
                // Let Direct2D define the curved edge, with room for fractional coverage.
                CreateRectRgn(left - 1, top - 1, right + 1, bottom + 1)
            } else {
                let diameter = w.dpi.physical(height).round() as i32;
                CreateRoundRectRgn(left, top, right, bottom, diameter, diameter)
            };
            if !badge.is_invalid() {
                CombineRgn(Some(rgn), Some(rgn), Some(badge), RGN_OR);
                let _ = DeleteObject(badge.into());
            }
        }
    }
    // The animation owns repainting; avoid a separate default-frame redraw
    // between exposing the new region and presenting its Direct2D frame.
    if SetWindowRgn(hwnd, Some(rgn), false) == 0 {
        let _ = DeleteObject(rgn.into());
    }
}
