use crate::*;
use chrono::Datelike;

mod compact;
mod deadline;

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
