//! Music page: cover, playback, synced lyrics and Spotify search.
use super::*;

impl Window {
    pub(super) unsafe fn figma_cover(
        &mut self,
        c: &Canvas,
        track: &media::Track,
        b: (f32, f32, f32, f32),
    ) {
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
    pub(super) unsafe fn figma_music(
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
    pub(super) unsafe fn figma_music_lyrics(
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
    pub(super) unsafe fn figma_spotify_search(&mut self, c: &Canvas, panel_width: f32) {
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
}
