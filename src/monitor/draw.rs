//! System monitor panel drawing.

use super::*;

impl Window {
    pub(crate) unsafe fn draw_monitor(&mut self, c: &Canvas, settings: &Settings) {
        let x = 70.;
        let w = settings.width as f32 - x - 18.;
        c.design_text("Monitor", (x, 21., 86., 26.), (18., 700, 0), INK);

        let mut header_parts = Vec::new();
        if let Some(mem) = self.monitor.memory {
            header_parts.push(i18n::format!(
                "{} proses",
                "{} processes",
                mem.process_count
            ));
        }
        if let Some(disk) = self.monitor.disk {
            header_parts.push(i18n::format!(
                "{}: {} bebas",
                "{}: {} free",
                disk.drive,
                format_gib(disk.free_bytes)
            ));
        }
        if !header_parts.is_empty() {
            let summary = header_parts.join(" · ");
            c.design_text(
                &summary,
                (x + 86., 27., (w - 216.).max(1.), 16.),
                (9.5, 500, 0),
                MUTED,
            );
        }

        let toggle = (x + w - 122., 24., 122., 25.);
        let enabled = settings.monitor_in_compact;
        let toggle_hover = c.hover_amount(toggle, self.figma_hover(toggle));
        if toggle_hover > 0.01 {
            let a = (toggle_hover * 255.).round().clamp(1., 255.) as u32;
            c.rect(
                toggle.0,
                toggle.1,
                toggle.2,
                toggle.3,
                8.,
                (a << 24) | surface::GHOST_HOVER_FILL,
            );
        }
        c.design_text(
            i18n::tr("Tampil saat idle"),
            (toggle.0 + 7., toggle.1 + 5.5, 84., 15.),
            (9.5, 600, 0),
            if enabled {
                INK
            } else {
                motion::mix(surface::GHOST_INK, INK, toggle_hover)
            },
        );
        let switch_x = toggle.0 + 95.;
        let switch_y = toggle.1 + 6.5;
        c.rect(
            switch_x,
            switch_y,
            21.,
            12.,
            6.,
            if enabled { CPU_COLOR } else { 0x3b4352 },
        );
        let knob = c.animate_value(toggle, 2, f32::from(enabled), motion::STATE);
        c.ellipse(
            switch_x + 2. + 9. * knob,
            switch_y + 2.,
            8.,
            8.,
            if enabled { 0x0e221a } else { INK },
        );
        self.figma_hit(toggle, Action::ToggleMonitorCompact);

        let card_w = (w - 24.) / 4.;
        let usage = self.monitor.usage();
        let hero_size = if card_w >= 116. {
            19.5
        } else if card_w >= 86. {
            15.5
        } else {
            12.
        };
        let show_top_right = card_w >= 96.;
        let show_sub_right = card_w >= 118.;
        for (index, value) in usage.into_iter().enumerate() {
            let cx = x + index as f32 * (card_w + 8.);
            let accent = metric_color(value, COLORS[index]);
            c.rect(cx, 56., card_w, 86., 10., surface::TONAL);
            c.design_text(
                METRICS[index],
                (cx + 10., 63., 34., 14.),
                (9.5, 700, 0),
                accent,
            );
            let top_right = if !show_top_right {
                String::new()
            } else {
                match index {
                    0 if self.monitor.logical_cores > 0 => {
                        format!("{}T", self.monitor.logical_cores)
                    }
                    1 => self.monitor.memory.map_or_else(String::new, |m| {
                        format!(
                            "{}/{}",
                            format_gib(m.used_bytes).trim_end_matches(" GB"),
                            format_gib(m.total_bytes)
                        )
                    }),
                    2 => self.monitor.vram_bytes.map_or_else(String::new, |v| {
                        if card_w >= 132. {
                            format!("{} VRAM", format_bytes_compact(v))
                        } else {
                            format_bytes_compact(v)
                        }
                    }),
                    _ => String::new(),
                }
            };
            if !top_right.is_empty() {
                c.design_text(
                    &top_right,
                    (cx + 38., 63.5, (card_w - 48.).max(1.), 13.),
                    (8., 600, 4),
                    0x9da8b5,
                );
            }

            c.design_text(
                &percent(value),
                (cx + 10., 77., (card_w - 20.).min(68.), 26.),
                (hero_size, 700, 0),
                if value.is_some() { INK } else { MUTED },
            );
            let sub_right = if !show_sub_right {
                String::new()
            } else {
                match index {
                    0 | 2 => self.monitor.peak(index).map_or_else(String::new, |p| {
                        i18n::format!("maks {p:.0}%", "peak {p:.0}%")
                    }),
                    1 => self.monitor.memory.map_or_else(String::new, |m| {
                        i18n::format!("{} bebas", "{} free", format_gib(m.available_bytes))
                    }),
                    _ => String::new(),
                }
            };
            if !sub_right.is_empty() {
                c.design_text(
                    &sub_right,
                    (cx + 56., 87., (card_w - 66.).max(1.), 13.),
                    (8., 500, 4),
                    MUTED,
                );
            }

            let graph_x = cx + 10.;
            let graph_w = (card_w - 20.).max(1.);
            let graph_bottom = 133.;
            let graph_h = 24.;
            c.line(
                (graph_x, graph_bottom - graph_h * 0.5),
                (graph_x + graph_w, graph_bottom - graph_h * 0.5),
                1.,
                0x1d222c,
            );
            c.line(
                (graph_x, graph_bottom),
                (graph_x + graph_w, graph_bottom),
                1.,
                0x2c3442,
            );
            let mut previous = None;
            let start = HISTORY - self.monitor.history.len();
            for (sample, point) in self.monitor.history.iter().enumerate() {
                let next = point[index].map(|v| {
                    (
                        graph_x + (start + sample) as f32 * graph_w / (HISTORY - 1) as f32,
                        graph_bottom - (v / 100.).clamp(0., 1.) * graph_h,
                    )
                });
                if let (Some(from), Some(to)) = (previous, next) {
                    c.line(from, to, 1.6, accent);
                }
                previous = next;
            }
            if let Some((px, py)) = previous {
                c.ellipse(px - 2., py - 2., 4., 4., accent);
            }
        }

        let net_x = x + 3. * (card_w + 8.);
        let net = self.monitor.network();
        c.rect(net_x, 56., card_w, 86., 10., surface::TONAL);
        c.design_text(
            "NET",
            (net_x + 10., 63., 34., 14.),
            (9.5, 700, 0),
            NET_COLOR,
        );
        if show_top_right {
            let up_label = net.map_or_else(
                || "↑ —".into(),
                |sample| format!("↑ {}", format_speed(sample.up_bps)),
            );
            c.design_text(
                &up_label,
                (net_x + 36., 63.5, (card_w - 46.).max(1.), 13.),
                (8., 600, 4),
                0x9da8b5,
            );
        }
        let (down_val, down_unit) = format_speed_parts(net.map(|sample| sample.down_bps));
        let net_hero_size = if card_w >= 116. {
            18.
        } else if card_w >= 86. {
            14.5
        } else {
            11.5
        };
        let inner_w = (card_w - 20.).max(1.);
        let arrow_w = if card_w >= 96. { 11. } else { 0. };
        if arrow_w > 0. {
            c.design_text(
                "↓",
                (net_x + 10., 82.5, arrow_w, 16.),
                (11., 700, 0),
                if net.is_some() { NET_COLOR } else { MUTED },
            );
        }
        let num_style = (net_hero_size, 700, 0);
        let num_w = c
            .design_measure(&down_val, (inner_w - arrow_w).max(1.), num_style)
            .0
            .min((inner_w - arrow_w).max(1.));
        c.design_text(
            &down_val,
            (net_x + 10. + arrow_w, 77.5, num_w + 2., 25.),
            num_style,
            if net.is_some() { INK } else { MUTED },
        );
        if !down_unit.is_empty() && card_w >= 86. {
            let unit_x = net_x + 10. + arrow_w + num_w + 3.;
            let unit_w = (net_x + card_w - 10. - unit_x).max(1.);
            c.design_text(
                down_unit,
                (unit_x, 85.5, unit_w, 14.),
                (9., 600, 0),
                0x9da8b5,
            );
        }
        let graph_x = net_x + 10.;
        let graph_w = (card_w - 20.).max(1.);
        let graph_bottom = 133.;
        let graph_h = 24.;
        c.line(
            (graph_x, graph_bottom - graph_h * 0.5),
            (graph_x + graph_w, graph_bottom - graph_h * 0.5),
            1.,
            0x1d222c,
        );
        c.line(
            (graph_x, graph_bottom),
            (graph_x + graph_w, graph_bottom),
            1.,
            0x2c3442,
        );
        let scale_bps = self.monitor.peak_network_bps().max(64. * KIB);
        let mut previous = None;
        let start = HISTORY - self.monitor.net_history.len();
        for (sample, point) in self.monitor.net_history.iter().enumerate() {
            let next = point.map(|v| {
                let frac = (v.total_bps() / scale_bps).clamp(0., 1.) as f32;
                (
                    graph_x + (start + sample) as f32 * graph_w / (HISTORY - 1) as f32,
                    graph_bottom - frac * graph_h,
                )
            });
            if let (Some(from), Some(to)) = (previous, next) {
                c.line(from, to, 1.6, NET_COLOR);
            }
            previous = next;
        }
        if let Some((px, py)) = previous {
            c.ellipse(px - 2., py - 2., 4., 4., NET_COLOR);
        }

        let sys_w = (w * 0.36).clamp(112., 190.).round();
        let split_gap = if w < 380. { 12. } else { 20. };
        let proc_w = w - sys_w - split_gap;
        let lower_y = 156.;
        let lower_h = 108.;
        surface::hairline_h(c, x, lower_y - 6., w);

        let tm_w = if proc_w < 170. { 68. } else { 86. };
        let tm_label = if proc_w < 170. {
            "Task Mgr"
        } else {
            "Task Manager"
        };
        let proc_title = if proc_w < 210. {
            i18n::tr("Aplikasi")
        } else {
            i18n::tr("Aplikasi terbesar (RAM)")
        };
        c.design_text(
            proc_title,
            (x, lower_y + 4., (proc_w - tm_w - 6.).max(24.), 16.),
            (11., 700, 0),
            INK,
        );
        let task_manager = (x + proc_w - tm_w, lower_y + 1., tm_w, 22.);
        surface::ghost_button(
            self,
            c,
            task_manager,
            6.,
            tm_label,
            9.5,
            CPU_COLOR,
            0xffffff,
            surface::GHOST_HOVER_FILL,
            Action::OpenTaskManager,
        );

        if self.monitor.notice {
            c.design_text(
                i18n::tr("Task Manager gagal dibuka"),
                (x, lower_y + 34., proc_w, 18.),
                (10.5, 600, 0),
                0xe0858c,
            );
        } else if !self.monitor.processes_loaded {
            c.design_text(
                i18n::tr("Memindai proses aktif..."),
                (x, lower_y + 34., proc_w, 18.),
                (10., 500, 0),
                MUTED,
            );
        } else if self.monitor.processes.is_empty() {
            c.design_text(
                i18n::tr("Tidak ada proses terbaca"),
                (x, lower_y + 34., proc_w, 18.),
                (10., 500, 0),
                MUTED,
            );
        } else {
            let max_bytes = self
                .monitor
                .processes
                .first()
                .map_or(1, |group| group.bytes.max(1));
            let show_bar = proc_w >= 260.;
            let bar_w = 42.;
            let size_w = 56.;
            let name_w = proc_w - size_w - if show_bar { bar_w + 14. } else { 8. };
            for (index, group) in self.monitor.processes.iter().enumerate() {
                let ry = lower_y + 32. + index as f32 * 18.;
                let label = if group.count > 1 {
                    format!("{} ({})", group.name, group.count)
                } else {
                    group.name.clone()
                };
                c.design_text(&label, (x, ry, name_w, 15.), (10., 500, 0), INK);
                if show_bar {
                    let bar_x = x + proc_w - size_w - 8. - bar_w;
                    let fill_w =
                        (bar_w * (group.bytes as f32 / max_bytes as f32).clamp(0., 1.)).max(3.);
                    c.rect(bar_x, ry + 6., bar_w, 3., 1.5, TRACK_COLOR);
                    c.rect(bar_x, ry + 6., fill_w, 3., 1.5, COLORS[1]);
                }
                c.design_text(
                    &format_bytes_compact(group.bytes),
                    (x + proc_w - size_w, ry, size_w, 15.),
                    (9.5, 600, 4),
                    0xc4cde8,
                );
            }
        }

        let sys_x = x + proc_w + split_gap;
        surface::hairline_v(c, x + proc_w + split_gap * 0.5, lower_y + 2., lower_h - 6.);
        c.design_text(
            i18n::tr("Sistem"),
            (sys_x, lower_y + 4., sys_w, 16.),
            (11., 700, 0),
            INK,
        );

        let inner_x = sys_x;
        let inner_w = sys_w;
        let r1 = lower_y + 30.;
        let commit_pct = self.monitor.memory.and_then(|m| {
            (m.commit_limit_bytes > 0)
                .then(|| 100. * m.commit_used_bytes as f32 / m.commit_limit_bytes as f32)
        });
        let commit_val = self.monitor.memory.map_or_else(
            || "—".into(),
            |m| {
                format!(
                    "{} / {}",
                    format_gib(m.commit_used_bytes).trim_end_matches(" GB"),
                    format_gib(m.commit_limit_bytes)
                )
            },
        );
        c.design_text(
            i18n::tr("Commit"),
            (inner_x, r1, 56., 13.),
            (9., 600, 0),
            MUTED,
        );
        c.design_text(
            &commit_val,
            (inner_x + 48., r1, inner_w - 48., 13.),
            (9., 600, 4),
            INK,
        );
        draw_bar(c, (inner_x, r1 + 14.5, inner_w, 2.5), commit_pct, COLORS[1]);

        let r2 = lower_y + 56.;
        let (disk_label, disk_val, disk_pct) = self.monitor.disk.map_or_else(
            || (i18n::tr("Disk C:").to_owned(), "—".into(), None),
            |d| {
                let used = d.total_bytes.saturating_sub(d.free_bytes);
                let pct = 100. * used as f32 / d.total_bytes.max(1) as f32;
                (
                    format!("Disk {}:", d.drive),
                    i18n::format!("{} bebas", "{} free", format_gib(d.free_bytes)),
                    Some(pct),
                )
            },
        );
        c.design_text(&disk_label, (inner_x, r2, 54., 13.), (9., 600, 0), MUTED);
        c.design_text(
            &disk_val,
            (inner_x + 48., r2, inner_w - 48., 13.),
            (9., 600, 4),
            INK,
        );
        draw_bar(c, (inner_x, r2 + 14.5, inner_w, 2.5), disk_pct, 0x5cb8d1);

        let r3 = lower_y + 82.;
        if let Some(battery) = self.monitor.battery
            && let Some(pct) = battery.percent
        {
            let source = if battery.energized() {
                "AC"
            } else {
                i18n::tr("Baterai")
            };
            c.design_text(
                i18n::tr("Daya"),
                (inner_x, r3, 44., 13.),
                (9., 600, 0),
                MUTED,
            );
            c.design_text(
                &format!("{pct}% · {source}"),
                (inner_x + 40., r3, inner_w - 40., 13.),
                (9., 600, 4),
                INK,
            );
            let bat_color = if pct <= 20 && !battery.energized() {
                0xe0858c
            } else {
                CPU_COLOR
            };
            draw_bar(
                c,
                (inner_x, r3 + 14.5, inner_w, 2.5),
                Some(f32::from(pct)),
                bat_color,
            );
        } else {
            let counts = self.monitor.memory.map_or_else(
                || "—".into(),
                |m| {
                    format!(
                        "{} · {}",
                        format_count(m.thread_count),
                        format_count(m.handle_count)
                    )
                },
            );
            c.design_text(
                i18n::tr("Handle"),
                (inner_x, r3, 52., 13.),
                (9., 600, 0),
                MUTED,
            );
            c.design_text(
                &counts,
                (inner_x + 48., r3, inner_w - 48., 13.),
                (9., 600, 4),
                INK,
            );
        }
    }
}
