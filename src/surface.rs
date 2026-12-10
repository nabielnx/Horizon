//! Shared borderless surface tokens and lightweight control primitives.
use crate::*;

pub(crate) const TONAL: u32 = 0x141820;
pub(crate) const TONAL_HOVER: u32 = 0x1d232f;
pub(crate) const TONAL_ACTIVE: u32 = 0x283040;
pub(crate) const HAIRLINE: u32 = 0x22262f;
pub(crate) const GHOST_INK: u32 = 0xa1a9b8;
pub(crate) const GHOST_HOVER_FILL: u32 = 0x1a1e27;
pub(crate) const DANGER_INK: u32 = 0xf08a94;
pub(crate) const DANGER_HOVER_FILL: u32 = 0x2d1d22;

pub(crate) const TASK_PRIMARY: u32 = 0x167542;
pub(crate) const TASK_PRIMARY_HOVER: u32 = 0x1d8e51;
pub(crate) const WATER_PRIMARY: u32 = 0x3ac4ea;
pub(crate) const WATER_PRIMARY_HOVER: u32 = 0x55d0f2;
pub(crate) const WATER_PRIMARY_INK: u32 = 0x06141a;
pub(crate) const SHELF_PRIMARY: u32 = 0xe59d3b;
pub(crate) const SHELF_PRIMARY_HOVER: u32 = 0xf0ae52;
pub(crate) const SHELF_PRIMARY_INK: u32 = 0x171109;
pub(crate) const ASSISTANT_PRIMARY: u32 = 0x1e56c5;
pub(crate) const ASSISTANT_PRIMARY_HOVER: u32 = 0x2867e0;
pub(crate) const FOCUS_INK: u32 = 0x140b03;
pub(crate) const FOCUS_SUB_INK: u32 = 0x3b2006;

pub(crate) unsafe fn hairline_h(c: &Canvas, x: f32, y: f32, w: f32) {
    c.rect(x, y, w.max(0.), 1., 0.5, HAIRLINE);
}

pub(crate) unsafe fn hairline_v(c: &Canvas, x: f32, y: f32, h: f32) {
    c.rect(x, y, 1., h.max(0.), 0.5, HAIRLINE);
}

#[expect(
    clippy::too_many_arguments,
    reason = "Shared tonal button carries bounds, label typography, active state, and action"
)]
pub(crate) unsafe fn tonal_button(
    w: &mut Window,
    c: &Canvas,
    b: (f32, f32, f32, f32),
    radius: f32,
    label: &str,
    text_size: f32,
    ink: u32,
    active: bool,
    action: Action,
) {
    let hover = c.hover_amount(b, w.figma_hover(b));
    let base = if active { TONAL_ACTIVE } else { TONAL };
    let target = if active {
        motion::mix(TONAL_ACTIVE, 0xffffff, 0.08)
    } else {
        TONAL_HOVER
    };
    c.rect(b.0, b.1, b.2, b.3, radius, motion::mix(base, target, hover));
    if !label.is_empty() {
        c.design_text(
            label,
            b,
            (text_size, 600, render::DESIGN_CENTERED),
            motion::mix(ink, INK, hover * 0.5),
        );
    }
    w.figma_hit(b, action);
}

#[expect(
    clippy::too_many_arguments,
    reason = "Primary button carries bounds, radius, typography, color pair, and action"
)]
pub(crate) unsafe fn solid_button(
    w: &mut Window,
    c: &Canvas,
    b: (f32, f32, f32, f32),
    radius: f32,
    label: &str,
    text_size: f32,
    fill: u32,
    hover_fill: u32,
    ink: u32,
    action: Action,
) {
    let hover = c.hover_amount(b, w.figma_hover(b));
    c.rect(
        b.0,
        b.1,
        b.2,
        b.3,
        radius,
        motion::mix(fill, hover_fill, hover),
    );
    if !label.is_empty() {
        c.design_text(label, b, (text_size, 700, render::DESIGN_CENTERED), ink);
    }
    w.figma_hit(b, action);
}

#[expect(
    clippy::too_many_arguments,
    reason = "Ghost button paints fill only on hover and carries rest/hover colors and action"
)]
pub(crate) unsafe fn ghost_button(
    w: &mut Window,
    c: &Canvas,
    b: (f32, f32, f32, f32),
    radius: f32,
    label: &str,
    text_size: f32,
    ink: u32,
    hover_ink: u32,
    hover_fill: u32,
    action: Action,
) {
    let hover = c.hover_amount(b, w.figma_hover(b));
    if hover > 0.01 {
        let a = (hover * 255.).round().clamp(1., 255.) as u32;
        c.rect(
            b.0,
            b.1,
            b.2,
            b.3,
            radius,
            (a << 24) | (hover_fill & 0xffffff),
        );
    }
    if !label.is_empty() {
        c.design_text(
            label,
            b,
            (text_size, 600, render::DESIGN_CENTERED),
            motion::mix(ink, hover_ink, hover),
        );
    }
    w.figma_hit(b, action);
}

#[expect(
    clippy::too_many_arguments,
    reason = "Icon ghost button paints fill only on hover and carries icon name, size, colors, and action"
)]
pub(crate) unsafe fn icon_ghost(
    w: &mut Window,
    c: &Canvas,
    b: (f32, f32, f32, f32),
    radius: f32,
    icon: &'static str,
    icon_size: f32,
    ink: u32,
    hover_ink: u32,
    hover_fill: u32,
    action: Action,
) {
    let hover = c.hover_amount(b, w.figma_hover(b));
    if hover > 0.01 {
        let a = (hover * 255.).round().clamp(1., 255.) as u32;
        c.rect(
            b.0,
            b.1,
            b.2,
            b.3,
            radius,
            (a << 24) | (hover_fill & 0xffffff),
        );
    }
    c.icon(
        icon,
        b.0 + (b.2 - icon_size) / 2.,
        b.1 + (b.3 - icon_size) / 2.,
        icon_size,
        motion::mix(ink, hover_ink, hover),
    );
    w.figma_hit(b, action);
}

pub(crate) unsafe fn segmented_bar<const N: usize>(
    w: &mut Window,
    c: &Canvas,
    b: (f32, f32, f32, f32),
    items: [(String, bool, Action); N],
) {
    c.rect(b.0, b.1, b.2, b.3, 9., TONAL);
    let pad = 3.;
    let gap = 3.;
    let seg_w = ((b.2 - pad * 2. - gap * (N.saturating_sub(1)) as f32) / N as f32).max(1.);
    let seg_h = (b.3 - pad * 2.).max(1.);
    for (i, (label, selected, action)) in items.into_iter().enumerate() {
        let sb = (
            b.0 + pad + i as f32 * (seg_w + gap),
            b.1 + pad,
            seg_w,
            seg_h,
        );
        let hover = c.hover_amount(sb, w.figma_hover(sb));
        if selected {
            c.rect(
                sb.0,
                sb.1,
                sb.2,
                sb.3,
                6.5,
                motion::mix(TONAL_ACTIVE, 0x353f54, hover),
            );
        } else if hover > 0.01 {
            c.rect(
                sb.0,
                sb.1,
                sb.2,
                sb.3,
                6.5,
                motion::mix(TONAL, TONAL_HOVER, hover),
            );
        }
        c.design_text(
            &label,
            sb,
            (
                10.5,
                if selected { 700 } else { 600 },
                render::DESIGN_CENTERED,
            ),
            if selected {
                0xffffff
            } else {
                motion::mix(GHOST_INK, INK, hover)
            },
        );
        w.figma_hit(sb, action);
    }
}
