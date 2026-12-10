use crate::render::Canvas;

pub fn draw(c: &Canvas, index: usize, x: f32, y: f32, size: f32, tint: u32) {
    let icon = [
        "sliders-horizontal",
        "settings-gear",
        "timer",
        "drop",
        "music-notes",
        "bell",
        "copy",
        "info",
        "chat-bubble",
    ][index.min(8)];
    c.icon_centered_tinted(icon, (x, y, size, size), size * 0.82, tint);
}
