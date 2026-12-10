//! Dashboard page.
use super::*;

impl Window {
    pub(super) unsafe fn figma_dashboard(
        &mut self,
        c: &Canvas,
        state: &Shared,
        track: &media::Track,
    ) {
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
