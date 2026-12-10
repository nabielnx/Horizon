//! Calendar page and event editor.
use super::*;

impl Window {
    pub(super) unsafe fn figma_calendar(&mut self, c: &Canvas, state: &Shared) {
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
    pub(super) unsafe fn figma_event_editor(&mut self, c: &Canvas) {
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
}
