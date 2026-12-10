use crate::*;
use chrono::Datelike;

fn format_deadline_short(at: i64, now_ts: i64) -> String {
    let Some(dt) = Local.timestamp_opt(at, 0).single() else {
        return String::new();
    };
    let Some(now) = Local.timestamp_opt(now_ts, 0).single() else {
        return dt.format("%H:%M").to_string();
    };
    let today = now.date_naive();
    let date = dt.date_naive();
    let hm = dt.format("%H:%M");
    if date == today {
        format!("{hm}")
    } else if date == today + chrono::Duration::days(1) {
        i18n::format!("Bsk {hm}", "Tmr {hm}")
    } else {
        let month = short_month(dt.month());
        format!("{:02} {month} {hm}", dt.day())
    }
}

fn format_deadline_full(at: i64, now_ts: i64) -> String {
    let Some(dt) = Local.timestamp_opt(at, 0).single() else {
        return String::new();
    };
    let Some(now) = Local.timestamp_opt(now_ts, 0).single() else {
        return dt.format("%d/%m %H:%M").to_string();
    };
    let today = now.date_naive();
    let date = dt.date_naive();
    let hm = dt.format("%H:%M");
    if date == today {
        i18n::format!("Hari ini, {hm}", "Today, {hm}")
    } else if date == today + chrono::Duration::days(1) {
        i18n::format!("Besok, {hm}", "Tomorrow, {hm}")
    } else {
        let month = short_month(dt.month());
        format!("{:02} {month}, {hm}", dt.day())
    }
}

fn format_deadline_pill(at: i64, now_ts: i64) -> String {
    let Some(dt) = Local.timestamp_opt(at, 0).single() else {
        return String::new();
    };
    let Some(now) = Local.timestamp_opt(now_ts, 0).single() else {
        return dt.format("%H:%M").to_string();
    };
    let today = now.date_naive();
    let date = dt.date_naive();
    if date == today {
        dt.format("%H:%M").to_string()
    } else if date == today + chrono::Duration::days(1) {
        i18n::tr("Besok").to_owned()
    } else {
        let month = short_month(dt.month());
        format!("{:02} {month}", dt.day())
    }
}

fn short_month(month: u32) -> &'static str {
    let id = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];
    let en = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let idx = month.saturating_sub(1).min(11) as usize;
    if i18n::english() { en[idx] } else { id[idx] }
}

impl Window {
    pub(super) unsafe fn draw_tasks(&mut self, c: &Canvas, state: &Shared) {
        unsafe {
            let width = state.data.settings.width;
            let (list, summary) = input::task_columns(width);
            let x = list.x as f32;
            let lw = list.width as f32;
            let ws_count = 1 + state.data.task_workspaces.len();
            let active_ws = if self.task_workspace < ws_count {
                self.task_workspace
            } else {
                0
            };
            let active_ws_label: &str = if active_ws == 0 {
                i18n::tr("Utama")
            } else {
                state.data.task_workspaces[active_ws - 1].as_str()
            };
            let visible_indices = state.data.workspace_task_indices(active_ws);
            let done = visible_indices
                .iter()
                .filter(|&&i| state.data.tasks[i].done)
                .count();
            let total = visible_indices.len();

            let title = i18n::tr("Tugas");
            let title_w = c.measure_text(title, 16., true).ceil().max(48.);
            c.text(title, x, 31., title_w + 6., 16., true, INK);
            let divider_x = x + title_w + 10.;
            surface::hairline_v(c, divider_x, 34., 14.);

            let add_ws_size = 26.;
            let add_ws_x = width as f32 - 18. - add_ws_size;
            let add_ws_y = 28.;
            let add_ws_b = (add_ws_x, add_ws_y, add_ws_size, add_ws_size);
            let add_ws_hover = self.figma_hover(add_ws_b);
            let add_ws_light = c.hover_amount(add_ws_b, add_ws_hover);
            let ws_editing_mode = matches!(
                self.task_composer,
                TaskComposer::NewWorkspace | TaskComposer::RenameWorkspace(_)
            );
            if ws_editing_mode {
                c.rect(
                    add_ws_x,
                    add_ws_y,
                    add_ws_size,
                    add_ws_size,
                    8.,
                    motion::mix(
                        surface::TASK_PRIMARY,
                        surface::TASK_PRIMARY_HOVER,
                        add_ws_light,
                    ),
                );
            } else if add_ws_light > 0.01 {
                let a = (add_ws_light * 255.).round().clamp(1., 255.) as u32;
                c.rect(
                    add_ws_x,
                    add_ws_y,
                    add_ws_size,
                    add_ws_size,
                    8.,
                    (a << 24) | surface::GHOST_HOVER_FILL,
                );
            }
            c.icon(
                if ws_editing_mode { "x" } else { "plus" },
                add_ws_x + 7.,
                add_ws_y + 7.,
                12.,
                if ws_editing_mode || add_ws_hover {
                    0xffffff
                } else {
                    surface::GHOST_INK
                },
            );
            self.hit(
                add_ws_x as i32,
                add_ws_y as i32,
                add_ws_size as i32,
                add_ws_size as i32,
                if ws_editing_mode {
                    Action::CancelTaskComposer
                } else {
                    Action::StartNewWorkspace
                },
            );

            let rail_left = divider_x + 10.;
            let base_rail_right = (add_ws_x - 6.).max(rail_left + 1.);
            let base_rail_w = base_rail_right - rail_left;
            let chip_h = 25.;
            let chip_y = 28.5;
            let chip_gap = 6.;

            let mut raw_specs: Vec<(usize, String, usize, f32, f32, f32, bool)> =
                Vec::with_capacity(ws_count);
            for ws_idx in 0..ws_count {
                let name = if ws_idx == 0 {
                    i18n::tr("Utama").to_owned()
                } else {
                    state.data.task_workspaces[ws_idx - 1].clone()
                };
                let key = state.data.workspace_key(ws_idx);
                let pending = state
                    .data
                    .tasks
                    .iter()
                    .filter(|t| t.workspace == key && !t.done)
                    .count();
                let is_active = ws_idx == active_ws;
                let can_delete = is_active && ws_idx > 0;
                let text_w = c.measure_text(&name, 10.5, is_active).ceil().min(96.);
                let badge_w = if pending > 0 {
                    c.measure_text(&pending.to_string(), 9., true).ceil() + 14.
                } else {
                    0.
                };
                let del_w = if can_delete { 32. } else { 0. };
                raw_specs.push((ws_idx, name, pending, text_w, badge_w, del_w, can_delete));
            }
            let raw_total_w: f32 = raw_specs
                .iter()
                .map(|s| 9. + s.3 + s.4 + s.5 + 9.)
                .sum::<f32>()
                + chip_gap * ws_count.saturating_sub(1) as f32;
            let nav_w = 22.;
            let nav_gap = 4.;
            let overflows = raw_total_w > base_rail_w + 0.5 && base_rail_w >= 80.;
            let next_x = add_ws_x - 6. - nav_w;
            let prev_x = next_x - nav_gap - nav_w;
            let rail_right = if overflows {
                (prev_x - 6.).max(rail_left + 1.)
            } else {
                base_rail_right
            };
            let rail_w = rail_right - rail_left;
            let max_chip_w = rail_w.max(44.);
            let chip_specs: Vec<(usize, String, usize, f32, f32, bool)> = raw_specs
                .into_iter()
                .map(
                    |(ws_idx, name, pending, text_w, badge_w, del_w, can_delete)| {
                        let chip_w = (9. + text_w + badge_w + del_w + 9.).min(max_chip_w);
                        let label_w = text_w.min((chip_w - 18. - badge_w - del_w).max(16.));
                        (ws_idx, name, pending, chip_w, label_w, can_delete)
                    },
                )
                .collect();
            let total_rail_w: f32 = chip_specs.iter().map(|s| s.3).sum::<f32>()
                + chip_gap * ws_count.saturating_sub(1) as f32;
            let max_ws_scroll = (total_rail_w - rail_w).max(0.);
            self.workspace_scroll_max = max_ws_scroll;
            self.workspace_rail = (
                rail_left as i32,
                chip_y as i32,
                rail_w as i32,
                chip_h as i32,
            );
            if self.workspace_reveal {
                let mut offset = 0.0f32;
                for &(ws_idx, _, _, chip_w, _, _) in &chip_specs {
                    if ws_idx == active_ws {
                        if offset < self.workspace_scroll {
                            self.workspace_scroll = offset;
                        } else if offset + chip_w > self.workspace_scroll + rail_w {
                            self.workspace_scroll = offset + chip_w - rail_w;
                        }
                        break;
                    }
                    offset += chip_w + chip_gap;
                }
                self.workspace_reveal = false;
            }
            let ws_scroll = self.workspace_scroll.clamp(0., max_ws_scroll);
            self.workspace_scroll = ws_scroll;

            if overflows {
                let can_prev = ws_scroll > 0.5;
                let can_next = ws_scroll < max_ws_scroll - 0.5;
                for (bx, dir, enabled, icon) in [
                    (prev_x, -1, can_prev, "chevron-left"),
                    (next_x, 1, can_next, "chevron-right"),
                ] {
                    let bhov = enabled
                        && self.pointer.0 >= bx as i32
                        && self.pointer.0 < (bx + nav_w) as i32
                        && self.pointer.1 >= add_ws_y as i32
                        && self.pointer.1 < (add_ws_y + add_ws_size) as i32;
                    let blight = c.hover_amount((bx, add_ws_y, nav_w, add_ws_size), bhov);
                    if enabled && blight > 0.01 {
                        let a = (blight * 255.).round().clamp(1., 255.) as u32;
                        c.rect(
                            bx,
                            add_ws_y,
                            nav_w,
                            add_ws_size,
                            7.,
                            (a << 24) | surface::TONAL_HOVER,
                        );
                    }
                    c.icon(
                        icon,
                        bx + 6.,
                        add_ws_y + 8.,
                        10.,
                        if !enabled {
                            0x4b5360
                        } else if bhov {
                            0xffffff
                        } else {
                            surface::GHOST_INK
                        },
                    );
                    self.hit(
                        bx as i32,
                        add_ws_y as i32,
                        nav_w as i32,
                        add_ws_size as i32,
                        Action::ScrollTaskWorkspaces(dir),
                    );
                }
            }

            c.push_design_clip((rail_left, 26., rail_w, 30.));
            let mut cursor_x = rail_left - ws_scroll;
            for (ws_idx, name, pending, chip_w, label_w, can_delete) in chip_specs {
                let chip_x = cursor_x;
                cursor_x += chip_w + chip_gap;
                if chip_x + chip_w <= rail_left || chip_x >= rail_right {
                    continue;
                }
                let is_active = ws_idx == active_ws;
                let vis_left = chip_x.max(rail_left);
                let vis_right = (chip_x + chip_w).min(rail_right);
                let chip_hover = self.pointer.0 >= vis_left as i32
                    && self.pointer.0 < vis_right as i32
                    && self.pointer.1 >= chip_y as i32
                    && self.pointer.1 < (chip_y + chip_h) as i32;
                let chip_light =
                    c.hover_amount((chip_x, chip_y, chip_w, chip_h), chip_hover && !is_active);
                if is_active {
                    let fill = motion::mix(
                        surface::TASK_PRIMARY,
                        surface::TASK_PRIMARY_HOVER,
                        if chip_hover { 0.4 } else { 0. },
                    );
                    c.rect(chip_x, chip_y, chip_w, chip_h, 8., fill);
                } else if chip_light > 0.01 {
                    let a = (chip_light * 255.).round().clamp(1., 255.) as u32;
                    c.rect(
                        chip_x,
                        chip_y,
                        chip_w,
                        chip_h,
                        8.,
                        (a << 24) | surface::GHOST_HOVER_FILL,
                    );
                }
                c.text(
                    &name,
                    chip_x + 9.,
                    chip_y + 5.5,
                    label_w + 2.,
                    10.5,
                    is_active,
                    if is_active {
                        0xffffff
                    } else {
                        motion::mix(surface::GHOST_INK, INK, chip_light)
                    },
                );
                let mut tail_x = chip_x + 9. + label_w;
                if pending > 0 {
                    let count_str = pending.to_string();
                    let bw = c.measure_text(&count_str, 9., true).ceil() + 9.;
                    let bx = tail_x + 5.;
                    let by = chip_y + 5.;
                    if is_active {
                        c.rect(bx, by, bw, 15., 7.5, 0x3d000000);
                    }
                    c.center(
                        &count_str,
                        bx,
                        by + 1.5,
                        bw,
                        9.,
                        true,
                        if is_active { 0xe9fff3 } else { MUTED },
                    );
                    tail_x = bx + bw;
                }
                if can_delete {
                    let edit_x = (tail_x + 3.).min(chip_x + chip_w - 34.);
                    let del_x = (edit_x + 16.).min(chip_x + chip_w - 18.);
                    let edit_hit_l = edit_x.max(rail_left);
                    let edit_hit_r = del_x.min(rail_right);
                    let del_hit_l = del_x.max(rail_left);
                    let del_hit_r = (chip_x + chip_w).min(rail_right);
                    let edit_hover = self.pointer.0 >= edit_hit_l as i32
                        && self.pointer.0 < edit_hit_r as i32
                        && self.pointer.1 >= chip_y as i32
                        && self.pointer.1 < (chip_y + chip_h) as i32;
                    let del_hover = self.pointer.0 >= del_hit_l as i32
                        && self.pointer.0 < del_hit_r as i32
                        && self.pointer.1 >= chip_y as i32
                        && self.pointer.1 < (chip_y + chip_h) as i32;
                    c.icon(
                        "pencil",
                        edit_x + 2.5,
                        chip_y + 7.5,
                        10.,
                        if edit_hover || self.task_composer == TaskComposer::RenameWorkspace(ws_idx)
                        {
                            0xffffff
                        } else {
                            0xd1fae5
                        },
                    );
                    c.icon(
                        "x",
                        del_x + 3.,
                        chip_y + 7.5,
                        10.,
                        if del_hover { 0xffffff } else { 0xd1fae5 },
                    );
                    if edit_hit_r > edit_hit_l {
                        self.hit(
                            edit_hit_l as i32,
                            chip_y as i32,
                            (edit_hit_r - edit_hit_l) as i32,
                            chip_h as i32,
                            Action::StartRenameWorkspace(ws_idx),
                        );
                    }
                    if del_hit_r > del_hit_l {
                        self.hit(
                            del_hit_l as i32,
                            chip_y as i32,
                            (del_hit_r - del_hit_l) as i32,
                            chip_h as i32,
                            Action::DeleteTaskWorkspace(ws_idx),
                        );
                    }
                    let sel_r = edit_hit_l.min(vis_right);
                    if sel_r > vis_left {
                        self.hit(
                            vis_left as i32,
                            chip_y as i32,
                            (sel_r - vis_left) as i32,
                            chip_h as i32,
                            Action::SelectTaskWorkspace(ws_idx),
                        );
                    }
                } else if vis_right > vis_left {
                    self.hit(
                        vis_left as i32,
                        chip_y as i32,
                        (vis_right - vis_left) as i32,
                        chip_h as i32,
                        Action::SelectTaskWorkspace(ws_idx),
                    );
                }
            }
            c.pop_design_clip();

            if total == 0 {
                let empty_msg = if active_ws == 0 {
                    i18n::tr("Belum ada tugas").to_owned()
                } else {
                    i18n::format!("Belum ada tugas di {}", "No tasks in {}", active_ws_label)
                };
                c.center(&empty_msg, x + 8., 133., lw - 16., 11., false, MUTED);
            }
            let now_ts = Local::now().timestamp();
            for (row, &index) in visible_indices
                .iter()
                .skip(self.list_offset)
                .take(4)
                .enumerate()
            {
                let task = &state.data.tasks[index];
                let y = 64. + row as f32 * 40.;
                if row > 0 {
                    surface::hairline_h(c, x + 4., y - 2., lw - 8.);
                }
                let is_editing_row = self.task_composer == TaskComposer::EditTask(index);
                let hover = self.pointer.0 >= list.x
                    && self.pointer.0 < list.x + list.width
                    && self.pointer.1 >= y as i32
                    && self.pointer.1 < y as i32 + 36;
                let light = c.hover_amount((x, y, lw, 36.), hover);
                if is_editing_row {
                    c.rect(x, y, lw, 36., 9., 0x13241c);
                    c.rect(x + 3., y + 8., 2.5, 20., 1.25, render::TASK_ACCENT);
                } else if light > 0.01 {
                    let a = (light * 255.).round().clamp(1., 255.) as u32;
                    c.rect(x, y, lw, 36., 9., (a << 24) | surface::TONAL);
                }
                let check_x = x + 11.;
                let completion =
                    c.animate_value((x, y, lw, 36.), 3, f32::from(task.done), motion::STATE);
                c.outline(check_x, y + 9.5, 17., 17., 8.5, 0x69727f);
                if completion > 0.001 {
                    let size = 17. * completion;
                    let inset = (17. - size) / 2.;
                    c.ellipse(
                        check_x + inset,
                        y + 9.5 + inset,
                        size,
                        size,
                        render::TASK_ACCENT,
                    );
                    let reveal = ((completion - 0.45) / 0.55).clamp(0., 1.);
                    let first = (reveal / 0.35).min(1.);
                    if reveal > 0.001 {
                        c.line(
                            (check_x + 4.5, y + 18.),
                            (check_x + 4.5 + 3. * first, y + 18. + 3. * first),
                            2.5,
                            0xffffff,
                        );
                    }
                    if reveal > 0.35 {
                        let last = (reveal - 0.35) / 0.65;
                        c.line(
                            (check_x + 7.5, y + 21.),
                            (check_x + 7.5 + 5. * last, y + 21. - 6. * last),
                            2.5,
                            0xffffff,
                        );
                    }
                }
                let remove_x = list.x + list.width - 26;
                let edit_x = remove_x - 24;
                let dot_x = edit_x as f32 - 15.;
                self.hit(
                    list.x,
                    y as i32,
                    (edit_x - list.x).max(20),
                    36,
                    Action::ToggleTask(index),
                );
                let due_display = task.due.filter(|_| list.width >= 230).map(|at| {
                    let label = format_deadline_short(at, now_ts);
                    let has_bell = task.remind_minutes.is_some() && !task.done;
                    let color = if task.done {
                        0x7e8794
                    } else if at <= now_ts {
                        0xe0858c
                    } else if at - now_ts <= 3600 {
                        0xe6a756
                    } else {
                        0x9aa4b1
                    };
                    let label_w = c.measure_text(&label, 9.5, false).ceil();
                    let total_w = label_w + if has_bell { 13. } else { 0. };
                    (label, label_w, total_w, has_bell, color)
                });
                let text_x = x + 38.;
                let right_limit = if let Some((_, _, total_w, _, _)) = &due_display {
                    dot_x - 8. - *total_w - 6.
                } else {
                    dot_x - 8.
                };
                let text_w = (right_limit - text_x).max(32.);
                c.text(
                    &task.text,
                    text_x,
                    y + 9.,
                    text_w,
                    11.5,
                    !task.done,
                    motion::mix(0xf1f3f7, 0x98a1ae, completion),
                );
                if completion > 0.001 {
                    c.line(
                        (text_x, y + 18.),
                        (
                            text_x
                                + c.measure_text(&task.text, 11.5, false).min(text_w) * completion,
                            y + 18.,
                        ),
                        1.,
                        0x7e8794,
                    );
                }
                if let Some((label, label_w, total_w, has_bell, color)) = due_display {
                    let due_x = dot_x - 8. - total_w;
                    if has_bell {
                        c.icon("bell", due_x, y + 13., 9.5, color);
                        c.text(
                            &label,
                            due_x + 12.,
                            y + 11.,
                            label_w + 4.,
                            9.5,
                            false,
                            color,
                        );
                    } else {
                        c.text(&label, due_x, y + 11., label_w + 4., 9.5, false, color);
                    }
                }
                let (_, ink) = task_priority(task.priority);
                c.ellipse(dot_x + 2., y + 14.5, 7., 7., ink);

                let edit_hover = hover && self.pointer.0 >= edit_x && self.pointer.0 < remove_x;
                let edit_light = c.hover_amount((edit_x as f32, y + 4., 22., 28.), edit_hover);
                if is_editing_row {
                    c.rect(edit_x as f32, y + 4., 22., 28., 6., surface::TASK_PRIMARY);
                } else if edit_light > 0.01 {
                    let a = (edit_light * 255.).round().clamp(1., 255.) as u32;
                    c.rect(
                        edit_x as f32,
                        y + 4.,
                        22.,
                        28.,
                        6.,
                        (a << 24) | surface::TONAL_ACTIVE,
                    );
                }
                c.icon(
                    if is_editing_row { "x" } else { "pencil" },
                    edit_x as f32 + 5.5,
                    y + 12.5,
                    11.,
                    if is_editing_row || edit_hover {
                        0xffffff
                    } else {
                        MUTED
                    },
                );
                self.hit(
                    edit_x,
                    y as i32,
                    24,
                    36,
                    if is_editing_row {
                        Action::CancelTaskComposer
                    } else {
                        Action::EditTask(index)
                    },
                );

                let delete_hover = hover && self.pointer.0 >= remove_x;
                let delete_light =
                    c.hover_amount((remove_x as f32, y + 4., 23., 28.), delete_hover);
                if delete_light > 0.01 {
                    let a = (delete_light * 255.).round().clamp(1., 255.) as u32;
                    c.rect(
                        remove_x as f32,
                        y + 4.,
                        23.,
                        28.,
                        6.,
                        (a << 24) | surface::DANGER_HOVER_FILL,
                    );
                }
                c.icon(
                    "x",
                    remove_x as f32 + 6.,
                    y + 12.5,
                    11.,
                    if delete_hover {
                        surface::DANGER_INK
                    } else {
                        MUTED
                    },
                );
                self.hit(remove_x, y as i32, 26, 36, Action::DeleteTask(index));
            }
            self.draw_task_progress(c, summary, active_ws_label, done, total);
            let field = input::task_bounds(width);
            let pill = input::priority_pill(width);
            let input_focused = !self.input.is_invalid()
                && windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == self.input;
            let composer_accent = self.task_composer != TaskComposer::Add;
            let bar_w = (pill.x + pill.width - field.x) as f32;
            c.rect(
                field.x as f32,
                field.y as f32,
                bar_w,
                field.height as f32,
                10.,
                input::TASK_FIELD,
            );
            if composer_accent {
                c.outline(
                    field.x as f32,
                    field.y as f32,
                    bar_w,
                    field.height as f32,
                    10.,
                    surface::TASK_PRIMARY,
                );
            } else if input_focused {
                c.outline(
                    field.x as f32,
                    field.y as f32,
                    bar_w,
                    field.height as f32,
                    10.,
                    0x364152,
                );
            }
            if !ws_editing_mode {
                let has_due = self.task_due.is_some();
                let dbtn = input::task_deadline_button(width, has_due);
                let dhover = dbtn.contains(self.pointer.0, self.pointer.1);
                let dlight = c.hover_amount(
                    (
                        dbtn.x as f32,
                        dbtn.y as f32,
                        dbtn.width as f32,
                        dbtn.height as f32,
                    ),
                    dhover,
                );
                if self.deadline_open || has_due {
                    c.rect(
                        dbtn.x as f32,
                        dbtn.y as f32,
                        dbtn.width as f32,
                        dbtn.height as f32,
                        7.,
                        motion::mix(0x163325, 0x1e4734, dlight),
                    );
                } else if dlight > 0.01 {
                    let a = (dlight * 255.).round().clamp(1., 255.) as u32;
                    c.rect(
                        dbtn.x as f32,
                        dbtn.y as f32,
                        dbtn.width as f32,
                        dbtn.height as f32,
                        7.,
                        (a << 24) | surface::TONAL_ACTIVE,
                    );
                }
                let dink = if self.deadline_open || has_due {
                    render::TASK_ACCENT
                } else if dhover {
                    INK
                } else {
                    surface::GHOST_INK
                };
                if let Some(at) = self.task_due
                    && dbtn.width >= 60
                {
                    c.icon("clock", dbtn.x as f32 + 6., dbtn.y as f32 + 8., 12., dink);
                    let short = format_deadline_pill(at, now_ts);
                    c.text(
                        &short,
                        dbtn.x as f32 + 21.,
                        dbtn.y as f32 + 7.5,
                        (dbtn.width - 25) as f32,
                        9.5,
                        true,
                        0xe9fff3,
                    );
                } else {
                    c.icon(
                        "clock",
                        dbtn.x as f32 + (dbtn.width as f32 - 13.) / 2.,
                        dbtn.y as f32 + 7.5,
                        13.,
                        dink,
                    );
                }
                self.hit(
                    dbtn.x,
                    dbtn.y,
                    dbtn.width,
                    dbtn.height,
                    Action::TaskDeadlineMenu,
                );
            }
            let hover = pill.contains(self.pointer.0, self.pointer.1);
            let py = pill.y as f32;
            let light = c.hover_amount((pill.x as f32, py, pill.width as f32, 38.), hover);
            surface::hairline_v(c, pill.x as f32 - 2., py + 9., 20.);
            if ws_editing_mode {
                if light > 0.01 {
                    let a = (light * 255.).round().clamp(1., 255.) as u32;
                    c.rect(
                        pill.x as f32 + 2.,
                        py + 4.,
                        pill.width as f32 - 6.,
                        30.,
                        7.,
                        (a << 24) | surface::TONAL_ACTIVE,
                    );
                }
                c.center(
                    i18n::tr("Batal"),
                    pill.x as f32,
                    py + 12.,
                    pill.width as f32,
                    if pill.width < 60 { 9.5 } else { 10.5 },
                    true,
                    if hover { INK } else { surface::GHOST_INK },
                );
                self.hit(
                    pill.x,
                    pill.y,
                    pill.width,
                    pill.height,
                    Action::CancelTaskComposer,
                );
            } else {
                let (label, ink) = task_priority(self.task_priority);
                let pill_active = if self.priority_open { 1. } else { light };
                if pill_active > 0.01 {
                    let a = (pill_active * 255.).round().clamp(1., 255.) as u32;
                    c.rect(
                        pill.x as f32 + 2.,
                        py + 4.,
                        pill.width as f32 - 6.,
                        30.,
                        7.,
                        (a << 24) | surface::TONAL_HOVER,
                    );
                }
                c.ellipse(pill.x as f32 + 8., py + 17., 4., 4., ink);
                if pill.width >= 64 {
                    c.text(
                        label,
                        pill.x as f32 + 17.,
                        py + 12.,
                        (pill.width - 37) as f32,
                        priority_label_size(c, pill.width),
                        false,
                        INK,
                    );
                }
                c.icon(
                    "chevron-up",
                    (pill.x + pill.width - 16) as f32,
                    py + 15.,
                    8.,
                    surface::GHOST_INK,
                );
                self.hit(
                    pill.x,
                    pill.y,
                    pill.width,
                    pill.height,
                    Action::TaskPriorityMenu,
                );
            }
            let add_x = width - 56;
            let hover = self.pointer.0 >= add_x
                && self.pointer.0 < add_x + 38
                && (pill.y..pill.y + pill.height).contains(&self.pointer.1);
            let add_y = pill.y as f32;
            let add_light = c.hover_amount((add_x as f32, add_y, 38., 38.), hover);
            c.rect(
                add_x as f32,
                add_y,
                38.,
                38.,
                10.,
                motion::mix(
                    surface::TASK_PRIMARY,
                    surface::TASK_PRIMARY_HOVER,
                    add_light,
                ),
            );
            c.icon(
                if composer_accent { "check" } else { "plus" },
                add_x as f32 + 10.,
                add_y + 10.,
                18.,
                0xffffff,
            );
            self.hit(add_x, pill.y, 38, 38, Action::AddTask);
            let menu = input::priority_popup(width);
            let reveal = c.animate_value(
                (
                    menu.x as f32,
                    menu.y as f32,
                    menu.width as f32,
                    menu.height as f32,
                ),
                8,
                f32::from(self.priority_open && !ws_editing_mode),
                motion::STATE,
            );
            if self.priority_open && !ws_editing_mode {
                c.clip_scroll(
                    menu.x as f32 - 2.,
                    (menu.y + menu.height) as f32 - menu.height as f32 * reveal,
                    menu.width as f32 + 4.,
                    menu.height as f32 * reveal + 4.,
                    0.,
                );
                c.rect(
                    menu.x as f32,
                    menu.y as f32 + 3.,
                    menu.width as f32,
                    menu.height as f32,
                    11.,
                    0x70000000,
                );
                c.rect(
                    menu.x as f32,
                    menu.y as f32,
                    menu.width as f32,
                    menu.height as f32,
                    11.,
                    0x181a1e,
                );
                c.outline(
                    menu.x as f32,
                    menu.y as f32,
                    menu.width as f32,
                    menu.height as f32,
                    11.,
                    0x2d323b,
                );
                for (i, p) in [1, 0, 2].into_iter().enumerate() {
                    let (label, ink) = task_priority(p);
                    let yy = menu.y + 5 + i as i32 * 32;
                    let hover = (menu.x..menu.x + menu.width).contains(&self.pointer.0)
                        && (yy..yy + 32).contains(&self.pointer.1);
                    let bounds = (menu.x as f32 + 5., yy as f32, menu.width as f32 - 10., 32.);
                    let light = c.hover_amount(bounds, hover);
                    let selection = c.animate_value(
                        bounds,
                        2,
                        f32::from(self.task_priority == p),
                        motion::STATE,
                    );
                    if selection.max(light) > 0.001 {
                        c.rect(
                            menu.x as f32 + 5.,
                            yy as f32,
                            menu.width as f32 - 10.,
                            32.,
                            6.,
                            motion::mix(0x202022, 0x393d45, selection.max(light)),
                        );
                    }
                    c.ellipse(menu.x as f32 + 13., yy as f32 + 12.5, 7., 7., ink);
                    c.text(
                        label,
                        menu.x as f32 + 29.,
                        yy as f32 + 9.,
                        66.,
                        10.5,
                        true,
                        0xdce9e1,
                    );
                    if self.task_priority == p {
                        c.icon(
                            "check",
                            (menu.x + menu.width - 25) as f32,
                            yy as f32 + 10.,
                            12.,
                            render::TASK_ACCENT,
                        );
                    }
                    self.hits.insert(
                        i,
                        Hit {
                            x: menu.x + 5,
                            y: yy,
                            w: menu.width - 10,
                            h: 32,
                            action: Action::SetTaskPriority(p),
                        },
                    );
                }
                c.end_clip();
            }
            if self.deadline_open && !ws_editing_mode {
                self.draw_deadline_popup(c, width, now_ts);
            }
        }
    }

    unsafe fn draw_deadline_popup(&mut self, c: &Canvas, width: i32, now_ts: i64) {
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

    unsafe fn draw_deadline_calendar(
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
    unsafe fn draw_deadline_controls(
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

    unsafe fn draw_task_progress(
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

    pub(super) unsafe fn draw_compact_player(&mut self, c: &Canvas, state: &Shared) {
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

fn task_priority(priority: u8) -> (&'static str, u32) {
    match priority {
        1 => (i18n::tr("Penting"), 0xe0858c),
        2 => (i18n::tr("Ringan"), 0x75d6a0),
        _ => (i18n::tr("Sedang"), 0xe5a95c),
    }
}

pub(super) unsafe fn priority_label_size(c: &Canvas, width: i32) -> f32 {
    let measured = [i18n::tr("Penting"), i18n::tr("Sedang"), i18n::tr("Ringan")]
        .iter()
        .map(|text| c.measure_text(text, 9.5, false))
        .fold(0_f32, f32::max);
    9.5 * (((width - 38) as f32) / measured).min(1.)
}
