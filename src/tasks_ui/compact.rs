//! Compact task progress strip and compact media player.

use super::*;

impl Window {
    pub(super) unsafe fn draw_task_progress(
        &self,
        c: &Canvas,
        bounds: input::Bounds,
        workspace_label: &str,
        done: usize,
        total: usize,
    ) {
        let x = bounds.x as f32;
        let w = bounds.width as f32;
        surface::hairline_v(c, x - 6., 66., bounds.height as f32 - 6.);
        c.text(i18n::tr("Progres"), x + 8., 70., w - 12., 10., true, MUTED);
        c.text(
            workspace_label,
            x + 8.,
            85.,
            w - 12.,
            9.5,
            true,
            render::TASK_ACCENT,
        );
        let numerator = done.to_string();
        let denominator = format!("/{}", total);
        let measured =
            c.measure_text(&numerator, 38., true) + c.measure_text(&denominator, 24., false) + 2.;
        let scale = ((w - 14.) / measured).min(1.);
        let size = 38. * scale;
        c.text(
            &numerator,
            x + 8.,
            113. + (38. - size),
            w - 14.,
            size,
            true,
            INK,
        );
        let num_w = c.measure_text(&numerator, size, true);
        c.text(
            &denominator,
            x + 10. + num_w,
            130. + (24. - 24. * scale),
            w - 16. - num_w,
            24. * scale,
            false,
            MUTED,
        );
        let segments = total.clamp(1, 6);
        let segment_w = (w - 14. - (segments - 1) as f32 * 4.) / segments as f32;
        let portion = if total == 0 {
            0.
        } else {
            done as f32 / total as f32
        };
        let portion = c.animate_value((x, 186., w, 4.), 4, portion, 0.3);
        for i in 0..segments {
            let xx = x + 8. + i as f32 * (segment_w + 4.);
            c.rect(xx, 186., segment_w, 4., 2., 0x222732);
            let fill = (portion * segments as f32 - i as f32).clamp(0., 1.);
            if fill > 0. {
                c.rect(xx, 186., segment_w * fill, 4., 2., render::TASK_ACCENT);
            }
        }
        let caption = if total == 0 {
            i18n::tr("Belum ada").into()
        } else if done == total {
            i18n::tr("Semua selesai").into()
        } else {
            i18n::format!("{} tersisa", "{} remaining", total - done)
        };
        c.text(
            &caption,
            x + 8.,
            198.,
            w - 12.,
            if w < 100. { 9. } else { 10.5 },
            false,
            if total > 0 && done == total {
                render::TASK_ACCENT
            } else {
                MUTED
            },
        );
    }

    pub(crate) unsafe fn draw_compact_player(&mut self, c: &Canvas, state: &Shared) {
        unsafe {
            let track = state
                .media
                .as_ref()
                .and_then(|m| m.snapshot.lock().ok().map(|s| s.clone()))
                .unwrap_or_default();
            let x = 70.;
            let cw = (state.data.settings.width - 88) as f32;
            if let Some(bytes) = &track.cover {
                let _ = c.cover(
                    &format!("{}|{}|{}", track.title, track.artist, track.cover_revision),
                    bytes,
                    x,
                    26.,
                    48.,
                );
            } else {
                c.rect(x, 26., 48., 48., 10., 0x273642);
                c.icon("music-2", x + 15., 41., 18., 0x9cb8cd);
            }
            c.text(
                if track.title.is_empty() {
                    i18n::tr("Siap diputar")
                } else {
                    &track.title
                },
                x + 60.,
                29.,
                cw - 60.,
                14.,
                true,
                INK,
            );
            c.text(
                if track.artist.is_empty() {
                    i18n::tr("Media Windows")
                } else {
                    &track.artist
                },
                x + 60.,
                52.,
                cw - 60.,
                11.,
                false,
                MUTED,
            );
            let lyric = if state.data.settings.show_lyrics {
                track.lyric_index()
            } else {
                None
            };
            let caption = lyric
                .and_then(|i| track.lyrics.get(i))
                .map(|l| l.text.as_str())
                .unwrap_or_else(|| track.lyrics_message());
            c.text(caption, x, 88., cw, 15., true, INK);
            if let Some(next) = lyric.and_then(|i| track.lyrics.get(i + 1)) {
                c.text(&next.text, x, 115., cw, 11., false, 0x87939f);
            }
            let fraction = if track.duration > 0. {
                (track.position_now() / track.duration).clamp(0., 1.) as f32
            } else {
                0.
            };
            c.wave(
                x,
                131.,
                cw,
                fraction,
                track.position_now(),
                state.data.settings.motion,
            );
            if track.duration > 0. {
                self.hit(x as i32 + 7, 143, cw as i32 - 14, 22, Action::Seek);
            }
            c.text(
                &crate::ui::clock(track.position_now()),
                x,
                169.,
                60.,
                9.5,
                false,
                MUTED,
            );
            c.text(
                &crate::ui::clock(track.duration),
                x + cw - 36.,
                169.,
                36.,
                9.5,
                false,
                MUTED,
            );
            let start = x + (cw - 5. * 38. - 4. * 8.) / 2.;
            let key = format!("{}|{}", track.title, track.artist);
            for (i, (icon, action, active)) in [
                (
                    "mic-2",
                    Action::Setting(16, 1),
                    state.data.settings.show_lyrics,
                ),
                ("skip-back", Action::Media(1), false),
                (
                    if track.playing { "pause" } else { "play" },
                    Action::Media(0),
                    track.playing,
                ),
                ("skip-forward", Action::Media(2), false),
                (
                    "heart",
                    Action::Favorite,
                    state.data.favorites.contains(&key),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                self.icon_button(
                    c,
                    icon,
                    (start + i as f32 * 46.).round() as i32,
                    190,
                    action,
                    active,
                );
            }
        }
    }
}
