//! Deadline picker popup: calendar grid and time controls.

use super::*;

impl Window {
    pub(super) unsafe fn draw_deadline_popup(&mut self, c: &Canvas, width: i32, now_ts: i64) {
        let pop = input::deadline_popup(width);
        let px = pop.x as f32;
        let py = pop.y as f32;
        let pw = pop.width as f32;
        let ph = pop.height as f32;
        let wide = width >= 480;
        let mut pop_hits: Vec<Hit> = Vec::with_capacity(56);

        c.rect(px, py + 3., pw, ph, 11., 0x80000000);
        c.rect(px, py, pw, ph, 11., 0x181a1e);
        c.outline(px, py, pw, ph, 11., 0x2d323b);

        let now_dt = Local
            .timestamp_opt(now_ts, 0)
            .single()
            .unwrap_or_else(Local::now);
        let today = now_dt.date_naive();
        let preview_ts = self.task_due.unwrap_or_else(|| default_deadline_ts(now_ts));
        let dt = Local
            .timestamp_opt(preview_ts, 0)
            .single()
            .unwrap_or(now_dt);
        let has_due = self.task_due.is_some();
        let selected_date = self
            .task_due
            .and_then(|ts| Local.timestamp_opt(ts, 0).single())
            .map(|d| d.date_naive());

        if wide {
            self.draw_deadline_calendar(
                c,
                (px + 10., py + 10., 175., 174.),
                today,
                selected_date,
                &mut pop_hits,
            );
            c.rect(px + 194., py + 10., 1., 174., 0., 0x252a33);
            self.draw_deadline_controls(
                c,
                (px + 204., py + 10., 170., 174.),
                now_ts,
                dt,
                has_due,
                true,
                &mut pop_hits,
            );
        } else {
            // Narrow header tabs: [ Kalender ] [ Waktu ]  [ Hapus ]
            let tab_y = py + 8.;
            let tabs = [(0u8, i18n::tr("Kalender")), (1u8, i18n::tr("Waktu"))];
            for (i, (tab_id, label)) in tabs.into_iter().enumerate() {
                let tx = px + 10. + i as f32 * 86.;
                let tw = 80.;
                let th = 22.;
                let active = self.deadline_tab == tab_id;
                let thov = self.pointer.0 >= tx as i32
                    && self.pointer.0 < (tx + tw) as i32
                    && self.pointer.1 >= tab_y as i32
                    && self.pointer.1 < (tab_y + th) as i32;
                c.rect(
                    tx,
                    tab_y,
                    tw,
                    th,
                    6.,
                    if active {
                        0x1e8e56
                    } else if thov {
                        0x272c36
                    } else {
                        0x1e2229
                    },
                );
                c.outline(
                    tx + 0.5,
                    tab_y + 0.5,
                    tw - 1.,
                    th - 1.,
                    5.5,
                    if active { 0x2effffff } else { 0x2b313b },
                );
                c.center(
                    label,
                    tx,
                    tab_y + 4.5,
                    tw,
                    9.5,
                    active,
                    if active {
                        0xffffff
                    } else if thov {
                        INK
                    } else {
                        MUTED
                    },
                );
                pop_hits.push(Hit {
                    x: tx as i32,
                    y: tab_y as i32,
                    w: tw as i32,
                    h: th as i32,
                    action: Action::SetDeadlineTab(tab_id),
                });
            }
            if has_due {
                let cx = px + pw - 58.;
                let cy = py + 9.;
                let chov = self.pointer.0 >= cx as i32
                    && self.pointer.0 < (cx + 48.) as i32
                    && self.pointer.1 >= cy as i32
                    && self.pointer.1 < (cy + 20.) as i32;
                c.rect(cx, cy, 48., 20., 6., if chov { 0x3b2429 } else { 0x2a1c20 });
                c.center(i18n::tr("Hapus"), cx, cy + 3.5, 48., 9., true, 0xf1a1a8);
                pop_hits.push(Hit {
                    x: cx as i32,
                    y: cy as i32,
                    w: 48,
                    h: 20,
                    action: Action::ClearTaskDeadline,
                });
            }
            if self.deadline_tab == 0 {
                self.draw_deadline_calendar(
                    c,
                    (px + 10., py + 34., 240., 130.),
                    today,
                    selected_date,
                    &mut pop_hits,
                );
                c.rect(px + 10., py + 166., pw - 20., 1., 0., 0x252a33);
                let footer_label = if let Some(at) = self.task_due {
                    format_deadline_full(at, now_ts)
                } else {
                    i18n::tr("Tanpa deadline").to_owned()
                };
                c.text(
                    &footer_label,
                    px + 10.,
                    py + 173.,
                    168.,
                    9.5,
                    has_due,
                    if has_due { render::TASK_ACCENT } else { MUTED },
                );
                let done_x = px + pw - 68.;
                let done_y = py + 170.;
                let dhov = self.pointer.0 >= done_x as i32
                    && self.pointer.0 < (done_x + 58.) as i32
                    && self.pointer.1 >= done_y as i32
                    && self.pointer.1 < (done_y + 20.) as i32;
                c.rect(
                    done_x,
                    done_y,
                    58.,
                    20.,
                    6.,
                    if dhov { 0x27a366 } else { 0x1e8e56 },
                );
                c.center(
                    i18n::tr("Simpan"),
                    done_x,
                    done_y + 3.5,
                    58.,
                    9.5,
                    true,
                    0xffffff,
                );
                pop_hits.push(Hit {
                    x: done_x as i32,
                    y: done_y as i32,
                    w: 58,
                    h: 20,
                    action: Action::TaskDeadlineMenu,
                });
            } else {
                self.draw_deadline_controls(
                    c,
                    (px + 10., py + 36., 240., 150.),
                    now_ts,
                    dt,
                    has_due,
                    false,
                    &mut pop_hits,
                );
            }
        }

        self.hits.splice(0..0, pop_hits);
    }

    pub(super) unsafe fn draw_deadline_calendar(
        &self,
        c: &Canvas,
        rect: (f32, f32, f32, f32),
        today: chrono::NaiveDate,
        selected: Option<chrono::NaiveDate>,
        hits: &mut Vec<Hit>,
    ) {
        let (x, y, w, h) = rect;
        let month_name = i18n::tr(calendar::MONTHS[self.deadline_month.month0() as usize]);
        let title = format!("{month_name} {}", self.deadline_month.year());
        c.text(&title, x + 2., y + 1., (w - 44.).max(60.), 10.5, true, INK);

        for (i, (delta, icon)) in [(-1, "chevron-left"), (1, "chevron-right")]
            .into_iter()
            .enumerate()
        {
            let bx = x + w - 41. + i as f32 * 22.;
            let by = y;
            let bhov = self.pointer.0 >= bx as i32
                && self.pointer.0 < (bx + 19.) as i32
                && self.pointer.1 >= by as i32
                && self.pointer.1 < (by + 19.) as i32;
            c.rect(bx, by, 19., 19., 5., if bhov { 0x282d37 } else { 0x1e2229 });
            c.outline(
                bx + 0.5,
                by + 0.5,
                18.,
                18.,
                4.5,
                if bhov { 0x3f4756 } else { 0x2b313b },
            );
            c.icon(
                icon,
                bx + 5.,
                by + 5.,
                9.,
                if bhov { 0xffffff } else { 0xcbd5e1 },
            );
            hits.push(Hit {
                x: bx as i32,
                y: by as i32,
                w: 19,
                h: 19,
                action: Action::TaskDeadlineMonth(delta),
            });
        }

        let col_w = (w / 7.).floor();
        let grid_x = x + (w - col_w * 7.) / 2.;
        let wk_y = y + 23.;
        let weekdays = if i18n::english() {
            ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
        } else {
            ["Sn", "Sl", "Rb", "Km", "Jm", "Sb", "Mg"]
        };
        for (col, day_name) in weekdays.into_iter().enumerate() {
            c.center(
                day_name,
                grid_x + col as f32 * col_w,
                wk_y,
                col_w,
                8.5,
                true,
                0x747e8d,
            );
        }

        let start = self.deadline_month
            - chrono::Duration::days(self.deadline_month.weekday().num_days_from_monday() as i64);
        let grid_y = wk_y + 15.;
        let row_h = ((h - 38.) / 6.).floor().max(15.);
        let cell_w = (col_w - 2.).max(18.);
        let cell_h = (row_h - 2.).max(14.);
        let digit_size = if row_h >= 20. { 9.5 } else { 8.5 };
        for i in 0..42 {
            let date = start + chrono::Duration::days(i as i64);
            let row = i / 7;
            let col = i % 7;
            let cx = grid_x + col as f32 * col_w + (col_w - cell_w) / 2.;
            let cy = grid_y + row as f32 * row_h + (row_h - cell_h) / 2.;
            let in_month = date.month() == self.deadline_month.month();
            let is_past = date < today;
            let is_today = date == today;
            let is_selected = selected == Some(date);
            let chov = !is_past
                && self.pointer.0 >= cx as i32
                && self.pointer.0 < (cx + cell_w) as i32
                && self.pointer.1 >= cy as i32
                && self.pointer.1 < (cy + cell_h) as i32;
            if is_selected {
                c.rect(cx, cy, cell_w, cell_h, 6., 0x1e8e56);
                c.outline(
                    cx + 0.5,
                    cy + 0.5,
                    cell_w - 1.,
                    cell_h - 1.,
                    5.5,
                    0x2effffff,
                );
            } else if chov {
                c.rect(cx, cy, cell_w, cell_h, 6., 0x272c36);
            } else if is_today {
                c.rect(cx, cy, cell_w, cell_h, 6., 0x172b22);
                c.outline(cx + 0.5, cy + 0.5, cell_w - 1., cell_h - 1., 5.5, 0x2d6b4e);
            }
            let color = if is_selected {
                0xffffff
            } else if is_past {
                0x464e5a
            } else if is_today {
                render::TASK_ACCENT
            } else if in_month {
                if chov { 0xffffff } else { 0xd8dee6 }
            } else {
                0x67707e
            };
            let day_str = date.day().to_string();
            c.center(
                &day_str,
                cx,
                cy + (cell_h - digit_size) / 2. - 1.5,
                cell_w,
                digit_size,
                is_selected || is_today,
                color,
            );
            if !is_past {
                hits.push(Hit {
                    x: cx as i32,
                    y: cy as i32,
                    w: cell_w as i32,
                    h: cell_h as i32,
                    action: Action::PickTaskDeadlineDate(date.num_days_from_ce()),
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn draw_deadline_controls(
        &self,
        c: &Canvas,
        rect: (f32, f32, f32, f32),
        now_ts: i64,
        dt: chrono::DateTime<Local>,
        has_due: bool,
        show_header: bool,
        hits: &mut Vec<Hit>,
    ) {
        let (x, y, w, h) = rect;
        let mut cursor_y = y;
        if show_header {
            c.text(
                i18n::tr("Waktu & Pengingat"),
                x,
                cursor_y + 1.,
                (w - 50.).max(80.),
                10.,
                true,
                INK,
            );
            if has_due {
                let cx = x + w - 46.;
                let chov = self.pointer.0 >= cx as i32
                    && self.pointer.0 < (cx + 46.) as i32
                    && self.pointer.1 >= cursor_y as i32
                    && self.pointer.1 < (cursor_y + 19.) as i32;
                c.rect(
                    cx,
                    cursor_y,
                    46.,
                    19.,
                    6.,
                    if chov { 0x3b2429 } else { 0x2a1c20 },
                );
                c.center(
                    i18n::tr("Hapus"),
                    cx,
                    cursor_y + 3.,
                    46.,
                    9.,
                    true,
                    0xf1a1a8,
                );
                hits.push(Hit {
                    x: cx as i32,
                    y: cursor_y as i32,
                    w: 46,
                    h: 19,
                    action: Action::ClearTaskDeadline,
                });
            }
            cursor_y += 25.;
        }

        // Quick presets (2x2 in wide right column, 1x4 in narrow Waktu tab)
        let presets = [
            (0u8, "+30m"),
            (1u8, i18n::tr("+1j")),
            (2u8, i18n::tr("Hari ini")),
            (3u8, i18n::tr("Besok")),
        ];
        if show_header {
            let bw = ((w - 6.) / 2.).floor();
            let bh = 22.;
            for (i, (id, label)) in presets.into_iter().enumerate() {
                let col = i % 2;
                let row = i / 2;
                let bx = x + col as f32 * (bw + 6.);
                let by = cursor_y + row as f32 * (bh + 5.);
                let bhov = self.pointer.0 >= bx as i32
                    && self.pointer.0 < (bx + bw) as i32
                    && self.pointer.1 >= by as i32
                    && self.pointer.1 < (by + bh) as i32;
                c.rect(bx, by, bw, bh, 6., if bhov { 0x272c36 } else { 0x1e2229 });
                c.outline(
                    bx + 0.5,
                    by + 0.5,
                    bw - 1.,
                    bh - 1.,
                    5.5,
                    if bhov { 0x3f4756 } else { 0x2b313b },
                );
                c.center(
                    label,
                    bx,
                    by + 4.5,
                    bw,
                    9.,
                    true,
                    if bhov { 0xffffff } else { 0xd1d8e0 },
                );
                hits.push(Hit {
                    x: bx as i32,
                    y: by as i32,
                    w: bw as i32,
                    h: bh as i32,
                    action: Action::SetTaskDeadlinePreset(id),
                });
            }
            cursor_y += 55.;
        } else {
            let bw = ((w - 15.) / 4.).floor();
            let bh = 24.;
            for (i, (id, label)) in presets.into_iter().enumerate() {
                let bx = x + i as f32 * (bw + 5.);
                let bhov = self.pointer.0 >= bx as i32
                    && self.pointer.0 < (bx + bw) as i32
                    && self.pointer.1 >= cursor_y as i32
                    && self.pointer.1 < (cursor_y + bh) as i32;
                c.rect(
                    bx,
                    cursor_y,
                    bw,
                    bh,
                    6.,
                    if bhov { 0x272c36 } else { 0x1e2229 },
                );
                c.outline(
                    bx + 0.5,
                    cursor_y + 0.5,
                    bw - 1.,
                    bh - 1.,
                    5.5,
                    if bhov { 0x3f4756 } else { 0x2b313b },
                );
                c.center(
                    label,
                    bx,
                    cursor_y + 5.5,
                    bw,
                    9.,
                    true,
                    if bhov { 0xffffff } else { 0xd1d8e0 },
                );
                hits.push(Hit {
                    x: bx as i32,
                    y: cursor_y as i32,
                    w: bw as i32,
                    h: bh as i32,
                    action: Action::SetTaskDeadlinePreset(id),
                });
            }
            cursor_y += 33.;
        }

        // Hour & Minute steppers
        let step_h = 28.;
        let colon_w = 12.;
        let sw = ((w - colon_w) / 2.).floor();
        let hour_str = dt.format("%H").to_string();
        let min_str = dt.format("%M").to_string();
        for (i, (value, dec, inc)) in [(&hour_str, -60, 60), (&min_str, -5, 5)]
            .into_iter()
            .enumerate()
        {
            let sx = x + i as f32 * (sw + colon_w);
            c.rect(sx, cursor_y, sw, step_h, 7., 0x14161a);
            c.outline(
                sx + 0.5,
                cursor_y + 0.5,
                sw - 1.,
                step_h - 1.,
                6.5,
                if has_due { 0x2d3540 } else { 0x23272f },
            );
            let btn_w = 22.;
            let lh = self.pointer.0 >= sx as i32
                && self.pointer.0 < (sx + btn_w) as i32
                && self.pointer.1 >= cursor_y as i32
                && self.pointer.1 < (cursor_y + step_h) as i32;
            let rh = self.pointer.0 >= (sx + sw - btn_w) as i32
                && self.pointer.0 < (sx + sw) as i32
                && self.pointer.1 >= cursor_y as i32
                && self.pointer.1 < (cursor_y + step_h) as i32;
            if lh {
                c.rect(
                    sx + 1.,
                    cursor_y + 1.,
                    btn_w - 1.,
                    step_h - 2.,
                    6.,
                    0x252b34,
                );
            }
            if rh {
                c.rect(
                    sx + sw - btn_w,
                    cursor_y + 1.,
                    btn_w - 1.,
                    step_h - 2.,
                    6.,
                    0x252b34,
                );
            }
            c.center(
                "−",
                sx,
                cursor_y + 6.5,
                btn_w,
                11.,
                true,
                if lh { 0xffffff } else { MUTED },
            );
            c.center(
                value,
                sx + btn_w,
                cursor_y + 7.,
                sw - btn_w * 2.,
                10.5,
                true,
                if has_due { INK } else { MUTED },
            );
            c.center(
                "+",
                sx + sw - btn_w,
                cursor_y + 6.5,
                btn_w,
                11.,
                true,
                if rh { 0xffffff } else { MUTED },
            );
            hits.push(Hit {
                x: sx as i32,
                y: cursor_y as i32,
                w: btn_w as i32,
                h: step_h as i32,
                action: Action::AdjustTaskDeadline(dec),
            });
            hits.push(Hit {
                x: (sx + sw - btn_w) as i32,
                y: cursor_y as i32,
                w: btn_w as i32,
                h: step_h as i32,
                action: Action::AdjustTaskDeadline(inc),
            });
        }
        c.center(":", x + sw, cursor_y + 6., colon_w, 11., true, MUTED);
        cursor_y += 35.;

        // Reminder lead time row
        let rem_h = 23.;
        let icon_pad = if show_header { 16. } else { 58. };
        if show_header {
            c.icon(
                "bell",
                x + 1.,
                cursor_y + 6.5,
                10.5,
                if has_due { render::TASK_ACCENT } else { MUTED },
            );
        } else {
            c.text(
                i18n::tr("Ingatkan"),
                x,
                cursor_y + 5.5,
                54.,
                9.5,
                false,
                MUTED,
            );
        }
        let rem_opts = [
            (0u32, i18n::tr("Pas")),
            (5u32, "5m"),
            (15u32, "15m"),
            (60u32, i18n::tr("1j")),
        ];
        let rem_gap = 3.;
        let rw = ((w - icon_pad - rem_gap * 3.) / 4.).floor();
        for (i, (mins, label)) in rem_opts.into_iter().enumerate() {
            let rx = x + icon_pad + i as f32 * (rw + rem_gap);
            let active = self.task_remind_minutes == mins;
            let rhov = self.pointer.0 >= rx as i32
                && self.pointer.0 < (rx + rw) as i32
                && self.pointer.1 >= cursor_y as i32
                && self.pointer.1 < (cursor_y + rem_h) as i32;
            c.rect(
                rx,
                cursor_y,
                rw,
                rem_h,
                6.,
                if active {
                    0x1e8e56
                } else if rhov {
                    0x272c36
                } else {
                    0x1e2229
                },
            );
            c.outline(
                rx + 0.5,
                cursor_y + 0.5,
                rw - 1.,
                rem_h - 1.,
                5.5,
                if active { 0x2effffff } else { 0x2b313b },
            );
            c.center(
                label,
                rx,
                cursor_y + 5.5,
                rw,
                8.5,
                active,
                if active {
                    0xffffff
                } else if rhov {
                    INK
                } else {
                    MUTED
                },
            );
            hits.push(Hit {
                x: rx as i32,
                y: cursor_y as i32,
                w: rw as i32,
                h: rem_h as i32,
                action: Action::SetTaskRemindMinutes(mins),
            });
        }

        // Footer
        let foot_div_y = y + h - 30.;
        c.rect(x, foot_div_y, w, 1., 0., 0x252a33);
        let footer_label = if let Some(at) = self.task_due {
            format_deadline_full(at, now_ts)
        } else {
            i18n::tr("Tanpa deadline").to_owned()
        };
        c.text(
            &footer_label,
            x,
            foot_div_y + 10.,
            (w - 64.).max(70.),
            9.5,
            has_due,
            if has_due { render::TASK_ACCENT } else { MUTED },
        );
        let done_w = 58.;
        let done_h = 23.;
        let done_x = x + w - done_w;
        let done_y = foot_div_y + 6.;
        let dhov = self.pointer.0 >= done_x as i32
            && self.pointer.0 < (done_x + done_w) as i32
            && self.pointer.1 >= done_y as i32
            && self.pointer.1 < (done_y + done_h) as i32;
        c.rect(
            done_x,
            done_y,
            done_w,
            done_h,
            7.,
            if dhov { 0x27a366 } else { 0x1e8e56 },
        );
        c.center(
            i18n::tr("Simpan"),
            done_x,
            done_y + 5.,
            done_w,
            9.5,
            true,
            0xffffff,
        );
        hits.push(Hit {
            x: done_x as i32,
            y: done_y as i32,
            w: done_w as i32,
            h: done_h as i32,
            action: Action::TaskDeadlineMenu,
        });
    }
}
