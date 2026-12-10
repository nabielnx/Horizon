//! Native implementation of the approved Figma frames. Positions are relative
//! to the 591px notch, excluding the grey artboard surrounding the design.
use crate::*;
use chrono::Datelike;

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
    unsafe fn figma_cover(&mut self, c: &Canvas, track: &media::Track, b: (f32, f32, f32, f32)) {
        unsafe {
            if track.title.is_empty() {
                self.draw_companion(c, b, true);
                return;
            }
            let drawn = track.cover.as_ref().is_some_and(|bytes| {
                let result = c.cover_rect(
                    &format!("{}|{}|{}", track.title, track.artist, track.cover_revision),
                    bytes,
                    b,
                    13.,
                );
                match result {
                    Ok(()) => {
                        self.cover_render_error.borrow_mut().clear();
                        true
                    }
                    Err(error) => {
                        *self.cover_render_error.borrow_mut() = error.to_string();
                        false
                    }
                }
            });
            if !drawn {
                c.rect(b.0, b.1, b.2, b.3, 13., 0x232323);
                asset(
                    c,
                    "nav-music",
                    (b.0 + (b.2 - 40.) / 2., b.1 + (b.3 - 40.) / 2., 40., 40.),
                );
            }
        }
    }
    pub(super) unsafe fn figma_sidebar(&mut self, c: &Canvas, track: &media::Track) {
        let bottom = sidebar_bottom();
        let available = bottom - SIDEBAR_TOP;
        let max_scroll = sidebar_max_scroll(SIDEBAR_ICONS.len());
        let scroll = self.sidebar_scroll.clamp(0., max_scroll);
        let animate = self.shared.borrow().data.settings.motion;
        let slot_key = |i: usize| (14., 1000. + i as f32 * 40., SIDEBAR_ACTIVE, SIDEBAR_ACTIVE);

        let selections = std::array::from_fn::<f32, { SIDEBAR_ICONS.len() }, _>(|i| {
            let (page, _) = SIDEBAR_ICONS[i];
            c.animate_value(
                slot_key(i),
                2,
                f32::from(page == self.page),
                SIDEBAR_FOCUS_DURATION,
            )
        });
        // Hover bands use selection-only slots so hover swell never oscillates hit detection.
        let base_slots = sidebar_rail_slots(selections, [0.; SIDEBAR_ICONS.len()], available);
        let hovered = std::array::from_fn::<bool, { SIDEBAR_ICONS.len() }, _>(|i| {
            let (top, h) = base_slots[i];
            let band_top = if i == 0 {
                (SIDEBAR_TOP - 2.).min(top - scroll)
            } else {
                let (prev_top, prev_h) = base_slots[i - 1];
                ((prev_top + prev_h + top) * 0.5 - scroll).max(SIDEBAR_TOP - 2.)
            };
            let band_bottom = if i + 1 == SIDEBAR_ICONS.len() {
                (bottom + 2.).max(top + h - scroll)
            } else {
                let (next_top, _) = base_slots[i + 1];
                ((top + h + next_top) * 0.5 - scroll).min(bottom + 2.)
            };
            band_bottom > band_top && self.figma_hover((8., band_top, 44., band_bottom - band_top))
        });
        let hovers = std::array::from_fn::<f32, { SIDEBAR_ICONS.len() }, _>(|i| {
            c.animate_value(
                slot_key(i),
                0,
                f32::from(hovered[i]),
                SIDEBAR_HOVER_DURATION,
            )
        });
        let presses = std::array::from_fn::<f32, { SIDEBAR_ICONS.len() }, _>(|i| {
            c.animate_value(
                slot_key(i),
                1,
                f32::from(self.pressed && hovered[i]),
                motion::PRESS,
            )
        });
        let slots = sidebar_rail_slots(selections, hovers, available);

        c.push_design_clip((4., SIDEBAR_TOP - 4., 54., available + 8.));

        for (i, (page, icon)) in SIDEBAR_ICONS.into_iter().enumerate() {
            let (raw_y, slot_h) = slots[i];
            let y = raw_y - scroll;
            let hit_y = y.max(SIDEBAR_TOP);
            let hit_h = (y + slot_h).min(bottom) - hit_y;
            if hit_h <= 0. {
                continue;
            }
            let sel = selections[i].clamp(0., 1.);
            let hover = hovers[i].clamp(0., 1.);
            let press = presses[i].clamp(0., 1.);
            let inactive_hover = hover * (1. - sel);
            let press_shrink = if animate { press * 1.4 } else { 0. };
            let vis_size = (slot_h - press_shrink).max(18.);
            let plate = (
                SIDEBAR_CENTER_X - vis_size * 0.5,
                y + (slot_h - vis_size) * 0.5,
                vis_size,
                vis_size,
            );
            let radius = 7.0 + 3.5 * sel + 1.0 * inactive_hover;
            let solid_fill = sidebar_page_fill(page, track);
            let active_fill = motion::mix(solid_fill, 0xffffff, 0.07 * hover);
            let plate_alpha = sel.max(inactive_hover * 0.92);
            if plate_alpha > 0.01 {
                let fill_rgb = if sel > 0.001 {
                    motion::mix(SIDEBAR_HOVER_FILL, active_fill, sel / plate_alpha)
                } else {
                    SIDEBAR_HOVER_FILL
                };
                if let Some(fill) = with_alpha(fill_rgb, plate_alpha) {
                    c.rect(plate.0, plate.1, plate.2, plate.3, radius, fill);
                }
                if sel > 0.001 {
                    if let Some(rim) = with_alpha(0xffffff, sel * (0.14 + 0.06 * hover)) {
                        c.outline(
                            plate.0 + 0.5,
                            plate.1 + 0.5,
                            plate.2 - 1.,
                            plate.3 - 1.,
                            (radius - 0.5).max(1.),
                            rim,
                        );
                    }
                } else if let Some(border) = with_alpha(SIDEBAR_HOVER_BORDER, inactive_hover * 0.85)
                {
                    c.outline(
                        plate.0 + 0.5,
                        plate.1 + 0.5,
                        plate.2 - 1.,
                        plate.3 - 1.,
                        (radius - 0.5).max(1.),
                        border,
                    );
                }
            }

            let rest_to_hover = motion::mix(SIDEBAR_INACTIVE_INK, SIDEBAR_HOVER_INK, hover);
            let icon_color = motion::mix(rest_to_hover, 0xffffff, sel);
            let icon_size = 14.5 + 7.5 * sel + 2.0 * inactive_hover - press_shrink * 0.35;
            c.icon_centered_tinted(icon, plate, icon_size, icon_color);

            let hit = (
                SIDEBAR_CENTER_X - SIDEBAR_ACTIVE * 0.5,
                hit_y,
                SIDEBAR_ACTIVE,
                hit_h,
            );
            self.figma_hit(hit, Action::Page(page));
        }
        c.pop_design_clip();

        if max_scroll > 0. {
            let track_h = bottom - SIDEBAR_TOP;
            let thumb = (track_h * track_h / (track_h + max_scroll)).max(20.);
            c.rect(56., SIDEBAR_TOP, 1., track_h, 0.5, 0x434343);
            c.rect(
                56.,
                SIDEBAR_TOP + (track_h - thumb) * scroll / max_scroll,
                1.,
                thumb,
                0.5,
                0xb8b8b8,
            );
        }

        let settings_y = sidebar_settings_y();
        c.rect(
            SIDEBAR_CENTER_X - 8.,
            (bottom + settings_y) * 0.5,
            16.,
            1.,
            0.5,
            0x2a2f37,
        );
        let settings_bounds = (
            SIDEBAR_CENTER_X - SIDEBAR_SETTINGS_SIZE * 0.5,
            settings_y,
            SIDEBAR_SETTINGS_SIZE,
            SIDEBAR_SETTINGS_SIZE,
        );
        let settings_hovered =
            self.figma_hover((8., settings_y - 2., 44., SIDEBAR_SETTINGS_SIZE + 4.));
        let settings_key = (17., 1400., SIDEBAR_SETTINGS_SIZE, SIDEBAR_SETTINGS_SIZE);
        let settings_hover = c.animate_value(
            settings_key,
            0,
            f32::from(settings_hovered),
            SIDEBAR_HOVER_DURATION,
        );
        let settings_press = c.animate_value(
            settings_key,
            1,
            f32::from(self.pressed && settings_hovered),
            motion::PRESS,
        );
        let settings_shrink = if animate { settings_press * 1.2 } else { 0. };
        let settings_vis = SIDEBAR_SETTINGS_SIZE - settings_shrink;
        let settings_plate = (
            SIDEBAR_CENTER_X - settings_vis * 0.5,
            settings_y + settings_shrink * 0.5,
            settings_vis,
            settings_vis,
        );
        if settings_hover > 0.01 {
            if let Some(fill) = with_alpha(SIDEBAR_HOVER_FILL, settings_hover * 0.92) {
                c.rect(
                    settings_plate.0,
                    settings_plate.1,
                    settings_plate.2,
                    settings_plate.3,
                    8.,
                    fill,
                );
            }
            if let Some(border) = with_alpha(SIDEBAR_HOVER_BORDER, settings_hover * 0.8) {
                c.outline(
                    settings_plate.0 + 0.5,
                    settings_plate.1 + 0.5,
                    settings_plate.2 - 1.,
                    settings_plate.3 - 1.,
                    7.5,
                    border,
                );
            }
        }
        let settings_color = motion::mix(SIDEBAR_SETTINGS_INK, SIDEBAR_HOVER_INK, settings_hover);
        let settings_icon = 17.0 + 2.0 * settings_hover - settings_shrink * 0.35;
        c.icon_centered_tinted(
            "settings-gear",
            settings_plate,
            settings_icon,
            settings_color,
        );
        self.figma_hit(settings_bounds, Action::Settings);
    }
    unsafe fn figma_music(
        &mut self,
        c: &Canvas,
        state: &Shared,
        track: &media::Track,
        lyrics_reveal: f32,
    ) {
        unsafe {
            let panel_width = (state.data.settings.width as f32).max(591.);
            let extra = (panel_width - 374.) * (1. - lyrics_reveal);
            let rail_width = 210. + extra;
            let button_step = 57. + extra / 4.;
            let button = |index| (73. + button_step * index, 187., 50., 50.);
            // Cover bottom aligns with the source row; keep a 12px text gutter.
            self.figma_cover(c, track, (73., 20., 99., 99.));
            let title = if track.title.is_empty() {
                i18n::tr("Tidak ada musik")
            } else {
                &track.title
            };
            // Two fixed title rows keep artist/source positions stable for every song.
            c.design_text(
                title,
                (184., 20., (167. + extra).min(panel_width - 246.), 51.),
                (17., 700, 3),
                0xffffff,
            );
            let artist_y = 75.;
            label(
                c,
                &track.artist,
                (184., artist_y, 167. + extra),
                (12., 400, 0xb7bec8, 0),
            );
            let source_y = 99.;
            let spotify = track.source_app.to_lowercase().contains("spotify");
            if track.cover_source_url.is_some() {
                c.icon("external-link", 184., source_y, 18., 0xffffff);
            } else if spotify {
                asset(c, "spotify", (184., source_y, 18., 18.));
            } else {
                c.icon("headphones", 184., source_y, 18., 0xffffff);
            }
            label(
                c,
                if track.cover_source_url.is_some() {
                    i18n::tr("Cover Apple Music ↗")
                } else if spotify {
                    "Spotify"
                } else {
                    i18n::tr("Media Windows")
                },
                (208., source_y + 1., 143. + extra),
                (10., 600, 0xffffff, 0),
            );
            if track.cover_source_url.is_some() {
                self.figma_hit((184., source_y, 167. + extra, 20.), Action::CoverSource);
            }
            self.figma_idle_wave(c, state, track, (73., 128., 278. + extra, 25.));
            label(
                c,
                &crate::ui::clock(track.position_now()),
                (73., 160., 80.),
                (11., 600, 0xffffff, 0),
            );
            label(
                c,
                &crate::ui::clock(track.duration),
                (308. + extra, 160., 43.),
                (11., 600, 0xffffff, 1),
            );
            if track
                .seek_feedback
                .is_some_and(|at| at.elapsed().as_secs_f32() < 2.5)
            {
                label(
                    c,
                    i18n::tr("Posisi tidak bisa diubah"),
                    (151., 160., 153. + extra),
                    (10., 500, 0xd3af99, 1),
                );
            }
            let panel_icon_scale = c.set_icon_scale(0.70);
            let (x, y, w, h) = button(0.);
            let dy = self.figma_toggle_plate(
                c,
                (x, y, w, h),
                17.,
                Action::Setting(16, 1),
                state.data.settings.show_lyrics,
            );
            asset(c, "media-lyrics", (x, y + dy, w, h));
            self.figma_asset_button(c, "media-previous", button(1.), Action::Media(1));
            if track.playing {
                self.figma_asset_button(c, "media-pause", button(2.), Action::Media(0));
            } else {
                let (x, y, w, h) = button(2.);
                let dy = self.figma_plate(c, (x, y, w, h), 17., Action::Media(0));
                c.icon_centered("play", (x, y + dy, w, h), 24.);
            }
            self.figma_asset_button(c, "media-next", button(3.), Action::Media(2));
            let favorite = state
                .data
                .favorites
                .contains(&format!("{}|{}", track.title, track.artist));
            let (x, y, w, h) = button(4.);
            let dy = self.figma_toggle_plate(c, (x, y, w, h), 17., Action::Favorite, favorite);
            if favorite {
                c.icon_filled("heart", x + 12., y + 12. + dy, 26., 0xffffff);
            } else {
                c.icon_centered("heart", (x, y + dy, w, h), 26.);
            }
            c.set_icon_scale(panel_icon_scale);
            let volume = state
                .spotify_volume
                .as_ref()
                .and_then(|v| v.snapshot.lock().ok().map(|s| s.clone()))
                .unwrap_or_default();
            let enabled = spotify && volume.level.is_some();
            let ink = if enabled { 0xffffff } else { 0x858991 };
            c.icon(
                if volume.muted || volume.level == Some(0.) {
                    "speaker-muted"
                } else {
                    "speaker"
                },
                76.,
                249.,
                18.,
                ink,
            );
            let level = if volume.muted {
                0.
            } else {
                volume.level.unwrap_or(0.)
            };
            c.rect(101., 257., rail_width, 3., 1.5, 0x565960);
            if enabled {
                c.rect(101., 257., rail_width * level, 3., 1.5, 0xd7dce4);
                c.ellipse(101. + rail_width * level - 5., 253.5, 10., 10., 0xffffff);
                self.figma_hit((73., 246., 24., 25.), Action::SpotifyMute);
                self.figma_hit((96., 246., rail_width + 10., 25.), Action::SpotifyVolume);
            }
            label(
                c,
                &volume
                    .level
                    .map_or_else(|| "—".to_string(), |_| format!("{:.0}%", level * 100.)),
                (318. + extra, 249., 36.),
                (10., 500, ink, 4),
            );
            let search_button = (panel_width - 52., 25., 32., 28.);
            label(
                c,
                &Local::now().format("%H:%M").to_string(),
                (panel_width - 64., 7., 44.),
                (10., 600, 0xa8b0bc, 4),
            );
            let animated = state.data.settings.motion;
            let search = self.spotify_search_progress(animated);
            let dy = self.figma_plate(c, search_button, 8., Action::SpotifySearchPanel);
            for (icon, opacity, size) in [("search", 1. - search, 18.), ("x", search, 15.)] {
                if opacity > 0. {
                    if opacity < 1. {
                        c.push_design_opacity((search_button.0, 22., 32., 35.), opacity);
                    }
                    c.icon_centered(icon, (search_button.0, 25. + dy, 32., 28.), size);
                    if opacity < 1. {
                        c.pop_design_opacity();
                    }
                }
            }
            let opacity = ((lyrics_reveal - 0.35) / 0.65).clamp(0., 1.);
            let divider = 365. + extra;
            if opacity > 0. {
                if opacity < 1. {
                    c.push_design_opacity((divider, 25., 2., 230.), opacity);
                }
                c.rect(divider, 25., 1., 230., 0.5, 0x343a43);
                if opacity < 1. {
                    c.pop_design_opacity();
                }
            }
            let left = divider + 5.;
            let clip = (left, 23., panel_width - left, 249.);
            c.push_design_clip(clip);
            let lyric_opacity = opacity * (1. - search);
            if lyric_opacity > 0. {
                let bounds = (382., 55. - 8. * search, panel_width - 402., 200.);
                if lyric_opacity < 1. {
                    c.push_design_opacity(clip, lyric_opacity);
                }
                self.figma_music_lyrics(c, state, track, bounds);
                if lyric_opacity < 1. {
                    c.pop_design_opacity();
                }
            }
            if search > 0. {
                let (scale, offset) = self.figma_transform();
                if search < 1. {
                    c.push_design_opacity(clip, search);
                }
                c.design_transform_y(scale, offset, 10. * (1. - search));
                let first_hit = self.hits.len();
                self.figma_spotify_search(c, panel_width);
                if !self.spotify_search_input_ready(animated) {
                    self.hits.truncate(first_hit);
                }
                c.design_transform(scale, offset);
                if search < 1. {
                    c.pop_design_opacity();
                }
            }
            c.pop_design_clip();
        }
    }
    unsafe fn figma_music_lyrics(
        &self,
        c: &Canvas,
        state: &Shared,
        track: &media::Track,
        bounds: (f32, f32, f32, f32),
    ) {
        if !track.title.is_empty() && !track.lyrics.is_empty() {
            let position = track.position_now();
            let frame = track.lyric_frame(position, state.data.settings.motion);
            let current = frame.latest.unwrap_or(0);
            let start = current.saturating_sub(14);
            let end = (current + 15).min(track.lyrics.len());
            let mut active_size = 15.;
            if c.design_measure(&track.lyrics[current].text, bounds.2, (active_size, 700, 2))
                .1
                > 140.
            {
                active_size = 13.5;
            }
            let heights: Vec<f32> = (start..end)
                .map(|index| {
                    let featured = frame.latest == Some(index);
                    let size = if featured { active_size } else { 11.5 };
                    c.design_measure(
                        &track.lyrics[index].text,
                        bounds.2,
                        (size, if featured { 700 } else { 400 }, 2),
                    )
                    .1
                    .ceil()
                    .min(if featured { bounds.3 } else { size * 4.5 })
                })
                .collect();
            let rows = layout::lyric_rows(&heights, current - start, bounds.1, bounds.3, 10.);
            let mut offset = 0.;
            if frame.entry < 1.
                && let Some(previous) = rows.iter().rev().find(|row| {
                    start + row.index < current && !track.lyrics[start + row.index].text.is_empty()
                })
            {
                let previous_rows =
                    layout::lyric_rows(&heights, previous.index, bounds.1, bounds.3, 10.);
                if let Some(old) = previous_rows.iter().find(|row| row.index == previous.index) {
                    offset = (old.y - previous.y).clamp(0., 26.) * (1. - frame.entry);
                }
            }
            c.push_design_clip(bounds);
            for row in rows {
                let index = start + row.index;
                let distance = index.abs_diff(current).saturating_sub(1) as f32;
                let featured = frame.latest == Some(index);
                let style = if featured {
                    (active_size, 700, 2)
                } else {
                    (11.5, 400, 2)
                };
                let row_bounds = (bounds.0, row.y + offset, bounds.2, row.height);
                let line = &track.lyrics[index];
                let next = track.next_lyric_time(index);
                if frame.active == Some(index) {
                    c.design_karaoke(line, (position, next), row_bounds, style, false, 1.);
                } else {
                    let muted = motion::mix(0xa8b0bc, 0x68717e, distance / 5.);
                    if let Some((_, fade)) = frame.outgoing.filter(|(old, _)| *old == index) {
                        c.design_text(
                            &line.text,
                            row_bounds,
                            style,
                            motion::mix(0xffffff, muted, fade),
                        );
                    } else {
                        c.design_text(&line.text, row_bounds, style, muted);
                    }
                }
            }
            c.pop_design_clip();
        } else if !track.title.is_empty() {
            label(
                c,
                track.lyrics_message(),
                (bounds.0, bounds.1 + 73., bounds.2),
                (12., 600, 0x777777, 1),
            );
        }
    }
    unsafe fn figma_spotify_search(&mut self, c: &Canvas, panel_width: f32) {
        let width = panel_width - 402.;
        let free = self.spotify_search.mode == spotify::SearchMode::Free;
        asset(c, "spotify", (383., 32., 17., 17.));
        let setup = self.spotify_search.mode == spotify::SearchMode::Setup;
        label(
            c,
            i18n::tr(if setup {
                "Sambungkan Spotify"
            } else {
                "Cari lagu"
            }),
            (406., 33., width - 64.),
            (13., 700, 0xffffff, 0),
        );
        let field_width = width - if free { 0. } else { 40. };
        let focused =
            !self.spotify_search.edit.is_invalid() && GetFocus() == self.spotify_search.edit;
        c.rect(382., 63., field_width, 36., 9., input::FIELD);
        c.outline(
            382.,
            63.,
            field_width,
            36.,
            9.,
            if focused { 0x6e7b8b } else { 0x343a43 },
        );
        if self.spotify_search.edit.is_invalid()
            || !IsWindowVisible(self.spotify_search.edit).as_bool()
        {
            let text = if setup {
                i18n::tr("Client ID Spotify")
            } else if self.spotify_search.query.is_empty() {
                i18n::tr("Judul atau artis")
            } else {
                &self.spotify_search.query
            };
            label(
                c,
                text,
                (394., 71., field_width - 24.),
                (12., 500, 0xa8b0bc, 0),
            );
        }
        if free {
            let submit = (382., 112., width, 38.);
            let dy = self.figma_plate(c, submit, 9., Action::SpotifySearchSubmit);
            c.design_text(
                i18n::tr("Cari di Spotify desktop"),
                (submit.0, submit.1 + dy, submit.2, submit.3),
                (12., 650, render::DESIGN_CENTERED),
                0xffffff,
            );
            if !self.spotify_search.notice.is_empty() {
                c.design_text(
                    i18n::tr(self.spotify_search.notice),
                    (386., 160., width - 8., 40.),
                    (10.5, 500, 3),
                    0xa8b0bc,
                );
            }
            c.rect(382., 198., width, 1., 0.5, 0x303035);
            let half = (width - 10.) / 2.;
            for (x, text, action) in [
                (382., "Buka di browser", Action::SpotifySearchWeb),
                (392. + half, "Atur Premium", Action::SpotifySearchSetup),
            ] {
                let button = (x, 207., half, 28.);
                let dy = self.figma_plate(c, button, 8., action);
                c.design_text(
                    i18n::tr(text),
                    (x + 4., button.1 + dy, half - 8., button.3),
                    (10., 600, render::DESIGN_CENTERED),
                    0xc9cbd1,
                );
            }
            return;
        }
        let busy = self.spotify_search.busy();
        if !busy {
            let button = (panel_width - 54., 63., 34., 36.);
            let dy = self.figma_plate(c, button, 9., Action::SpotifySearchSubmit);
            c.icon_centered(
                if setup { "external-link" } else { "search" },
                (button.0, button.1 + dy, button.2, button.3),
                18.,
            );
        }
        let notice = i18n::tr(self.spotify_search.notice);
        if setup || self.spotify_search.songs.is_empty() {
            let description = if !notice.is_empty() {
                notice
            } else if setup {
                i18n::tr(
                    "Tempel Client ID dari Spotify Developer Dashboard. Gunakan redirect URI ini.",
                )
            } else {
                i18n::tr("Cari judul atau artis, lalu pilih lagu untuk diputar.")
            };
            c.design_text(
                description,
                (382., 111., width, 52.),
                (11., 500, 2),
                0xa8b0bc,
            );
            if setup {
                c.design_text(
                    spotify::REDIRECT,
                    (382., 160., width, 38.),
                    (10., 500, 2),
                    0xffffff,
                );
                let copy = (382., 200., width, 25.);
                let dy = self.figma_plate(c, copy, 7., Action::SpotifySearchCopyRedirect);
                c.design_text(
                    i18n::tr("Salin redirect URI"),
                    (382., 200. + dy, width, 25.),
                    (10., 600, render::DESIGN_CENTERED),
                    0xffffff,
                );
            }
        } else {
            let offset = self.spotify_search.offset;
            for slot in 0..spotify_ui::ROWS {
                let index = offset + slot;
                let Some(song) = self.spotify_search.songs.get(index) else {
                    break;
                };
                let y = 103. + slot as f32 * 29.;
                let play = (panel_width - 51., y, 31., 27.);
                let link = (382., y, width - 37., 27.);
                let hovered = self.figma_hover(link);
                c.rect(
                    link.0,
                    y,
                    link.2,
                    link.3,
                    7.,
                    if hovered { 0x2a2a2f } else { 0x1a1a1e },
                );
                label(
                    c,
                    &song.title,
                    (389., y + 1., width - 52.),
                    (10.5, 650, 0xffffff, 0),
                );
                label(
                    c,
                    &song.artist,
                    (389., y + 15., width - 52.),
                    (9., 400, 0xa8b0bc, 0),
                );
                self.figma_hit(link, Action::SpotifySearchLink(index));
                if !busy {
                    let dy = self.figma_plate(c, play, 8., Action::SpotifySearchPlay(index));
                    c.icon_centered("play", (play.0, play.1 + dy, play.2, play.3), 16.);
                }
            }
        }
        if setup {
            if !busy {
                let half = (width - 8.) / 2.;
                for (x, label, action) in [
                    (382., "Kembali", Action::SpotifySearchSetup),
                    (390. + half, "Dashboard", Action::SpotifySearchHelp),
                ] {
                    let b = (x, 229., half, 28.);
                    let dy = self.figma_plate(c, b, 8., action);
                    c.design_text(
                        i18n::tr(label),
                        (x, b.1 + dy, half, b.3),
                        (10., 600, render::DESIGN_CENTERED),
                        0xffffff,
                    );
                }
            }
        } else if !notice.is_empty() && !self.spotify_search.songs.is_empty() {
            // Keep playback errors visible while the result list remains intact.
            c.rect(382., 222., width, 38., 8., 0x25252a);
            c.design_text(
                notice,
                (388., 223., width - 12., 36.),
                (10., 600, 2),
                0xffffff,
            );
        } else if !busy {
            let offset = self.spotify_search.offset;
            let total = self.spotify_search.songs.len();
            for (delta, x, icon, enabled) in [
                (-1, 382., "chevron-up", offset > 0),
                (
                    1,
                    panel_width - 44.,
                    "chevron-down",
                    offset + spotify_ui::ROWS < total,
                ),
            ] {
                if enabled {
                    let b = (x, 239., 24., 20.);
                    let dy = self.figma_plate(c, b, 6., Action::SpotifySearchScroll(delta));
                    c.icon_centered(icon, (x, b.1 + dy, b.2, b.3), 13.);
                }
            }
            let b = (412., 231., width - 60., 28.);
            let dy = self.figma_plate(c, b, 7., Action::SpotifySearchDisconnect);
            c.design_text(
                i18n::tr("Putuskan Spotify"),
                (b.0, b.1 + dy, b.2, b.3),
                (10., 600, render::DESIGN_CENTERED),
                0xffffff,
            );
        }
    }
    unsafe fn figma_focus(&mut self, c: &Canvas, state: &Shared) {
        let width = (state.data.settings.width as f32).max(591.);
        let timer = (73., 20., 220., 197.);
        let right = (305., 20., width - 324., 197.);
        let left = remaining(state);
        let phase = state.data.focus.phase;
        let done = focus::finished(phase);
        let is_break = matches!(phase, focus::Phase::Break | focus::Phase::BreakFinished);
        let active_task = state.data.focus.task.and_then(|i| state.data.tasks.get(i));
        let editable = focus::can_configure(state);
        let status = match phase {
            focus::Phase::Finished => "Sesi selesai",
            focus::Phase::Break => "Jeda",
            focus::Phase::BreakFinished => "Jeda selesai",
            focus::Phase::Extension => "Fokus tambahan",
            focus::Phase::Work if state.running.is_some() => "Sedang fokus",
            focus::Phase::Work if editable => "Siap mulai",
            focus::Phase::Work => "Dijeda",
        };
        unsafe {
            let fraction = c.animate_value(
                timer,
                4,
                left as f32 / focus::duration(state).max(1) as f32,
                motion::STATE,
            );
            let time = state
                .running
                .filter(|_| state.data.settings.motion)
                .map_or(0., |start| start.elapsed().as_secs_f32());
            c.rect(timer.0, timer.1, timer.2, timer.3, 30., 0x191919);
            c.liquid_level(
                timer,
                fraction,
                time,
                if is_break { 0x474749 } else { FOCUS_ACCENT },
            );
            c.glass_edge(timer.0, timer.1, timer.2, timer.3, 30., 0.);
            let digits = format!("{:02}:{:02}", left / 60, left % 60);
            let draw_timer_copy = |status_ink: u32, digits_ink: u32| {
                label(
                    c,
                    i18n::tr(status),
                    (timer.0 + 24., 38., timer.2 - 48.),
                    (11.5, 700, status_ink, 1),
                );
                c.design_text(
                    &digits,
                    (timer.0 + 16., 70., timer.2 - 32., 76.),
                    (48., 700, 1),
                    digits_ink,
                );
            };
            if is_break {
                draw_timer_copy(0xd6dce6, 0xffffff);
            } else {
                // Split ink at the liquid waterline so text keeps high contrast over both orange and dark.
                let level = timer.1 + timer.3 * (1. - fraction.clamp(0., 1.));
                if level > timer.1 + 0.5 {
                    c.push_design_clip((timer.0, timer.1, timer.2, level - timer.1));
                    draw_timer_copy(0xd6dce6, 0xffffff);
                    c.pop_design_clip();
                }
                if level < timer.1 + timer.3 - 0.5 {
                    c.push_design_clip((timer.0, level, timer.2, timer.1 + timer.3 - level));
                    draw_timer_copy(surface::FOCUS_SUB_INK, surface::FOCUS_INK);
                    c.pop_design_clip();
                }
            }
            let primary = (timer.0 + 20., 166., 128., 33.);
            let primary_label = i18n::tr(if state.running.is_some() {
                "Jeda"
            } else if phase == focus::Phase::BreakFinished || phase == focus::Phase::Finished {
                "Mulai lagi"
            } else if editable {
                "Mulai"
            } else {
                "Lanjut"
            });
            surface::solid_button(
                self,
                c,
                primary,
                10.,
                primary_label,
                12.,
                surface::FOCUS_INK,
                0x2a1809,
                0xffffff,
                Action::Focus,
            );
            let reset = (timer.0 + 156., 166., 44., 33.);
            let reset_hover = c.hover_amount(reset, self.figma_hover(reset));
            let over_orange = !is_break && fraction > 0.16;
            let (reset_fill, reset_hover_fill) = if over_orange {
                (0x361e09, 0x4a290c)
            } else {
                (surface::TONAL_ACTIVE, 0x353f54)
            };
            c.rect(
                reset.0,
                reset.1,
                reset.2,
                reset.3,
                10.,
                motion::mix(reset_fill, reset_hover_fill, reset_hover),
            );
            c.icon(
                "rotate-ccw",
                reset.0 + (reset.2 - 16.) / 2.,
                reset.1 + (reset.3 - 16.) / 2.,
                16.,
                0xffffff,
            );
            self.figma_hit(reset, Action::Reset);

            let x = right.0 + 6.;
            let w = right.2 - 8.;
            if self.focus_task_menu && editable {
                self.figma_focus_tasks(c, state, x, w);
            } else {
                label(
                    c,
                    i18n::tr("Sesi ini"),
                    (x, 24., w),
                    (14., 700, 0xffffff, 0),
                );
                let task = (x, 50., w, 30.);
                let task_name =
                    active_task.map_or(i18n::tr("Sesi bebas"), |task| task.text.as_str());
                if editable {
                    let task_hover = c.hover_amount(task, self.figma_hover(task));
                    c.rect(
                        task.0,
                        task.1,
                        task.2,
                        task.3,
                        9.,
                        motion::mix(surface::TONAL, surface::TONAL_HOVER, task_hover),
                    );
                    c.design_text(
                        task_name,
                        (x + 11., 56., w - 36., 20.),
                        (11.5, 600, 0),
                        0xffffff,
                    );
                    c.icon(
                        "chevron-down",
                        x + w - 23.,
                        59.,
                        12.,
                        motion::mix(surface::GHOST_INK, INK, task_hover),
                    );
                    self.figma_hit(task, Action::FocusTaskMenu);
                } else {
                    c.rect(x, 50., w, 30., 9., surface::TONAL);
                    c.design_text(
                        task_name,
                        (x + 11., 56., w - 22., 20.),
                        (11.5, 600, 0),
                        0xffffff,
                    );
                }
                if phase == focus::Phase::Finished {
                    let half = (w - 8.) / 2.;
                    surface::solid_button(
                        self,
                        c,
                        (x, 96., half, 34.),
                        9.,
                        i18n::tr("Mulai jeda"),
                        11.,
                        FOCUS_ACCENT,
                        0xffa63d,
                        surface::FOCUS_INK,
                        Action::StartFocusBreak,
                    );
                    surface::tonal_button(
                        self,
                        c,
                        (x + half + 8., 96., half, 34.),
                        9.,
                        i18n::tr("Lanjut 5 menit"),
                        11.,
                        INK,
                        false,
                        Action::ExtendFocus,
                    );
                    if active_task.is_some_and(|task| !task.done) {
                        surface::solid_button(
                            self,
                            c,
                            (x, 142., w, 34.),
                            9.,
                            i18n::tr("Tandai tugas selesai"),
                            11.,
                            surface::TASK_PRIMARY,
                            surface::TASK_PRIMARY_HOVER,
                            0xffffff,
                            Action::FinishFocusTask,
                        );
                    } else if active_task.is_some() {
                        label(
                            c,
                            i18n::tr("Tugas selesai"),
                            (x, 146., w),
                            (11., 600, 0x97cda7, 0),
                        );
                    }
                } else if editable {
                    for (title, y, selected, options, make_action) in [
                        (
                            "Durasi fokus",
                            94.,
                            state.data.settings.focus_minutes,
                            [15, 25, 45],
                            Action::SetFocusMinutes as fn(u32) -> Action,
                        ),
                        (
                            "Jeda setelah sesi",
                            152.,
                            state.data.settings.focus_break_minutes,
                            [3, 5, 10],
                            Action::SetBreakMinutes as fn(u32) -> Action,
                        ),
                    ] {
                        label(
                            c,
                            i18n::tr(title),
                            (x, y, w),
                            (10.5, 600, surface::GHOST_INK, 0),
                        );
                        let items = options.map(|minutes| {
                            (
                                i18n::format!("{} mnt", "{} min", minutes),
                                selected == minutes,
                                make_action(minutes),
                            )
                        });
                        surface::segmented_bar(self, c, (x, y + 18., w, 32.), items);
                    }
                } else if !done {
                    let subtitle = if is_break {
                        i18n::format!(
                            "Jeda {} menit",
                            "{} min break",
                            state.data.settings.focus_break_minutes
                        )
                    } else {
                        i18n::format!(
                            "Fokus {} menit",
                            "{} min focus",
                            focus::duration(state) / 60
                        )
                    };
                    label(
                        c,
                        &subtitle,
                        (x, 102., w),
                        (11., 600, surface::GHOST_INK, 0),
                    );
                }
            }
            let today = Local::now().format("%Y-%m-%d").to_string();
            let seconds = state.data.focus_history.get(&today).copied().unwrap_or(0);
            let count = state.data.focus.completed.get(&today).copied().unwrap_or(0);
            surface::hairline_h(c, 73., 230., width - 92.);
            label(
                c,
                i18n::tr("Hari ini"),
                (73., 240., 68.),
                (11.5, 700, 0xffffff, 0),
            );
            let summary = if seconds >= 3600 {
                i18n::format!(
                    "{} sesi · {} j {} mnt fokus",
                    "{} sessions · {} h {} min focused",
                    count,
                    seconds / 3600,
                    (seconds / 60) % 60
                )
            } else {
                i18n::format!(
                    "{} sesi · {} mnt fokus",
                    "{} sessions · {} min focused",
                    count,
                    seconds / 60
                )
            };
            label(
                c,
                &summary,
                (152., 240., width - 171.),
                (11., 600, surface::GHOST_INK, 4),
            );
        }
    }

    unsafe fn figma_focus_tasks(&mut self, c: &Canvas, state: &Shared, x: f32, w: f32) {
        unsafe {
            label(
                c,
                i18n::tr("Pilih tugas"),
                (x, 24., w - 85.),
                (14., 700, 0xffffff, 0),
            );
            for (icon, dx, action) in [
                ("chevron-up", 84., Action::FocusTaskScroll(-1)),
                ("chevron-down", 56., Action::FocusTaskScroll(1)),
                ("x", 28., Action::FocusTaskMenu),
            ] {
                let b = (x + w - dx, 22., 25., 24.);
                surface::icon_ghost(
                    self,
                    c,
                    b,
                    7.,
                    icon,
                    13.,
                    surface::GHOST_INK,
                    INK,
                    surface::GHOST_HOVER_FILL,
                    action,
                );
            }
            let free_b = (x, 52., w, 30.);
            let free_sel = state.data.focus.task.is_none();
            let free_hover = c.hover_amount(free_b, self.figma_hover(free_b));
            c.rect(
                free_b.0,
                free_b.1,
                free_b.2,
                free_b.3,
                8.,
                motion::mix(
                    if free_sel {
                        surface::TONAL_ACTIVE
                    } else {
                        surface::TONAL
                    },
                    0x313a4d,
                    free_hover,
                ),
            );
            label(
                c,
                i18n::tr("Sesi bebas"),
                (x + 10., 58., w - 20.),
                (11., 600, 0xffffff, 0),
            );
            self.figma_hit(free_b, Action::FocusTask(None));
            let mut displayed = false;
            for (row, (index, task)) in state
                .data
                .tasks
                .iter()
                .enumerate()
                .filter(|(_, task)| !task.done)
                .skip(self.focus_task_offset)
                .take(3)
                .enumerate()
            {
                displayed = true;
                let b = (x, 88. + row as f32 * 36., w, 30.);
                let sel = state.data.focus.task == Some(index);
                let hover = c.hover_amount(b, self.figma_hover(b));
                if sel || hover > 0.01 {
                    let a = (if sel { 1. } else { hover } * 255.)
                        .round()
                        .clamp(1., 255.) as u32;
                    let rgb = if sel {
                        motion::mix(surface::TONAL_ACTIVE, 0x313a4d, hover)
                    } else {
                        surface::TONAL
                    };
                    c.rect(b.0, b.1, b.2, b.3, 8., (a << 24) | rgb);
                }
                let label_text = if task.workspace.is_empty() {
                    task.text.clone()
                } else {
                    format!("{} · {}", task.text, task.workspace)
                };
                c.design_text(
                    &label_text,
                    (x + 10., b.1 + 5., w - 20., 21.),
                    (11., 600, 0),
                    0xffffff,
                );
                self.figma_hit(b, Action::FocusTask(Some(index)));
            }
            if !displayed {
                label(
                    c,
                    i18n::tr("Belum ada tugas aktif"),
                    (x + 10., 96., w - 20.),
                    (11., 500, surface::GHOST_INK, 0),
                );
            }
        }
    }
    unsafe fn figma_calendar(&mut self, c: &Canvas, state: &Shared) {
        unsafe {
            let extra = (state.data.settings.width as f32 - 591.).max(0.);
            let agenda_w = 171. + extra;
            c.rect(72., 20., 293., 244., 21., 0x191919);
            c.glass_edge(72., 20., 293., 244., 21., 0.);
            c.rect(375., 20., 197. + extra, 244., 21., 0xffc2a6f3);
            c.glass_edge(375., 20., 197. + extra, 244., 21., 0.);
            label(
                c,
                i18n::tr(calendar::MONTHS[self.calendar.month.month0() as usize]),
                (96., 29., 112.),
                (14.5, 600, 0xffffff, 0),
            );
            label(
                c,
                &self.calendar.month.year().to_string(),
                (96., 49., 112.),
                (10.5, 400, 0xa8a8ae, 0),
            );
            c.rect(96., 69., 251., 0.8, 0., 0xaaaaaa);
            self.figma_asset_button(c, "calendar-back", (294., 39., 16., 16.), Action::Month(-1));
            self.figma_asset_button(c, "calendar-next", (326., 39., 16., 16.), Action::Month(1));
            for (i, day) in calendar::DAYS_SHORT.into_iter().enumerate() {
                label(
                    c,
                    &i18n::tr(day).to_uppercase(),
                    (96. + i as f32 * 35., 81., 32.),
                    (10., 400, 0x7e818c, 1),
                );
            }
            for (i, date) in self.calendar.days().into_iter().enumerate() {
                let x = 101. + (i % 7) as f32 * 35.;
                let y = 102. + (i / 7) as f32 * 23.;
                let selected = date == self.calendar.selected;
                let today = date == Local::now().date_naive();
                let light = c.hover_amount((x, y, 22., 22.), self.figma_hover((x, y, 22., 22.)));
                c.calendar_marker(x, y, selected, today, light);
                label(
                    c,
                    &date.day().to_string(),
                    (x, y + 0.5, 22.),
                    (
                        14.,
                        if selected || today { 600 } else { 400 },
                        if date.month() == self.calendar.month.month() {
                            0xffffff
                        } else {
                            0x555555
                        },
                        1,
                    ),
                );
                if state.data.events.iter().any(|event| {
                    Local
                        .timestamp_opt(event.at, 0)
                        .single()
                        .is_some_and(|d| d.date_naive() == date)
                }) {
                    c.ellipse(
                        x + 10.,
                        y + 19.,
                        2.,
                        2.,
                        if selected { 0xffffff } else { 0xc878fe },
                    );
                }
                self.figma_hit((x - 4., y, 32., 22.), Action::Date(date.num_days_from_ce()));
            }
            let dy = self.figma_plate(c, (218., 35., 64., 24.), 8., Action::Today);
            label(
                c,
                i18n::tr("Hari ini"),
                (218., 39. + dy, 64.),
                (10., 600, 0xffffff, 1),
            );
            if self.calendar.form {
                self.figma_event_editor(c);
                return;
            }
            label(
                c,
                &format!(
                    "{}, {}",
                    i18n::tr(
                        calendar::DAYS_SHORT
                            [self.calendar.selected.weekday().num_days_from_monday() as usize]
                    ),
                    self.calendar.selected.day()
                ),
                (388., 37., 94. + extra),
                (15., 600, AGENDA_INK, 0),
            );
            let mut events: Vec<_> = state
                .data
                .events
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    Local
                        .timestamp_opt(e.at, 0)
                        .single()
                        .is_some_and(|d| d.date_naive() == self.calendar.selected)
                })
                .collect();
            events.sort_by_key(|(_, e)| e.at);
            self.calendar.agenda_offset = self
                .calendar
                .agenda_offset
                .min(events.len().saturating_sub(1) / AGENDA_PAGE_SIZE * AGENDA_PAGE_SIZE);
            for (row, (index, event)) in events
                .iter()
                .skip(self.calendar.agenda_offset)
                .take(AGENDA_PAGE_SIZE)
                .enumerate()
            {
                let y = 82. + row as f32 * 68.;
                let time = Local
                    .timestamp_opt(event.at, 0)
                    .single()
                    .map(|d| d.format("%H.%M").to_string())
                    .unwrap_or_default();
                label(c, &time, (388., y + 3., 36.), (10., 600, 0x44216e, 0));
                let title_y = y + 20.;
                let title_h = c
                    .design_measure(&event.title, agenda_w, (10.5, 400, 3))
                    .1
                    .ceil()
                    .clamp(16., 32.);
                c.design_text(
                    &event.title,
                    (388., title_y, agenda_w, title_h),
                    (10.5, 400, 3),
                    AGENDA_INK,
                );
                label(
                    c,
                    &format!(
                        "{}m before",
                        event
                            .lead_minutes
                            .unwrap_or(state.data.settings.event_lead_minutes)
                    ),
                    (388., title_y + title_h + 5., agenda_w),
                    (8.5, 400, AGENDA_MUTED, 0),
                );
                self.figma_asset_button(
                    c,
                    "edit-event",
                    (517. + extra, y + 1., 13., 12.),
                    Action::EditEvent(*index),
                );
                self.figma_asset_button(
                    c,
                    "delete-event",
                    (541. + extra, y + 1., 13., 13.),
                    Action::DeleteEvent(*index),
                );
                if !event.url.is_empty() {
                    self.figma_hit(
                        (388., title_y, agenda_w, title_h),
                        Action::EventLink(*index),
                    );
                }
            }
            if events.is_empty() {
                label(
                    c,
                    i18n::tr("Belum ada acara"),
                    (388., 87., agenda_w),
                    (10., 400, AGENDA_MUTED, 0),
                );
            }
            if events.len() > AGENDA_PAGE_SIZE {
                let pager_x = 415.5 + extra / 2.;
                c.rect(pager_x, 228., 116., 24., 8., 0x281e30);
                c.glass_edge(pager_x, 228., 116., 24., 8., 0.);
                self.figma_asset_button(
                    c,
                    "calendar-back",
                    (pager_x + 8., 232., 16., 16.),
                    Action::AgendaPage(-1),
                );
                self.figma_asset_button(
                    c,
                    "calendar-next",
                    (pager_x + 92., 232., 16., 16.),
                    Action::AgendaPage(1),
                );
                label(
                    c,
                    &format!(
                        "{}/{}",
                        self.calendar.agenda_offset / AGENDA_PAGE_SIZE + 1,
                        events.len().div_ceil(AGENDA_PAGE_SIZE)
                    ),
                    (pager_x + 32., 232., 52.),
                    (9.5, 600, 0xd8d1de, 1),
                );
            }
            let dy = self.figma_plate(c, (492. + extra, 32., 67., 24.), 8., Action::EventForm);
            label(
                c,
                i18n::tr("+ Acara"),
                (492. + extra, 36. + dy, 67.),
                (10., 600, 0xffffff, 1),
            );
            self.calendar.form_y = 26.;
            self.calendar.content_height = host_height() as f32;
            self.calendar.scroll = 0.;
            self.calendar.target_scroll = 0.;
        }
    }
    unsafe fn figma_event_editor(&mut self, c: &Canvas) {
        unsafe {
            let editing = self.calendar.editing.is_some();
            let extra = (self.shared.borrow().data.settings.width as f32 - 591.).max(0.);
            let editor_w = 171. + extra;
            label(
                c,
                if editing {
                    i18n::tr("Ubah acara")
                } else {
                    i18n::tr("Tambah acara")
                },
                (388., 29., editor_w),
                (14., 600, AGENDA_INK, 0),
            );
            for (text, x, y, w) in [
                (i18n::tr("Nama acara"), 388., 56., editor_w),
                (i18n::tr("Jam"), 388., 108., 81. + extra / 2.),
                (
                    i18n::tr("Pengingat (mnt)"),
                    478. + extra / 2.,
                    108.,
                    81. + extra / 2.,
                ),
                (i18n::tr("Link (opsional)"), 388., 160., editor_w),
            ] {
                label(c, text, (x, y, w), (9.5, 400, AGENDA_MUTED, 0));
            }
            let dy = self.figma_plate(c, (388., 226., 108. + extra, 30.), 9., Action::AddEvent);
            label(
                c,
                if editing {
                    i18n::tr("Perbarui")
                } else {
                    i18n::tr("Simpan")
                },
                (388., 232. + dy, 108. + extra),
                (11., 600, 0xffffff, 1),
            );
            let dy = self.figma_plate(
                c,
                (504. + extra, 226., 55., 30.),
                9.,
                Action::CancelEditEvent,
            );
            label(
                c,
                i18n::tr("Batal"),
                (504. + extra, 233. + dy, 55.),
                (10., 400, 0xffffff, 1),
            );
            if !self.calendar.status.is_empty() {
                c.design_text(
                    &i18n::message(&self.calendar.status),
                    (388., 209., editor_w, 16.),
                    (9.5, 400, 3),
                    AGENDA_MUTED,
                );
            }
            self.calendar.form_y = 26.;
            self.calendar.content_height = host_height() as f32;
            self.calendar.scroll = 0.;
            self.calendar.target_scroll = 0.;
        }
    }
    unsafe fn figma_dashboard(&mut self, c: &Canvas, state: &Shared, track: &media::Track) {
        unsafe {
            mono_badge(c, "clock", (30., 12., 31., 31.));
            mono_badge(c, "calendar-dots", (30., 50., 32., 32.));
            c.design_glass_clock(
                &Local::now().format("%H.%M").to_string(),
                (71., 2., 147., 57.6),
            );
            let date = i18n::date(Local::now().date_naive());
            let date_width = c.design_measure(&date, 2000., (15., 600, 0)).0;
            let date_size = (15. * 184. / date_width.max(1.)).clamp(12., 15.);
            label(c, &date, (71., 54., 184.), (date_size, 600, 0xffffff, 0));
            let glass = self.idle_glass();
            c.rect(
                276.,
                18.,
                1.,
                53.,
                0.,
                if glass > 0.01 { 0x38ffffff } else { 0x434343 },
            );
            let done = state.data.tasks.iter().filter(|t| t.done).count();
            for (name, y, text, ratio, ink) in [
                (
                    "nav-tasks",
                    16.,
                    format!("Task {done}/{}", state.data.tasks.len()),
                    done as f32 / state.data.tasks.len().max(1) as f32,
                    0x58ff5e,
                ),
                (
                    "nav-water",
                    41.,
                    format!(
                        "Water {}/{}",
                        state.data.water, state.data.settings.water_goal
                    ),
                    state.data.water as f32 / state.data.settings.water_goal.max(1) as f32,
                    0x00d9ff,
                ),
            ] {
                mono_badge(
                    c,
                    if name == "nav-tasks" {
                        "list-checks"
                    } else {
                        "drop"
                    },
                    (292., y, 20., 20.),
                );
                label(c, &text, (317., y + 1., 84.), (8., 600, 0xffffff, 0));
                c.rect(
                    317.,
                    y + 14.,
                    65.,
                    3.,
                    1.5,
                    if glass > 0.01 { 0x38ffffff } else { 0xd9d9d9 },
                );
                c.rect(317., y + 14., 65. * ratio.clamp(0., 1.), 3., 1.5, ink);
            }
            mono_badge(c, "music-notes", (292., 66., 20., 20.));
            label(c, &track.title, (317., 65., 78.), (7.5, 600, 0xffffff, 0));
            self.figma_idle_wave(c, state, track, (317., 75., 65., 9.));
            c.rect(400., 16., 98., 68., 11., 0x191919);
            c.liquid_level(
                (401., 17., 96., 66.),
                remaining(state) as f32 / focus::duration(state).max(1) as f32,
                0.,
                if matches!(
                    state.data.focus.phase,
                    focus::Phase::Break | focus::Phase::BreakFinished
                ) {
                    0x474749
                } else {
                    FOCUS_ACCENT
                },
            );
            c.glass_edge(400., 16., 98., 68., 11., 0.);
            label(
                c,
                &format!("{:02}.{:02}", remaining(state) / 60, remaining(state) % 60),
                (410., 23., 78.),
                (24., 600, 0xffffff, 1),
            );
            label(
                c,
                &i18n::format!("{} mnt", "{} min", focus::duration(state) / 60),
                (410., 56., 78.),
                (5., 600, 0xffffff, 1),
            );
            c.rect(426., 66., 46., 13., 6.5, 0x1affffff);
            c.outline(426., 66., 46., 13., 6.5, 0x35ffffff);
            label(
                c,
                if state.running.is_some() {
                    i18n::tr("Jeda")
                } else {
                    i18n::tr("Mulai")
                },
                (426., 66.5, 46.),
                (6.5, 600, 0xffffff, 1),
            );
            self.figma_hit((400., 16., 98., 68.), Action::Focus);
            self.figma_peek_playback(c, track);
            self.figma_hit((20., 8., 260., 80.), Action::OpenAlert);
        }
    }
}
#[cfg(test)]
mod compact_context_tests {
    #[test]
    fn passive_indicator_follows_running_activity_and_never_offers_resume() {
        use super::{CompactActivity, CompactIndicator};
        let mut activity = CompactActivity::default();
        let mut track = crate::media::Track {
            title: "Fixture".into(),
            playing: true,
            ..Default::default()
        };
        activity.observe(true, false);
        assert_eq!(
            activity.indicator(false, &track, None, 2),
            CompactIndicator::Music
        );
        activity.observe(true, true);
        assert_eq!(
            activity.indicator(true, &track, None, 2),
            CompactIndicator::Focus
        );
        activity.observe(false, false);
        track.playing = false;
        assert_eq!(
            activity.indicator(false, &track, None, 2),
            CompactIndicator::None
        );
        activity.reset_focus();
        assert_eq!(
            activity.indicator(false, &track, None, 2),
            CompactIndicator::None
        );
        let alert = crate::Alert {
            text: "Fixture".into(),
            is_water: true,
            page: 3,
            url: String::new(),
            workspace: String::new(),
        };
        activity.observe_alert(Some(&alert));
        assert_eq!(
            activity.indicator(false, &track, Some(3), 2),
            CompactIndicator::Reminder
        );
    }
    #[test]
    fn a_short_metadata_gap_during_focus_is_not_a_music_resume() {
        let mut state = super::CompactActivity::default();
        let mut track = crate::media::Track {
            title: "First track".into(),
            playing: true,
            updated: Some(std::time::Instant::now()),
            ..Default::default()
        };
        state.observe_track(&track, false);
        state.observe_track(&track, true);
        state.observe_track(&crate::media::Track::default(), true);
        track.title = "Automatically queued track".into();
        state.observe_track(&track, true);
        assert_eq!(state.page(None, true, true, 0), 1);
        track.playing = false;
        state.observe_track(&track, true);
        track.playing = true;
        state.observe_track(&track, true);
        assert_eq!(state.page(None, true, true, 0), 0);
    }
    #[test]
    fn last_activated_activity_owns_the_icon_and_pauses_fall_back() {
        let mut state = super::CompactActivity::default();
        state.observe(true, false);
        assert_eq!(state.page(None, false, true, 2), 0);
        state.observe(true, true);
        assert_eq!(state.page(None, true, true, 2), 1);
        state.observe(true, true); // automatic song/metadata changes keep focus
        assert_eq!(state.page(None, true, true, 2), 1);
        state.observe(false, true);
        assert_eq!(state.page(None, true, false, 2), 1);
        state.observe(true, true);
        assert_eq!(state.page(None, true, true, 2), 0);
        state.observe(true, true); // metadata/next-track refresh is not activation
        assert_eq!(state.page(None, true, true, 2), 0);
        state.observe(true, false);
        state.observe(true, true);
        assert_eq!(state.page(None, true, true, 2), 1);
        let alert = crate::Alert {
            text: "Reminder fixture".into(),
            is_water: true,
            page: 3,
            url: String::new(),
            workspace: String::new(),
        };
        state.observe_alert(Some(&alert));
        assert_eq!(state.page(Some(3), true, true, 2), 3);
        state.observe(false, true);
        state.observe(true, true);
        state.observe_alert(Some(&alert)); // pending reminders do not lock ownership
        assert_eq!(state.page(Some(3), true, true, 2), 0);
        state.observe(false, false);
        assert_eq!(state.page(None, false, false, 2), 2);
    }
    #[test]
    fn elastic_sidebar_fits_all_pages_without_scroll_or_overlap() {
        let count = super::SIDEBAR_ICONS.len();
        assert_eq!(crate::sidebar_max_scroll(count), 0.);
        let available = crate::sidebar_bottom() - crate::SIDEBAR_TOP;
        for active in 0..count {
            let mut selections = [0.; 8];
            selections[active] = 1.;
            let slots = super::sidebar_rail_slots(selections, [0.; 8], available);
            assert!((slots[0].0 - crate::SIDEBAR_TOP).abs() < 0.01);
            assert!((slots[active].1 - crate::SIDEBAR_ACTIVE).abs() < 0.01);
            for (i, &(_, h)) in slots.iter().enumerate() {
                let expected = if i == active {
                    crate::SIDEBAR_ACTIVE
                } else {
                    crate::SIDEBAR_INACTIVE
                };
                assert!((h - expected).abs() < 0.01);
            }
            for pair in slots.windows(2) {
                assert!(pair[0].0 + pair[0].1 < pair[1].0);
            }
            let last = slots[count - 1];
            assert!((last.0 + last.1 - crate::sidebar_bottom()).abs() < 0.01);
            assert!(
                last.0 + last.1 + crate::SIDEBAR_SETTINGS_GAP <= crate::sidebar_settings_y() + 0.01
            );

            let hover_idx = (active + 1) % count;
            let mut hovers = [0.; 8];
            hovers[hover_idx] = 1.;
            let hovered_slots = super::sidebar_rail_slots(selections, hovers, available);
            assert!(hovered_slots[hover_idx].1 > crate::SIDEBAR_INACTIVE);
            let last_hovered = hovered_slots[count - 1];
            assert!(last_hovered.0 + last_hovered.1 <= crate::sidebar_bottom() + 0.01);
        }
        assert_eq!(super::with_alpha(0x7ba4f2, 0.), None);
        assert_eq!(super::with_alpha(0x7ba4f2, 1.), Some(0xff7ba4f2));
    }

    #[test]
    fn sidebar_solid_fills_meet_white_icon_contrast() {
        let contrast_with_white = |rgb: u32| (1.0 + 0.05) / (super::relative_luminance(rgb) + 0.05);
        let idle = crate::media::Track::default();
        for &(page, _) in &super::SIDEBAR_ICONS {
            let fill = super::sidebar_page_fill(page, &idle);
            let ratio = contrast_with_white(fill);
            assert!(
                ratio >= 3.4,
                "page {page} solid fill #{fill:06x} contrast {ratio:.2}:1 < 3.4:1"
            );
        }
        for raw in [0xffffff, 0xf5f5dc, 0x75e6ba, 0x000000, 0x090a0c] {
            let clamped = super::clamp_solid_badge_fill(raw);
            let ratio = contrast_with_white(clamped);
            assert!(
                ratio >= 3.8,
                "dynamic cover #{raw:06x} -> #{clamped:06x} contrast {ratio:.2}:1"
            );
            assert!(super::relative_luminance(clamped) >= 0.03);
        }
    }
}
