//! Centralized, zero-HWND Direct2D hover tooltip engine for Horizon.
use crate::*;
use std::time::Instant;

pub(crate) const TIMER_ID: usize = 4;
pub(crate) const DWELL_MS: u32 = 350;
const GRACE_MS: u128 = 250;
const FADE_SECS: f32 = 0.11;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) target: Option<Action>,
    pub(crate) anchor: Option<(i32, i32, i32, i32)>,
    pub(crate) hovered_at: Option<Instant>,
    pub(crate) shown_at: Option<Instant>,
    pub(crate) last_visible_at: Option<Instant>,
}

impl State {
    pub(crate) unsafe fn observe(
        &mut self,
        hwnd: HWND,
        hit: Option<&Hit>,
        suppress: bool,
        now: Instant,
    ) -> bool {
        let hit = match hit {
            Some(hit) if !suppress => hit,
            _ => {
                let was_shown = self.shown_at.is_some();
                if was_shown {
                    self.last_visible_at = Some(now);
                }
                self.target = None;
                self.anchor = None;
                self.hovered_at = None;
                self.shown_at = None;
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_ID);
                }
                return was_shown;
            }
        };
        let rect = (hit.x, hit.y, hit.w, hit.h);
        if self.target == Some(hit.action) && self.anchor == Some(rect) {
            return false;
        }
        let was_shown = self.shown_at.is_some();
        let in_grace = was_shown
            || self
                .last_visible_at
                .is_some_and(|t| now.saturating_duration_since(t).as_millis() <= GRACE_MS);
        self.target = Some(hit.action);
        self.anchor = Some(rect);
        self.hovered_at = Some(now);
        if in_grace {
            self.shown_at = Some(now);
            self.last_visible_at = Some(now);
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_ID);
            }
            true
        } else {
            self.shown_at = None;
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_ID, DWELL_MS, None);
            }
            was_shown
        }
    }

    pub(crate) unsafe fn on_timer(&mut self, hwnd: HWND, now: Instant) -> bool {
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_ID);
        }
        if self.target.is_some() && self.shown_at.is_none() {
            self.shown_at = Some(now);
            self.last_visible_at = Some(now);
            return true;
        }
        false
    }

    pub(crate) unsafe fn hide(&mut self, hwnd: HWND) {
        self.target = None;
        self.anchor = None;
        self.hovered_at = None;
        self.shown_at = None;
        self.last_visible_at = None;
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_ID);
        }
    }

    pub(crate) fn animating(&self, now: Instant, motion: bool) -> bool {
        motion
            && self
                .shown_at
                .is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() < FADE_SECS)
    }

    pub(crate) fn opacity(&self, now: Instant, motion: bool) -> f32 {
        let Some(at) = self.shown_at else {
            return 0.;
        };
        if !motion {
            return 1.;
        }
        let t = (now.saturating_duration_since(at).as_secs_f32() / FADE_SECS).clamp(0., 1.);
        motion::ease(t)
    }
}

pub(crate) fn resolve(action: Action, w: &Window, state: &Shared) -> Option<String> {
    if w.settings {
        return match action {
            Action::Page(0) => Some(i18n::tr("Bentuk, ukuran, dan palet Horizon.").into()),
            Action::Page(1) => Some(i18n::tr("Gerak, bahasa, dan integrasi Windows.").into()),
            Action::Page(2) => Some(i18n::tr("Ritme sesi kerja dan jeda istirahat.").into()),
            Action::Page(3) => Some(i18n::tr("Target dan jadwal pengingat hidrasi harian.").into()),
            Action::Page(4) => {
                Some(i18n::tr("Warna sampul, lirik sinkron, dan sumber media.").into())
            }
            Action::Page(5) => Some(i18n::tr("Suara pengingat dan jeda sebelum acara.").into()),
            Action::Page(6) => Some(
                i18n::tr("Atur transparansi tiap halaman dan mode idle secara terpisah.").into(),
            ),
            Action::Page(7) => {
                Some(i18n::tr("Versi aplikasi dan informasi penyimpanan lokal.").into())
            }
            Action::Page(assistant::SETTINGS_PAGE) => {
                Some(i18n::tr("Penyedia, model, dan API key Asisten AI").into())
            }
            Action::TestSound => Some(i18n::tr("Putar nada uji notifikasi").into()),
            Action::AiSaveKey => Some(i18n::tr("Simpan konfigurasi AI").into()),
            Action::AiDeleteKey => Some(i18n::tr("Hapus API key tersimpan").into()),
            Action::Exit => Some(i18n::tr("Tutup aplikasi Horizon").into()),
            _ => None,
        };
    }

    match action {
        // Sidebar & navigation
        Action::Page(0) => Some(i18n::tr("Musik").into()),
        Action::Page(monitor::PAGE) => Some(i18n::tr("Monitor sistem").into()),
        Action::Page(assistant::PAGE) => Some(i18n::tr("Asisten AI").into()),
        Action::Page(4) => Some(i18n::tr("Tugas").into()),
        Action::Page(1) => Some(i18n::tr("Fokus").into()),
        Action::Page(5) => Some(i18n::tr("Berkas").into()),
        Action::Page(2) => Some(i18n::tr("Kalender").into()),
        Action::Page(3) => Some(i18n::tr("Air").into()),
        Action::Settings => Some(i18n::tr("Pengaturan").into()),
        Action::SettingsAt(assistant::SETTINGS_PAGE) => Some(i18n::tr("Buka Pengaturan AI").into()),
        Action::SettingsAt(_) => Some(i18n::tr("Pengaturan").into()),

        // Music & Spotify
        Action::Media(0) => {
            let playing = state
                .media
                .as_ref()
                .and_then(|m| m.snapshot.lock().ok())
                .is_some_and(|t| t.playing);
            Some(i18n::tr(if playing { "Jeda" } else { "Putar" }).into())
        }
        Action::Media(1) => Some(i18n::tr("Lagu sebelumnya").into()),
        Action::Media(2) => Some(i18n::tr("Lagu berikutnya").into()),
        Action::Favorite => {
            let fav = state
                .media
                .as_ref()
                .and_then(|m| m.snapshot.lock().ok())
                .is_some_and(|t| {
                    !t.title.is_empty()
                        && state
                            .data
                            .favorites
                            .contains(&format!("{} - {}", t.title, t.artist))
                });
            Some(
                i18n::tr(if fav {
                    "Hapus dari favorit"
                } else {
                    "Simpan ke favorit"
                })
                .into(),
            )
        }
        Action::CoverSource => Some(i18n::tr("Buka sumber sampul").into()),
        Action::SpotifyMute => {
            let muted = state
                .spotify_volume
                .as_ref()
                .and_then(|v| v.snapshot.lock().ok())
                .is_some_and(|s| s.muted);
            Some(
                i18n::tr(if muted {
                    "Bunyikan Spotify"
                } else {
                    "Bisukan Spotify"
                })
                .into(),
            )
        }
        Action::SpotifyVolume => Some(i18n::tr("Geser untuk atur volume Spotify").into()),
        Action::SpotifySearchPanel => Some(
            i18n::tr(if w.spotify_search.open {
                "Tutup pencarian Spotify"
            } else {
                "Cari lagu di Spotify"
            })
            .into(),
        ),
        Action::SpotifySearchSubmit => Some(i18n::tr("Cari lagu").into()),
        Action::SpotifySearchWeb => Some(i18n::tr("Buka di browser").into()),
        Action::SpotifySearchSetup => Some(i18n::tr("Hubungkan akun Spotify").into()),
        Action::SpotifySearchPlay(_) => Some(i18n::tr("Putar di Spotify").into()),
        Action::SpotifySearchLink(_) => Some(i18n::tr("Buka tautan lagu").into()),
        Action::SpotifySearchDisconnect => Some(i18n::tr("Putuskan Spotify").into()),
        Action::SpotifySearchCopyRedirect => Some(i18n::tr("Salin redirect URI").into()),
        Action::SpotifySearchHelp => Some(i18n::tr("Buka Spotify Dashboard").into()),

        // Monitor
        Action::ToggleMonitorCompact => Some(
            i18n::tr(if state.data.settings.monitor_in_compact {
                "Sembunyikan monitor saat idle"
            } else {
                "Tampilkan CPU, RAM, & jaringan saat idle"
            })
            .into(),
        ),
        Action::OpenTaskManager => Some(i18n::tr("Buka Windows Task Manager").into()),

        // Assistant AI
        Action::AiSend => Some(i18n::tr("Kirim pertanyaan · Enter").into()),
        Action::AiVoice => Some(i18n::tr("Dikte suara").into()),
        Action::AiHistory => Some(
            i18n::tr(if w.assistant.history_open {
                "Kembali ke obrolan"
            } else {
                "Riwayat obrolan"
            })
            .into(),
        ),
        Action::AiDeleteChat(_) => Some(i18n::tr("Hapus obrolan").into()),
        Action::AiAttach => Some(i18n::tr("Lampirkan berkas atau gambar").into()),
        Action::AiDetach(_) => Some(i18n::tr("Lepas lampiran").into()),
        Action::AiScrollAttachments(d) if d < 0 => Some(i18n::tr("Lampiran sebelumnya").into()),
        Action::AiScrollAttachments(_) => Some(i18n::tr("Lampiran berikutnya").into()),
        Action::AiClear => Some(i18n::tr("Mulai obrolan baru").into()),
        Action::AiCopy => Some(i18n::tr("Salin jawaban").into()),
        Action::AiAddTask => Some(i18n::tr("Simpan ke daftar Tugas").into()),

        // Tasks & Workspaces
        Action::StartNewWorkspace => Some(i18n::tr("Buat workspace baru").into()),
        Action::StartRenameWorkspace(_) => Some(i18n::tr("Ubah nama workspace").into()),
        Action::DeleteTaskWorkspace(_) => {
            Some(i18n::tr("Hapus workspace · tugas pindah ke Utama").into())
        }
        Action::CancelTaskComposer => Some(i18n::tr("Batal · Esc").into()),
        Action::ScrollTaskWorkspaces(d) if d < 0 => {
            Some(i18n::tr("Geser workspace ke kiri").into())
        }
        Action::ScrollTaskWorkspaces(_) => Some(i18n::tr("Geser workspace ke kanan").into()),
        Action::SelectTaskWorkspace(idx) => {
            let name = if idx == 0 {
                i18n::tr("Utama")
            } else {
                state
                    .data
                    .task_workspaces
                    .get(idx - 1)
                    .map_or("", String::as_str)
            };
            if name.is_empty() {
                return None;
            }
            let indices = state.data.workspace_task_indices(idx);
            let pending = indices
                .iter()
                .filter(|&&i| !state.data.tasks[i].done)
                .count();
            if indices.is_empty() {
                Some(i18n::format!("{} · kosong", "{} · empty", name))
            } else if pending == 0 {
                Some(i18n::format!("{} · semua selesai", "{} · all done", name))
            } else {
                Some(i18n::format!(
                    "{} · {} tersisa",
                    "{} · {} remaining",
                    name,
                    pending
                ))
            }
        }
        Action::EditTask(_) => Some(i18n::tr("Edit tugas").into()),
        Action::DeleteTask(_) => Some(i18n::tr("Hapus tugas").into()),
        Action::TaskPriorityMenu => Some(i18n::tr("Ubah prioritas tugas").into()),
        Action::TaskDeadlineMenu => Some(
            i18n::tr(if w.task_due.is_some() {
                "Ubah deadline & pengingat"
            } else {
                "Atur deadline & pengingat"
            })
            .into(),
        ),
        Action::ClearTaskDeadline => Some(i18n::tr("Hapus deadline").into()),
        Action::TaskDeadlineMonth(d) if d < 0 => Some(i18n::tr("Bulan sebelumnya").into()),
        Action::TaskDeadlineMonth(_) => Some(i18n::tr("Bulan berikutnya").into()),
        Action::SetTaskDeadlinePreset(0) => Some(i18n::tr("30 menit dari sekarang").into()),
        Action::SetTaskDeadlinePreset(1) => Some(i18n::tr("1 jam dari sekarang").into()),
        Action::SetTaskDeadlinePreset(2) => Some(i18n::tr("Hari ini pukul 23:59").into()),
        Action::SetTaskDeadlinePreset(_) => Some(i18n::tr("Besok pukul 09:00").into()),
        Action::AdjustTaskDeadline(-60) => Some(i18n::tr("Kurangi 1 jam").into()),
        Action::AdjustTaskDeadline(60) => Some(i18n::tr("Tambah 1 jam").into()),
        Action::AdjustTaskDeadline(-5) => Some(i18n::tr("Kurangi 5 menit").into()),
        Action::AdjustTaskDeadline(5) => Some(i18n::tr("Tambah 5 menit").into()),
        Action::SetTaskRemindMinutes(0) => Some(i18n::tr("Ingatkan tepat saat deadline").into()),
        Action::SetTaskRemindMinutes(60) => Some(i18n::tr("Ingatkan 1 jam sebelum").into()),
        Action::SetTaskRemindMinutes(m) => Some(i18n::format!(
            "Ingatkan {} mnt sebelum",
            "Remind {} min before",
            m
        )),
        Action::AddTask => Some(
            i18n::tr(match w.task_composer {
                TaskComposer::NewWorkspace => "Simpan workspace baru · Enter",
                TaskComposer::RenameWorkspace(_) => "Simpan nama workspace · Enter",
                TaskComposer::EditTask(_) => "Simpan perubahan tugas · Enter",
                TaskComposer::Add => "Tambah tugas · Enter",
            })
            .into(),
        ),

        // Focus
        Action::Focus => Some(
            i18n::tr(if state.running.is_some() {
                "Jeda sesi fokus"
            } else {
                "Mulai sesi fokus"
            })
            .into(),
        ),
        Action::Reset => Some(i18n::tr("Atur ulang timer").into()),
        Action::FocusTaskMenu => Some(i18n::tr("Tautkan tugas ke sesi fokus").into()),
        Action::StartFocusBreak => Some(i18n::tr("Mulai waktu jeda").into()),
        Action::ExtendFocus => Some(i18n::tr("Perpanjang fokus 5 menit").into()),
        Action::FinishFocusTask => Some(i18n::tr("Tandai tugas selesai").into()),

        // Shelf / Files
        Action::PickShelfFiles => Some(i18n::tr("Tambah berkas ke rak cepat").into()),
        Action::ClearShelfFiles => Some(i18n::tr("Kosongkan semua berkas").into()),
        Action::OpenShelfFile(_) => Some(i18n::tr("Buka berkas").into()),
        Action::OpenFileFolder(_) => Some(i18n::tr("Buka lokasi folder").into()),
        Action::CopyFilePath(_) => Some(i18n::tr("Salin path berkas").into()),
        Action::ToggleShelfPreview(_) => Some(
            i18n::tr(if w.shelf_preview_open {
                "Tutup pratinjau"
            } else {
                "Lihat pratinjau berkas"
            })
            .into(),
        ),
        Action::RemoveShelfFile(_) => Some(i18n::tr("Hapus dari rak").into()),
        Action::AiFromShelf(_) => Some(i18n::tr("Kirim berkas ke Asisten AI").into()),
        Action::ShelfList => Some(i18n::tr("Kembali ke daftar berkas").into()),

        // Calendar
        Action::Month(d) if d < 0 => Some(i18n::tr("Bulan sebelumnya").into()),
        Action::Month(_) => Some(i18n::tr("Bulan berikutnya").into()),
        Action::Today => Some(i18n::tr("Kembali ke hari ini").into()),
        Action::EventForm => Some(
            i18n::tr(if w.calendar.form {
                "Tutup formulir acara"
            } else {
                "Tambah acara baru"
            })
            .into(),
        ),
        Action::EditEvent(_) => Some(i18n::tr("Edit acara").into()),
        Action::DeleteEvent(_) => Some(i18n::tr("Hapus acara").into()),
        Action::EventLink(_) => Some(i18n::tr("Buka tautan acara").into()),
        Action::CancelEditEvent => Some(i18n::tr("Batal edit acara").into()),
        Action::CalendarAgenda => Some(i18n::tr("Lihat daftar agenda").into()),
        Action::AgendaPage(d) if d < 0 => Some(i18n::tr("Agenda sebelumnya").into()),
        Action::AgendaPage(_) => Some(i18n::tr("Agenda berikutnya").into()),

        // Water
        Action::Drink => Some(i18n::tr("Catat 1 gelas air").into()),
        Action::SubtractWater(amt) => Some(i18n::format!("Kurangi {} ml", "Subtract {} ml", amt)),
        Action::DrinkAmount(amt) => Some(i18n::format!("Tambah {} ml", "Add {} ml", amt)),
        Action::ResetWater => Some(i18n::tr("Atur ulang catatan air hari ini").into()),

        // Alerts & Mascot
        Action::DismissAlert => Some(i18n::tr("Tutup pengingat").into()),
        Action::PetMascot => Some(i18n::tr("Elus maskot").into()),

        _ => None,
    }
}

pub(crate) fn place(
    anchor: (i32, i32, i32, i32),
    tip_w: f32,
    tip_h: f32,
    win_w: i32,
    win_h: i32,
    is_settings: bool,
) -> (f32, f32) {
    let (ax, ay, aw, ah) = anchor;
    let ww = win_w as f32;
    let wh = win_h as f32;
    let sidebar_edge = if is_settings { 190 } else { 62 };
    if ax < sidebar_edge {
        let tx = ((ax + aw) as f32 + 8.).min((ww - tip_w - 8.).max(8.));
        let ty = (ay as f32 + (ah as f32 - tip_h) / 2.).clamp(6., (wh - tip_h - 6.).max(6.));
        return (tx, ty);
    }
    let min_x = if is_settings { 8. } else { 66. };
    let max_x = (ww - tip_w - 8.).max(min_x);
    let tx = (ax as f32 + (aw as f32 - tip_w) / 2.).clamp(min_x, max_x);
    let top_zone = if is_settings { 48 } else { 64 };
    let ty = if ay < top_zone {
        let below = (ay + ah) as f32 + 6.;
        if below + tip_h <= wh - 6. {
            below
        } else {
            (ay as f32 - tip_h - 6.).max(6.)
        }
    } else {
        let above = ay as f32 - tip_h - 6.;
        if above >= 6. {
            above
        } else {
            ((ay + ah) as f32 + 6.).min((wh - tip_h - 6.).max(6.))
        }
    };
    (tx, ty)
}

impl Window {
    pub(crate) unsafe fn draw_tooltip(&self, c: &Canvas, state: &Shared) {
        if !self.settings && (!self.expanded || self.expansion < 0.98) {
            return;
        }
        if self.pressed
            || self.scrubbing.is_some()
            || self.volume_drag.is_some()
            || self.workspace_drag.is_some()
        {
            return;
        }
        let Some(action) = self.tooltip.target else {
            return;
        };
        let Some(anchor) = self.tooltip.anchor else {
            return;
        };
        let now = Instant::now();
        let alpha = self.tooltip.opacity(now, state.data.settings.motion);
        if alpha <= 0.001 {
            return;
        }
        let Some(text) = resolve(action, self, state) else {
            return;
        };
        let (win_w, win_h) = if self.settings {
            (710, 550)
        } else {
            (
                state.data.settings.width,
                panel_height(&state.data.settings),
            )
        };
        let max_w = if self.settings {
            320.
        } else {
            (win_w as f32 - 78.).clamp(110., 280.)
        };
        let text_w = c.measure_text(&text, 10., true).ceil();
        let tip_w = (text_w + 18.).clamp(40., max_w);
        let tip_h = 24.;
        let (tx, ty) = place(anchor, tip_w, tip_h, win_w, win_h, self.settings);
        let fading = alpha < 0.999;
        if fading {
            c.push_design_opacity((tx - 2., ty - 2., tip_w + 4., tip_h + 6.), alpha);
        }
        c.rect(tx, ty + 2., tip_w, tip_h, 7., 0x80000000);
        c.rect(tx, ty, tip_w, tip_h, 7., 0x222630);
        c.outline(tx + 0.5, ty + 0.5, tip_w - 1., tip_h - 1., 6.5, 0x454f62);
        c.text(
            &text,
            tx + 9.,
            ty + 5.5,
            (tip_w - 18.).max(20.),
            10.,
            true,
            0xf4f6f8,
        );
        if fading {
            c.pop_design_opacity();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_keeps_tooltips_inside_notch_bounds_at_narrow_and_wide_widths() {
        for win_w in [360, 480, 560, 680] {
            let win_h = 280;
            // Sidebar icon -> right of sidebar
            let (sx, sy) = place((14, 100, 34, 34), 84., 24., win_w, win_h, false);
            assert!(sx >= 56. && sx + 84. <= win_w as f32 - 8.);
            assert!(sy >= 6. && sy + 24. <= win_h as f32 - 6.);

            // Top-right '+' button -> below button and clamped inside right edge
            let (tx, ty) = place((win_w - 44, 28, 26, 26), 140., 24., win_w, win_h, false);
            assert!(tx >= 66. && tx + 140. <= win_w as f32 - 8.);
            assert!(ty >= 54. && ty + 24. <= win_h as f32 - 6.);

            // Bottom-right submit button -> above button and clamped inside right edge
            let (bx, by) = place((win_w - 56, 230, 38, 38), 150., 24., win_w, win_h, false);
            assert!(bx >= 66. && bx + 150. <= win_w as f32 - 8.);
            assert!(by >= 6. && by + 24. <= 230.);
        }
    }

    #[test]
    fn opacity_reaches_full_visibility_and_stops_animating() {
        let now = Instant::now();
        let mut s = State::default();
        assert_eq!(s.opacity(now, true), 0.);
        assert!(!s.animating(now, true));

        s.shown_at = Some(now);
        assert!(s.animating(now, true));
        assert!(!s.animating(now, false));
        assert_eq!(s.opacity(now, false), 1.);

        let settled = now + std::time::Duration::from_millis(200);
        assert!(!s.animating(settled, true));
        assert_eq!(s.opacity(settled, true), 1.);
    }
}
