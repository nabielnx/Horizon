//! Focus timer page and its task list.
use super::*;

impl Window {
    pub(super) unsafe fn figma_focus(&mut self, c: &Canvas, state: &Shared) {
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

    pub(super) unsafe fn figma_focus_tasks(&mut self, c: &Canvas, state: &Shared, x: f32, w: f32) {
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
}
