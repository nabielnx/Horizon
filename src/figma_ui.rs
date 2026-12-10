//! Native implementation of the approved Figma frames. Positions are relative
//! to the 591px notch, excluding the grey artboard surrounding the design.
use crate::*;
use chrono::Datelike;

mod calendar_page;
mod dashboard_page;
mod focus_page;
mod music_page;
mod sidebar;
#[cfg(test)]
mod tests;

const AGENDA_INK: u32 = 0x201431;
const AGENDA_MUTED: u32 = 0x493359;
const FOCUS_ACCENT: u32 = 0xff9317;
const SIDEBAR_CENTER_X: f32 = 30.;
const SIDEBAR_FOCUS_DURATION: f32 = 0.34;
const SIDEBAR_HOVER_DURATION: f32 = 0.22;
const SIDEBAR_INACTIVE_INK: u32 = 0x6b7380;
const SIDEBAR_SETTINGS_INK: u32 = 0x737b88;
const SIDEBAR_HOVER_FILL: u32 = 0x1b1f26;
const SIDEBAR_HOVER_BORDER: u32 = 0x2c3340;
const SIDEBAR_HOVER_INK: u32 = 0xeef2f7;

pub(super) const SIDEBAR_ICONS: [(usize, &str); 8] = [
    (0, "music-notes"),
    (monitor::PAGE, "monitor-pulse"),
    (assistant::PAGE, "chat-bubble"),
    (4, "list-checks"),
    (1, "clock"),
    (5, "files"),
    (2, "calendar-dots"),
    (3, "drop"),
];

pub(super) fn sidebar_index(page: usize) -> usize {
    SIDEBAR_ICONS
        .iter()
        .position(|&(id, _)| id == page)
        .unwrap_or(0)
}

fn sidebar_rail_slots(
    selections: [f32; SIDEBAR_ICONS.len()],
    hovers: [f32; SIDEBAR_ICONS.len()],
    available: f32,
) -> [(f32, f32); SIDEBAR_ICONS.len()] {
    let heights = std::array::from_fn::<f32, { SIDEBAR_ICONS.len() }, _>(|i| {
        let sel = selections[i].clamp(0., 1.);
        let hover_swell = 2.0 * hovers[i].clamp(0., 1.) * (1. - sel);
        SIDEBAR_INACTIVE + (SIDEBAR_ACTIVE - SIDEBAR_INACTIVE) * sel + hover_swell
    });
    let sum: f32 = heights.iter().sum();
    let gaps = SIDEBAR_ICONS.len().saturating_sub(1).max(1) as f32;
    let gap = ((available - sum) / gaps).clamp(2.5, SIDEBAR_GAP);
    let mut y = SIDEBAR_TOP;
    std::array::from_fn(|i| {
        let top = y;
        let h = heights[i];
        y += h + gap;
        (top, h)
    })
}

fn with_alpha(rgb: u32, alpha: f32) -> Option<u32> {
    let a = (alpha.clamp(0., 1.) * 255.).round() as u32;
    (a > 0).then_some((a << 24) | (rgb & 0xffffff))
}

fn srgb_channel_linear(channel: u32) -> f32 {
    let c = channel as f32 / 255.;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_channel(linear: f32) -> u32 {
    let c = linear.clamp(0., 1.);
    let srgb = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    };
    (srgb.clamp(0., 1.) * 255.).round() as u32
}

fn relative_luminance(rgb: u32) -> f32 {
    0.2126 * srgb_channel_linear((rgb >> 16) & 255)
        + 0.7152 * srgb_channel_linear((rgb >> 8) & 255)
        + 0.0722 * srgb_channel_linear(rgb & 255)
}

fn clamp_solid_badge_fill(rgb: u32) -> u32 {
    let lum = relative_luminance(rgb);
    if lum > 0.20 {
        let scale = 0.20 / lum;
        let r = linear_to_srgb_channel(srgb_channel_linear((rgb >> 16) & 255) * scale);
        let g = linear_to_srgb_channel(srgb_channel_linear((rgb >> 8) & 255) * scale);
        let b = linear_to_srgb_channel(srgb_channel_linear(rgb & 255) * scale);
        (r << 16) | (g << 8) | b
    } else if lum < 0.045 {
        motion::mix(rgb, 0x4b5563, 0.72)
    } else {
        rgb & 0xffffff
    }
}

fn sidebar_page_fill(page: usize, track: &media::Track) -> u32 {
    match page {
        0 => track.palette.map_or(0x4b5563, |_| {
            clamp_solid_badge_fill(render::wave_front_color(cover_wave_tints(track)[0]))
        }),
        monitor::PAGE => 0x168f68,
        assistant::PAGE => 0x3b6ee8,
        4 => 0x1e8e56,
        1 => 0xd96b08,
        5 => 0xb8741e,
        2 => 0x7c54d6,
        3 => 0x157fa3,
        _ => 0x4b5563,
    }
}

fn cover_wave_tints(track: &media::Track) -> [u32; 2] {
    let restore = |tone: u32, exposure: f32| {
        let channels = [16, 8, 0]
            .map(|shift| ((((tone >> shift) & 255) as f32 - 8.) / exposure).clamp(0., 255.));
        let gain = (150. / channels.into_iter().fold(1_f32, f32::max)).max(1.);
        channels
            .into_iter()
            .zip([16, 8, 0])
            .map(|(v, shift)| ((v * gain).min(255.) as u32) << shift)
            .sum()
    };
    track.palette.map_or([0xcbd0d7; 2], |palette| {
        [restore(palette[0], 0.34), restore(palette[2], 0.16)]
    })
}

fn idle_lyric(track: &media::Track, enabled: bool) -> &str {
    if !enabled {
        i18n::tr("Lirik nonaktif")
    } else if track.title.is_empty() {
        "Horizon"
    } else if !track.lyrics.is_empty() {
        ""
    } else {
        track.lyrics_message()
    }
}
#[derive(Default)]
pub(super) struct CompactActivity {
    owner: Option<usize>,
    playing: bool,
    focusing: bool,
    media_gap: Option<Instant>,
    last_alert: Option<(usize, String)>,
    alert_after_activity: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CompactIndicator {
    None,
    Music,
    Focus,
    Reminder,
}
impl CompactActivity {
    pub fn reset_focus(&mut self) {
        if self.owner == Some(1) {
            self.owner = None;
        }
        self.focusing = false;
    }
    pub fn indicator(
        &self,
        focusing: bool,
        track: &media::Track,
        alert: Option<usize>,
        last_page: usize,
    ) -> CompactIndicator {
        let playing = !track.title.is_empty() && track.playing;
        if alert.is_some() && (self.alert_after_activity || !focusing && !playing) {
            return CompactIndicator::Reminder;
        }
        let page = self.page(alert, focusing, playing, last_page);
        if focusing && (page == 1 || !playing) {
            return CompactIndicator::Focus;
        }
        if playing {
            CompactIndicator::Music
        } else {
            CompactIndicator::None
        }
    }
    pub fn observe_alert(&mut self, alert: Option<&Alert>) {
        let same = match (&self.last_alert, alert) {
            (Some((page, text)), Some(alert)) => *page == alert.page && *text == alert.text,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.last_alert = alert.map(|alert| (alert.page, alert.text.clone()));
            self.alert_after_activity = alert.is_some();
        }
    }
    pub fn observe_track(&mut self, track: &media::Track, focusing: bool) {
        // Providers can briefly clear metadata between automatically queued
        // songs. Such a gap is not an intentional pause/resume activation.
        let playing = if track.title.is_empty() || track.updated.is_none() && !track.playing {
            let gap = self.media_gap.get_or_insert_with(Instant::now);
            if gap.elapsed().as_secs_f32() < 1. {
                self.playing
            } else {
                false
            }
        } else {
            self.media_gap = None;
            track.playing
        };
        self.observe(playing, focusing);
    }
    pub fn observe(&mut self, playing: bool, focusing: bool) {
        if playing && !self.playing {
            self.owner = Some(0);
            self.alert_after_activity = false;
        }
        if focusing && !self.focusing {
            self.owner = Some(1);
            self.alert_after_activity = false;
        }
        self.playing = playing;
        self.focusing = focusing;
    }
    pub fn page(
        &self,
        alert: Option<usize>,
        focusing: bool,
        playing: bool,
        last_page: usize,
    ) -> usize {
        if self.alert_after_activity
            && let Some(page) = alert
        {
            return page.min(5);
        }
        match self.owner {
            Some(0) if playing => 0,
            Some(1) if focusing => 1,
            _ if focusing => 1,
            _ if playing => 0,
            _ => alert.unwrap_or(last_page).min(5),
        }
    }
}

unsafe fn mono_badge(c: &Canvas, icon: &'static str, b: (f32, f32, f32, f32)) {
    c.glass_button(b, b.2 * 0.28, false);
    c.icon(
        icon,
        b.0 + b.2 * 0.12,
        b.1 + b.3 * 0.12,
        b.2 * 0.76,
        0xffffff,
    );
}
unsafe fn asset(c: &Canvas, name: &'static str, b: (f32, f32, f32, f32)) {
    let bytes: &[u8] = match name {
        "nav-music" => include_bytes!("../assets/figma/nav-music.png"),
        "media-lyrics" => include_bytes!("../assets/figma/media-lyrics-glyph.png"),
        "media-previous" => include_bytes!("../assets/figma/media-previous.png"),
        "media-pause" => include_bytes!("../assets/figma/media-pause-glyph.png"),
        "media-next" => include_bytes!("../assets/figma/media-next.png"),
        "peek-pause" => include_bytes!("../assets/figma/peek-pause-glyph.png"),
        "spotify" => include_bytes!("../assets/figma/spotify.png"),
        "repeat" => include_bytes!("../assets/figma/repeat.png"),
        "fire" => include_bytes!("../assets/figma/fire.png"),
        "edit-event" => include_bytes!("../assets/figma/edit-event.png"),
        "delete-event" => include_bytes!("../assets/figma/delete-event.png"),
        _ => return,
    };
    let b = if name == "nav-music" {
        b
    } else {
        c.scaled_icon_bounds(b)
    };
    let _ = c.design_asset(name, bytes, b);
}
unsafe fn label(c: &Canvas, text: &str, b: (f32, f32, f32), style: (f32, u16, u32, u8)) {
    c.design_text(
        text,
        (b.0, b.1, b.2, style.0 * 1.6),
        (style.0, style.1, style.3),
        style.2,
    );
}

impl Window {
    pub(super) fn companion_visible(&self) -> bool {
        if self.settings {
            return self.page == 7;
        }
        let state = self.shared.borrow();
        let (playing, has_track) = state
            .media
            .as_ref()
            .and_then(|m| {
                m.snapshot
                    .lock()
                    .ok()
                    .map(|t| (t.playing, !t.title.is_empty()))
            })
            .unwrap_or_default();
        if self.expanded {
            self.page == 0 && !has_track
        } else {
            match self.mode {
                shell_policy::Mode::Compact => {
                    !playing && state.running.is_none() && state.alert.is_none()
                }
                shell_policy::Mode::Peek => !has_track,
                _ => false,
            }
        }
    }
    pub(super) unsafe fn draw_companion(
        &mut self,
        c: &Canvas,
        b: (f32, f32, f32, f32),
        design: bool,
    ) {
        let (scale, offset) = if design {
            self.figma_transform()
        } else {
            (1., 0.)
        };
        let pointer = (
            (self.pointer.0 as f32 - offset) / scale,
            self.pointer.1 as f32,
        );
        let hover =
            pointer.0 >= b.0 && pointer.0 < b.0 + b.2 && pointer.1 >= b.1 && pointer.1 < b.1 + b.3;
        let look = self.companion_pointer.map_or((0., 0.), |position| {
            mascot::cursor_look(position, (b.0 * scale + offset, b.1, b.2 * scale, b.3))
        });
        let motion = self.shared.borrow().data.settings.motion && !self.offscreen;
        let interacting = hover || !self.settings && self.hovered;
        c.presence_eyes(b, self.companion.eyes(motion, interacting, look));
        if design {
            self.figma_hit(b, Action::PetMascot);
        } else {
            self.hit(
                b.0 as i32,
                b.1 as i32,
                b.2 as i32,
                b.3 as i32,
                Action::PetMascot,
            );
        }
    }
    unsafe fn figma_lyric(
        &self,
        c: &Canvas,
        track: &media::Track,
        settings: &model::Settings,
        b: (f32, f32, f32, f32),
        style: (f32, u16, u8),
    ) {
        if !settings.show_lyrics || track.lyrics.is_empty() {
            c.design_text(idle_lyric(track, settings.show_lyrics), b, style, 0xffffff);
            return;
        }
        let position = track.position_now();
        let frame = track.lyric_frame(position, settings.motion);
        c.push_design_clip(b);
        if let Some((index, fade)) = frame.outgoing {
            let line = &track.lyrics[index];
            let next = track.next_lyric_time(index);
            let (overlap, lift) = if frame.active.is_some() {
                (0.5, 9.)
            } else {
                (1., 0.)
            };
            c.design_karaoke(
                line,
                (line.playback_end(next), next),
                (b.0, b.1 - lift - 7. * fade, b.2, b.3),
                style,
                true,
                overlap * (1. - fade),
            );
        }
        if let Some(index) = frame.active {
            c.design_karaoke(
                &track.lyrics[index],
                (position, track.next_lyric_time(index)),
                (b.0, b.1 + 2. * (1. - frame.entry), b.2, b.3),
                style,
                true,
                0.88 + 0.12 * frame.entry,
            );
        }
        c.pop_design_clip();
    }
    pub(super) fn figma_transform(&self) -> (f32, f32) {
        let width = self.client_width(&self.shared.borrow().data.settings) as f32;
        if self.expanded && self.page >= 3 {
            (1., 0.)
        } else if !self.expanded && self.mode == shell_policy::Mode::Compact {
            (1., (width - 591.) / 2.)
        } else {
            (
                (width / 591.).min(1.),
                if self.expanded {
                    0.
                } else {
                    ((width - 591.) / 2.).max(0.)
                },
            )
        }
    }
    unsafe fn figma_idle_wave(
        &mut self,
        c: &Canvas,
        state: &Shared,
        track: &media::Track,
        b: (f32, f32, f32, f32),
    ) {
        let position = track.position_now();
        let progress = if track.duration > 0. {
            (position / track.duration).clamp(0., 1.) as f32
        } else {
            0.
        };
        let motion = state.data.settings.motion;
        let compact = !self.expanded && self.mode == shell_policy::Mode::Compact;
        let rail_h = if compact { 0. } else { 4. };
        let bottom = b.1 + b.3;
        let rail_center = if compact { bottom } else { bottom - 3.5 };
        c.mini_wave_tinted(
            (
                b.0 - 2.,
                rail_center - 5. - rail_h / 2.,
                b.2 + 4.,
                (b.3 - 6.).clamp(2.2, 14.),
            ),
            progress,
            if motion { position * 1.8 } else { 0. },
            motion && track.playing,
            Some(cover_wave_tints(track)),
            rail_h,
        );
        if !compact {
            let thumb = 11.;
            c.ellipse(
                b.0 + b.2 * progress - thumb / 2.,
                rail_center - thumb / 2.,
                thumb,
                thumb,
                0xffffff,
            );
            let hit_top = b.1.min(rail_center - thumb / 2.);
            let hit_bottom = (b.1 + b.3).max(rail_center + thumb / 2.);
            if track.can_seek {
                self.figma_hit((b.0, hit_top, b.2, hit_bottom - hit_top), Action::Seek);
            }
        }
    }
    unsafe fn figma_peek_playback(&mut self, c: &Canvas, track: &media::Track) {
        unsafe {
            let b = (518., 29., 40., 39.);
            if track.title.is_empty() {
                self.draw_companion(c, (509., 27., 58., 43.), true);
                return;
            }
            let hover = self.figma_hover(b);
            let dy = c.glass_button(b, 11., hover);
            if track.playing {
                asset(c, "peek-pause", (b.0, b.1 + dy, b.2, b.3));
            } else {
                c.icon_centered("play", (b.0, b.1 + dy, b.2, b.3), 24.);
            }
            self.figma_hit(b, Action::Media(0));
        }
    }
    pub(super) fn figma_hit(&mut self, b: (f32, f32, f32, f32), action: Action) {
        let (scale, offset) = self.figma_transform();
        self.hit(
            (b.0 * scale + offset).round() as i32,
            b.1.round() as i32,
            (b.2 * scale).round() as i32,
            b.3.round() as i32,
            action,
        );
    }
    pub(super) fn figma_hover(&self, b: (f32, f32, f32, f32)) -> bool {
        let (scale, offset) = self.figma_transform();
        let p = (
            (self.pointer.0 as f32 - offset) / scale,
            self.pointer.1 as f32,
        );
        p.0 >= b.0 && p.0 < b.0 + b.2 && p.1 >= b.1 && p.1 < b.1 + b.3
    }
    unsafe fn figma_plate(
        &mut self,
        c: &Canvas,
        b: (f32, f32, f32, f32),
        radius: f32,
        action: Action,
    ) -> f32 {
        let hover = self.figma_hover(b);
        let dy = c.glass_button(b, radius, hover);
        self.figma_hit(b, action);
        dy
    }
    unsafe fn figma_asset_button(
        &mut self,
        c: &Canvas,
        name: &'static str,
        b: (f32, f32, f32, f32),
        action: Action,
    ) {
        unsafe {
            // Every transport shares one opaque surface. Raster assets contain
            // glyphs only, so hover never stacks a second baked-in plate/rim.
            if name.starts_with("media-") {
                let dy = self.figma_plate(c, b, 17., action);
                asset(c, name, (b.0, b.1 + dy, b.2, b.3));
                return;
            }
            let hit = if b.2 <= 18. && b.3 <= 18. {
                (b.0 - (24. - b.2) / 2., b.1 - (24. - b.3) / 2., 24., 24.)
            } else {
                b
            };
            let hover = self.figma_hover(hit);
            if matches!(action, Action::EditEvent(_) | Action::DeleteEvent(_)) {
                let plate = (hit.0 + 2., hit.1 + 2., hit.2 - 4., hit.3 - 4.);
                let dy = c.glass_button(plate, 6., hover);
                asset(c, name, (b.0, b.1 + dy, b.2, b.3));
                self.figma_hit(hit, action);
                return;
            }
            let light = c.hover_amount(b, hover);
            let press = c.animate_value(b, 1, f32::from(hover && self.pressed), motion::PRESS);
            let dy = if self.shared.borrow().data.settings.motion {
                -light + press * 2.
            } else {
                0.
            };
            if matches!(name, "calendar-back" | "calendar-next") {
                c.icon(
                    if name == "calendar-back" {
                        "chevron-left"
                    } else {
                        "chevron-right"
                    },
                    b.0 - 2.,
                    b.1 - 2. + dy,
                    20.,
                    0xffffff,
                );
            } else {
                asset(c, name, (b.0, b.1 + dy, b.2, b.3));
            }
            if light > 0.001 {
                c.outline(
                    hit.0,
                    hit.1 + dy,
                    hit.2,
                    hit.3,
                    hit.2 * 0.28,
                    motion::mix(0x555555, 0xaaaaaa, light),
                );
            }
            self.figma_hit(hit, action);
        }
    }
    unsafe fn figma_toggle_plate(
        &mut self,
        c: &Canvas,
        b: (f32, f32, f32, f32),
        radius: f32,
        action: Action,
        active: bool,
    ) -> f32 {
        let dy = c.glass_content(b, radius, self.figma_hover(b), Some(active), |_| {});
        self.figma_hit(b, action);
        dy
    }
    pub(super) unsafe fn draw_figma(&mut self, c: &Canvas, state: &Shared) -> bool {
        unsafe {
            let s = &state.data.settings;
            let width = self.client_width(s) as f32;
            let mut track = state
                .media
                .as_ref()
                .and_then(|m| m.snapshot.lock().ok().map(|t| t.clone()))
                .unwrap_or_default();
            if let Some(scrub) = self
                .scrubbing
                .filter(|scrub| scrub.generation == track.generation)
            {
                track.position = scrub.fraction(self.pointer.0) * track.duration;
                track.updated = None;
            }
            let idle = self.idle_geometry();
            let nw = idle.width + (width - idle.width) * self.expansion;
            let nh = idle.height + (host_height() as f32 - idle.height) * self.expansion;
            let glass = self.idle_glass();
            if glass < 0.999
                && let Some(fill) = with_alpha(0x000000, 1. - glass)
            {
                c.rect((width - nw) / 2., 0., nw, nh, 0., fill);
            }
            if self.mode == shell_policy::Mode::Indicator && self.expansion < 0.01 {
                return true;
            }
            let (scale, offset) = self.figma_transform();
            c.design_transform(scale, offset);
            if !self.expanded {
                if self.mode == shell_policy::Mode::Compact {
                    let floating = self.island_style.sample(Instant::now());
                    let compact_width = self.compact_width(floating);
                    let compact_height = layout::compact_height(floating);
                    let left = (591. - compact_width) / 2.;
                    let indicator = self.compact_activity.indicator(
                        state.running.is_some(),
                        &track,
                        state.alert.as_ref().map(|a| a.page),
                        self.page,
                    );
                    let icon_right = compact_width - 47. + 15. * floating;
                    let content_left = 56. - 10. * floating;
                    let content_right = if indicator == CompactIndicator::None {
                        compact_width - 33.
                    } else {
                        icon_right - 9.
                    };
                    let text_width = content_right - content_left;
                    let quiet = !track.playing && state.running.is_none() && state.alert.is_none();
                    let opacity = 0.28 + 0.72 * self.compact_activity_progress;
                    let fading = !quiet && s.motion && opacity < 0.999;
                    if fading {
                        c.push_design_opacity((left, 0., compact_width, compact_height), opacity);
                    }
                    if !quiet && s.album_colors && track.palette.is_some() {
                        c.design_glow_scaled(
                            (left, 0., compact_width, compact_height),
                            self.palette.sample(Instant::now())[0],
                            1. - 0.52 * glass,
                        );
                    }
                    // The supplied compact reference has a 29px music plate,
                    // separate from the shell contour applied by the window region.
                    let context = self.compact_activity.page(
                        state.alert.as_ref().map(|a| a.page),
                        state.running.is_some(),
                        track.playing,
                        self.page,
                    );
                    let icon_size = 29. - 5. * floating;
                    let icon_bounds = (
                        left + 18. - 10. * floating,
                        (compact_height - icon_size) / 2.,
                        icon_size,
                        icon_size,
                    );
                    if quiet {
                        self.draw_companion(
                            c,
                            (left, 0., 65. - 5. * floating, compact_height),
                            true,
                        );
                        if let Some(notice) = &self.power_notice {
                            label(
                                c,
                                &notice.text(),
                                (
                                    left + 65.,
                                    (compact_height - 14.4) / 2.,
                                    (compact_width - 79.).max(1.),
                                ),
                                (9., 600, 0xffffff, 1),
                            );
                        } else {
                            let time = Local::now().format("%H:%M").to_string();
                            let size = 24. - 4. * floating;
                            let text_width = c.design_measure(&time, 110., (size, 600, 0)).0;
                            c.design_glass_clock_sized(
                                &time,
                                (
                                    left + compact_width - 18. - text_width,
                                    (compact_height - size * 1.5) / 2.,
                                    text_width + 1.,
                                    size * 1.5,
                                ),
                                size,
                            );
                        }
                    } else {
                        let mut cover_drawn = false;
                        let dy = c.glass_content(
                            icon_bounds,
                            8.,
                            self.figma_hover(icon_bounds),
                            None,
                            |b| {
                                cover_drawn = context == 0
                                    && track.cover.as_ref().is_some_and(|bytes| {
                                        c.cover_rect(
                                            &format!(
                                                "{}|{}|{}",
                                                track.title, track.artist, track.cover_revision
                                            ),
                                            bytes,
                                            (b.0 + 1.2, b.1 + 1.2, b.2 - 2.4, b.3 - 2.4),
                                            6.8,
                                        )
                                        .is_ok()
                                    });
                            },
                        );
                        if !cover_drawn {
                            c.icon_centered(
                                [
                                    "music-notes",
                                    "timer",
                                    "calendar-dots",
                                    "drop",
                                    "list-checks",
                                    "files",
                                ][context],
                                (
                                    icon_bounds.0,
                                    icon_bounds.1 + dy,
                                    icon_bounds.2,
                                    icon_bounds.3,
                                ),
                                22. - 3. * floating,
                            );
                        }
                        if let Some(notice) = &self.power_notice {
                            label(
                                c,
                                &notice.text(),
                                (left + content_left, 7. - 3. * floating, text_width),
                                (10.5, 600, 0xffffff, 1),
                            );
                        } else if let Some(alert) = &state.alert {
                            label(
                                c,
                                &alert.text,
                                (left + content_left, 7. - 3. * floating, text_width),
                                (12., 700, 0xffffff, 1),
                            );
                        } else if context == 1 && state.running.is_some() {
                            let seconds = remaining(state);
                            let (minutes, seconds) = (seconds / 60, seconds % 60);
                            let caption = if state.data.focus.phase == focus::Phase::Break {
                                i18n::format!(
                                    "{:02}:{:02} · Jeda",
                                    "{:02}:{:02} · Break",
                                    minutes,
                                    seconds
                                )
                            } else {
                                i18n::format!(
                                    "{:02}:{:02} · Fokus",
                                    "{:02}:{:02} · Focus",
                                    minutes,
                                    seconds
                                )
                            };
                            label(
                                c,
                                &caption,
                                (left + content_left, 12. - 5. * floating, text_width),
                                (12., 700, 0xffffff, 1),
                            );
                        } else {
                            self.figma_lyric(
                                c,
                                &track,
                                s,
                                (left + content_left, 10. - 5. * floating, text_width, 21.),
                                (13. - 0.5 * floating, 700, 1),
                            );
                        }
                        if track.playing && context == 0 {
                            let wave_height = 15. - 4. * floating;
                            self.figma_idle_wave(
                                c,
                                state,
                                &track,
                                (
                                    left + content_left,
                                    compact_height - wave_height,
                                    text_width,
                                    wave_height,
                                ),
                            );
                        }
                    }
                    if indicator != CompactIndicator::None {
                        let size = 30. - 6. * floating;
                        let b = (
                            left + icon_right,
                            (compact_height - size) / 2.,
                            32. - 8. * floating,
                            size,
                        );
                        c.glass_button(b, size / 2., false);
                        match indicator {
                            CompactIndicator::Music => {
                                let phase = if s.motion {
                                    track.position_now() as f32 * 5.
                                } else {
                                    0.
                                };
                                for i in 0..4 {
                                    let h = (5.
                                        + ((phase + i as f32 * 1.7).sin() * 0.5 + 0.5) * 10.)
                                        * (1. - 0.2 * floating);
                                    let x = b.0 + b.2 / 2. - 6.75 + i as f32 * 4.5;
                                    c.line(
                                        (x, b.1 + b.3 / 2. - h / 2.),
                                        (x, b.1 + b.3 / 2. + h / 2.),
                                        2.,
                                        0xffffff,
                                    );
                                }
                            }
                            CompactIndicator::Focus => {
                                c.icon_centered("timer", b, 19. - 3. * floating)
                            }
                            CompactIndicator::Reminder => {
                                c.icon_centered("bell", b, 18. - 2. * floating)
                            }
                            CompactIndicator::None => unreachable!(),
                        }
                    }
                    if fading {
                        c.pop_design_opacity();
                    }
                    self.figma_hit((left, 0., compact_width, compact_height), Action::OpenAlert);
                } else if let Some(alert) = &state.alert {
                    let accent = if alert.is_water { 0x5cb8d1 } else { 0xe0858c };
                    let glow = if alert.is_water { 0x163442 } else { 0x442228 };
                    c.design_glow_scaled((0., 0., 591., 101.), glow, 1. - 0.52 * glass);
                    c.rect(28., 22., 48., 48., 13., accent);
                    c.outline(28.5, 22.5, 47., 47., 12.5, 0x2effffff);
                    c.icon(
                        if alert.is_water { "drop" } else { "bell" },
                        41.,
                        35.,
                        22.,
                        0xffffff,
                    );
                    label(
                        c,
                        i18n::tr("PENGINGAT"),
                        (90., 22., 334.),
                        (10.5, 700, accent, 0),
                    );
                    label(c, &alert.text, (90., 40., 334.), (14.5, 600, 0xffffff, 0));
                    let primary_fill = if alert.is_water { 0x157794 } else { 0x1e8e56 };
                    let primary_label = if alert.is_water {
                        format!("+{} ml", s.cup.max(50))
                    } else {
                        i18n::tr("Buka").to_owned()
                    };
                    c.rect(434., 31., 80., 34., 10., primary_fill);
                    c.outline(434.5, 31.5, 79., 33., 9.5, 0x2effffff);
                    label(c, &primary_label, (434., 41., 80.), (11., 700, 0xffffff, 1));
                    self.figma_hit(
                        (434., 31., 80., 34.),
                        if alert.is_water {
                            Action::Drink
                        } else {
                            Action::OpenAlert
                        },
                    );
                    c.rect(522., 31., 34., 34., 10., 0x1e2229);
                    c.outline(522.5, 31.5, 33., 33., 9.5, 0x353c47);
                    c.icon("x", 533., 42., 12., 0xd1d8e0);
                    self.figma_hit((522., 31., 34., 34.), Action::DismissAlert);
                    self.figma_hit((28., 8., 400., 84.), Action::OpenAlert);
                } else if track.playing {
                    if s.album_colors {
                        c.design_glow_scaled(
                            (0., 0., 591., 101.),
                            self.palette.sample(Instant::now())[0],
                            1. - 0.52 * glass,
                        );
                    }
                    self.figma_cover(c, &track, (28., 14., 64., 64.));
                    label(c, &track.title, (108., 22., 160.), (16., 600, 0xffffff, 0));
                    label(c, &track.artist, (108., 50., 160.), (12., 600, 0xffffff, 0));
                    c.rect(
                        276.,
                        30.,
                        1.,
                        41.,
                        0.,
                        if glass > 0.01 { 0x38ffffff } else { 0x434343 },
                    );
                    self.figma_lyric(c, &track, s, (292., 27., 196., 20.), (11.5, 600, 0));
                    self.figma_idle_wave(c, state, &track, (292., 49., 196., 12.));
                    label(
                        c,
                        &crate::ui::clock(track.position_now()),
                        (292., 65., 80.),
                        (9.5, 600, 0xffffff, 0),
                    );
                    label(
                        c,
                        &crate::ui::clock(track.duration),
                        (408., 65., 80.),
                        (9.5, 600, 0xffffff, 4),
                    );
                    self.figma_peek_playback(c, &track);
                    self.figma_hit((28., 8., 475., 80.), Action::OpenAlert);
                } else {
                    self.figma_dashboard(c, state, &track);
                }
                c.design_scale(1.);
                return true;
            }
            c.rect(0., 0., width.max(591.), host_height() as f32, 0., 0x000000);
            let lyrics_reveal = if self.page == 0 {
                c.animate_value(
                    (-1., -1., 0., 0.),
                    5,
                    f32::from(s.show_lyrics || self.spotify_search.open),
                    motion::PAGE,
                )
            } else {
                0.
            };
            if self.page == 0 && s.album_colors && track.palette.is_some() {
                c.design_glow_at(
                    (0., 0., width.max(591.), host_height() as f32),
                    self.palette.sample(Instant::now())[0],
                );
                if lyrics_reveal > 0. {
                    c.lyric_glow(
                        (382., 0., width.max(591.) - 402., host_height() as f32),
                        self.palette.sample(Instant::now()),
                        self.lyric_glow_phase,
                        self.lyric_glow_seed,
                        lyrics_reveal * (1. - 0.55 * self.spotify_search_progress(s.motion)),
                    );
                }
            }
            self.figma_sidebar(c, &track);
            match self.page {
                0 => self.figma_music(c, state, &track, lyrics_reveal),
                1 => self.figma_focus(c, state),
                2 => {
                    self.figma_calendar(c, state);
                }
                _ => {}
            }
            c.design_scale(1.);
            self.draw_expanded_alert_pill(c, state, width);
            true
        }
    }
    pub(super) unsafe fn draw_expanded_alert_pill(
        &mut self,
        c: &Canvas,
        state: &Shared,
        width: f32,
    ) {
        let Some(alert) = &state.alert else {
            return;
        };
        let accent = if alert.is_water { 0x5cb8d1 } else { 0xe0858c };
        let fill = if alert.is_water { 0x142832 } else { 0x2a181c };
        let border = if alert.is_water { 0x336f85 } else { 0x73353e };
        let max_w = (width - 176.).clamp(120., 320.);
        let text_w = c.measure_text(&alert.text, 9.5, true).ceil();
        let pill_w = (24. + text_w + 26.).clamp(108., max_w);
        let px = ((width - pill_w) / 2.).clamp(70., (width - 90. - pill_w).max(70.));
        let py = 4.;
        let ph = 20.;
        c.rect(px, py, pill_w, ph, 10., fill);
        c.outline(px + 0.5, py + 0.5, pill_w - 1., ph - 1., 9.5, border);
        c.icon(
            if alert.is_water { "drop" } else { "bell" },
            px + 7.,
            py + 5.,
            10.,
            accent,
        );
        c.text(
            &alert.text,
            px + 21.,
            py + 3.5,
            (pill_w - 43.).max(40.),
            9.5,
            true,
            0xffffff,
        );
        let close_x = px + pill_w - 20.;
        let close_hover = self.pointer.0 >= close_x as i32
            && self.pointer.0 < (px + pill_w) as i32
            && self.pointer.1 >= py as i32
            && self.pointer.1 < (py + ph) as i32;
        c.icon(
            "x",
            close_x + 5.,
            py + 5.5,
            9.,
            if close_hover { 0xffffff } else { 0xd1d8e0 },
        );
        self.hits.splice(
            0..0,
            [
                Hit {
                    x: close_x as i32,
                    y: py as i32,
                    w: 20,
                    h: ph as i32,
                    action: Action::DismissAlert,
                },
                Hit {
                    x: px as i32,
                    y: py as i32,
                    w: (pill_w - 20.) as i32,
                    h: ph as i32,
                    action: Action::OpenAlert,
                },
            ],
        );
    }
}
