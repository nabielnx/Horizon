//! Expanded panel sidebar rail.
use super::*;

impl Window {
    pub(crate) unsafe fn figma_sidebar(&mut self, c: &Canvas, track: &media::Track) {
        let bottom = sidebar_bottom();
        let available = bottom - SIDEBAR_TOP;
        let max_scroll = sidebar_max_scroll(SIDEBAR_ICONS.len());
        let scroll = self.sidebar_scroll.clamp(0., max_scroll);
        let animate = self.shared.borrow().data.settings.motion;
        let slot_key = |i: usize| (14., 1000. + i as f32 * 40., SIDEBAR_ACTIVE, SIDEBAR_ACTIVE);

        let selections = std::array::from_fn::<f32, { SIDEBAR_ICONS.len() }, _>(|i| {
            let (page, _) = SIDEBAR_ICONS[i];
            c.animate_value(
                slot_key(i),
                2,
                f32::from(page == self.page),
                SIDEBAR_FOCUS_DURATION,
            )
        });
        // Hover bands use selection-only slots so hover swell never oscillates hit detection.
        let base_slots = sidebar_rail_slots(selections, [0.; SIDEBAR_ICONS.len()], available);
        let hovered = std::array::from_fn::<bool, { SIDEBAR_ICONS.len() }, _>(|i| {
            let (top, h) = base_slots[i];
            let band_top = if i == 0 {
                (SIDEBAR_TOP - 2.).min(top - scroll)
            } else {
                let (prev_top, prev_h) = base_slots[i - 1];
                ((prev_top + prev_h + top) * 0.5 - scroll).max(SIDEBAR_TOP - 2.)
            };
            let band_bottom = if i + 1 == SIDEBAR_ICONS.len() {
                (bottom + 2.).max(top + h - scroll)
            } else {
                let (next_top, _) = base_slots[i + 1];
                ((top + h + next_top) * 0.5 - scroll).min(bottom + 2.)
            };
            band_bottom > band_top && self.figma_hover((8., band_top, 44., band_bottom - band_top))
        });
        let hovers = std::array::from_fn::<f32, { SIDEBAR_ICONS.len() }, _>(|i| {
            c.animate_value(
                slot_key(i),
                0,
                f32::from(hovered[i]),
                SIDEBAR_HOVER_DURATION,
            )
        });
        let presses = std::array::from_fn::<f32, { SIDEBAR_ICONS.len() }, _>(|i| {
            c.animate_value(
                slot_key(i),
                1,
                f32::from(self.pressed && hovered[i]),
                motion::PRESS,
            )
        });
        let slots = sidebar_rail_slots(selections, hovers, available);

        c.push_design_clip((4., SIDEBAR_TOP - 4., 54., available + 8.));

        for (i, (page, icon)) in SIDEBAR_ICONS.into_iter().enumerate() {
            let (raw_y, slot_h) = slots[i];
            let y = raw_y - scroll;
            let hit_y = y.max(SIDEBAR_TOP);
            let hit_h = (y + slot_h).min(bottom) - hit_y;
            if hit_h <= 0. {
                continue;
            }
            let sel = selections[i].clamp(0., 1.);
            let hover = hovers[i].clamp(0., 1.);
            let press = presses[i].clamp(0., 1.);
            let inactive_hover = hover * (1. - sel);
            let press_shrink = if animate { press * 1.4 } else { 0. };
            let vis_size = (slot_h - press_shrink).max(18.);
            let plate = (
                SIDEBAR_CENTER_X - vis_size * 0.5,
                y + (slot_h - vis_size) * 0.5,
                vis_size,
                vis_size,
            );
            let radius = 7.0 + 3.5 * sel + 1.0 * inactive_hover;
            let solid_fill = sidebar_page_fill(page, track);
            let active_fill = motion::mix(solid_fill, 0xffffff, 0.07 * hover);
            let plate_alpha = sel.max(inactive_hover * 0.92);
            if plate_alpha > 0.01 {
                let fill_rgb = if sel > 0.001 {
                    motion::mix(SIDEBAR_HOVER_FILL, active_fill, sel / plate_alpha)
                } else {
                    SIDEBAR_HOVER_FILL
                };
                if let Some(fill) = with_alpha(fill_rgb, plate_alpha) {
                    c.rect(plate.0, plate.1, plate.2, plate.3, radius, fill);
                }
                if sel > 0.001 {
                    if let Some(rim) = with_alpha(0xffffff, sel * (0.14 + 0.06 * hover)) {
                        c.outline(
                            plate.0 + 0.5,
                            plate.1 + 0.5,
                            plate.2 - 1.,
                            plate.3 - 1.,
                            (radius - 0.5).max(1.),
                            rim,
                        );
                    }
                } else if let Some(border) = with_alpha(SIDEBAR_HOVER_BORDER, inactive_hover * 0.85)
                {
                    c.outline(
                        plate.0 + 0.5,
                        plate.1 + 0.5,
                        plate.2 - 1.,
                        plate.3 - 1.,
                        (radius - 0.5).max(1.),
                        border,
                    );
                }
            }

            let rest_to_hover = motion::mix(SIDEBAR_INACTIVE_INK, SIDEBAR_HOVER_INK, hover);
            let icon_color = motion::mix(rest_to_hover, 0xffffff, sel);
            let icon_size = 14.5 + 7.5 * sel + 2.0 * inactive_hover - press_shrink * 0.35;
            c.icon_centered_tinted(icon, plate, icon_size, icon_color);

            let hit = (
                SIDEBAR_CENTER_X - SIDEBAR_ACTIVE * 0.5,
                hit_y,
                SIDEBAR_ACTIVE,
                hit_h,
            );
            self.figma_hit(hit, Action::Page(page));
        }
        c.pop_design_clip();

        if max_scroll > 0. {
            let track_h = bottom - SIDEBAR_TOP;
            let thumb = (track_h * track_h / (track_h + max_scroll)).max(20.);
            c.rect(56., SIDEBAR_TOP, 1., track_h, 0.5, 0x434343);
            c.rect(
                56.,
                SIDEBAR_TOP + (track_h - thumb) * scroll / max_scroll,
                1.,
                thumb,
                0.5,
                0xb8b8b8,
            );
        }

        let settings_y = sidebar_settings_y();
        c.rect(
            SIDEBAR_CENTER_X - 8.,
            (bottom + settings_y) * 0.5,
            16.,
            1.,
            0.5,
            0x2a2f37,
        );
        let settings_bounds = (
            SIDEBAR_CENTER_X - SIDEBAR_SETTINGS_SIZE * 0.5,
            settings_y,
            SIDEBAR_SETTINGS_SIZE,
            SIDEBAR_SETTINGS_SIZE,
        );
        let settings_hovered =
            self.figma_hover((8., settings_y - 2., 44., SIDEBAR_SETTINGS_SIZE + 4.));
        let settings_key = (17., 1400., SIDEBAR_SETTINGS_SIZE, SIDEBAR_SETTINGS_SIZE);
        let settings_hover = c.animate_value(
            settings_key,
            0,
            f32::from(settings_hovered),
            SIDEBAR_HOVER_DURATION,
        );
        let settings_press = c.animate_value(
            settings_key,
            1,
            f32::from(self.pressed && settings_hovered),
            motion::PRESS,
        );
        let settings_shrink = if animate { settings_press * 1.2 } else { 0. };
        let settings_vis = SIDEBAR_SETTINGS_SIZE - settings_shrink;
        let settings_plate = (
            SIDEBAR_CENTER_X - settings_vis * 0.5,
            settings_y + settings_shrink * 0.5,
            settings_vis,
            settings_vis,
        );
        if settings_hover > 0.01 {
            if let Some(fill) = with_alpha(SIDEBAR_HOVER_FILL, settings_hover * 0.92) {
                c.rect(
                    settings_plate.0,
                    settings_plate.1,
                    settings_plate.2,
                    settings_plate.3,
                    8.,
                    fill,
                );
            }
            if let Some(border) = with_alpha(SIDEBAR_HOVER_BORDER, settings_hover * 0.8) {
                c.outline(
                    settings_plate.0 + 0.5,
                    settings_plate.1 + 0.5,
                    settings_plate.2 - 1.,
                    settings_plate.3 - 1.,
                    7.5,
                    border,
                );
            }
        }
        let settings_color = motion::mix(SIDEBAR_SETTINGS_INK, SIDEBAR_HOVER_INK, settings_hover);
        let settings_icon = 17.0 + 2.0 * settings_hover - settings_shrink * 0.35;
        c.icon_centered_tinted(
            "settings-gear",
            settings_plate,
            settings_icon,
            settings_color,
        );
        self.figma_hit(settings_bounds, Action::Settings);
    }
}
