//! Liquid-glass materials: panels, buttons, edges, shell surface and rims.
use super::*;

impl Canvas {
    #[cfg(test)]
    #[expect(
        clippy::too_many_arguments,
        reason = "Liquid glass rendering requires positioning, dimensions, radius, semantic accents, and interaction states"
    )]
    pub fn liquid_glass(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        accent: Option<u32>,
        hover: bool,
        active: bool,
    ) {
        unsafe {
            if let Ok(shadow_brush) = self.brush(0x35000000) {
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y + 1.2, w, h),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &shadow_brush,
                );
            }

            let bounds = (x, y, w, h);
            let light = self.hover_amount(bounds, hover);
            let selection = self.animate_value(bounds, 2, f32::from(active), crate::motion::STATE);
            let hover_fill = accent.map_or(0x343434, |accent| material_fill(Some(accent)));
            let base_color = crate::motion::mix(0x1b1b1b, hover_fill, light.max(selection));
            if let Ok(base_brush) = self.brush(base_color) {
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &base_brush,
                );
            }

            let mut transform = Matrix3x2::default();
            self.target.GetTransform(&mut transform);
            let pointer = self.interaction_pointer.get();
            let local_x = (pointer.0 - transform.M31) / transform.M11.max(0.001);
            let local_y = pointer.1 - transform.M32;
            let follow = if local_x >= x && local_x <= x + w && local_y >= y && local_y <= y + h {
                (local_x - x - w * 0.5) * light * 0.4
            } else {
                0.
            };

            let top_sheen = (((21. + light * 11. + selection * 5.) as u32) << 24) | 0xffffff;

            if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(top_sheen),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.42,
                        color: color(0x01ffffff),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(0x01ffffff),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: x + follow,
                        Y: y,
                    },
                    endPoint: Vector2 {
                        X: x + w * 0.25 + follow,
                        Y: y + h,
                    },
                },
                None,
                &stops,
            ) {
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                );
            }

            let rim_color = if selection > 0.05
                && let Some(accent_val) = accent
            {
                crate::motion::mix(0xffffff, accent_val, selection * 0.5)
            } else {
                0xffffff
            };
            let rim = |base: f32, hover_lift: f32, selected_lift: f32| {
                (((base + hover_lift * light + selected_lift * selection) as u32) << 24) | rim_color
            };
            let (rim_top, rim_mid, rim_bot) =
                (rim(48., 12., 4.), rim(16., 4., 2.), rim(6., 1., 1.));

            if let Ok(rim_stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(rim_top),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.40,
                        color: color(rim_mid),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(rim_bot),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(rim_brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: x + w * 0.15 + follow * 0.5,
                        Y: y,
                    },
                    endPoint: Vector2 {
                        X: x + w * 0.85 + follow * 0.5,
                        Y: y + h,
                    },
                },
                None,
                &rim_stops,
            ) {
                self.target.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0),
                        radiusX: (radius - 0.5).max(1.0),
                        radiusY: (radius - 0.5).max(1.0),
                    },
                    &rim_brush,
                    1.0,
                    None,
                );
            }
        }
    }
    pub fn set_glass_motion(&self, enabled: bool) {
        self.glass_motion.set(enabled);
    }
    pub fn set_icon_scale(&self, scale: f32) -> f32 {
        self.icon_scale.replace(scale)
    }
    pub fn scaled_icon_bounds(&self, (x, y, w, h): (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
        let scale = self.icon_scale.get();
        let inset = (1. - scale) / 2.;
        (x + w * inset, y + h * inset, w * scale, h * scale)
    }
    pub fn set_interaction_pressed(&self, pressed: bool) {
        self.interaction_pressed.set(pressed);
    }
    pub fn set_interaction_pointer(&self, point: (i32, i32)) {
        self.interaction_pointer
            .set((point.0 as f32, point.1 as f32));
    }
    pub fn animate_value(
        &self,
        b: (f32, f32, f32, f32),
        channel: u8,
        target: f32,
        duration: f32,
    ) -> f32 {
        let key = (
            b.0.round() as i32,
            b.1.round() as i32,
            b.2.round() as i32,
            b.3.round() as i32,
            channel,
        );
        let now = std::time::Instant::now();
        let mut states = self.glass_states.borrow_mut();
        if states.len() >= 512 && !states.contains_key(&key) {
            states.retain(|_, value| value.active(now));
            if states.len() >= 512 {
                states.clear();
            }
        }
        states
            .entry(key)
            .or_insert_with(|| crate::motion::Tween::new(target, now))
            .retarget(target, duration, self.glass_motion.get(), now)
    }
    pub fn hover_amount(&self, bounds: (f32, f32, f32, f32), hover: bool) -> f32 {
        self.animate_value(bounds, 0, f32::from(hover), crate::motion::HOVER)
    }
    pub fn pulse(&self, b: (i32, i32, i32, i32)) {
        if self.glass_motion.get() {
            self.glass_states.borrow_mut().insert(
                (b.0, b.1, b.2, b.3, 1),
                crate::motion::Tween::new(1., std::time::Instant::now()),
            );
        }
    }
    pub fn glass_animating(&self) -> bool {
        self.glass_motion.get()
            && self
                .glass_states
                .borrow()
                .values()
                .any(|value| value.active(std::time::Instant::now()))
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Material bounds and interaction state"
    )]
    pub fn control_glass(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        accent: Option<u32>,
        hover: bool,
        active: bool,
    ) -> f32 {
        let bounds = (x, y, w, h);
        let light = self.hover_amount(bounds, hover);
        let press = self.animate_value(
            bounds,
            1,
            f32::from(hover && self.interaction_pressed.get()),
            crate::motion::PRESS,
        );
        let selection = self.animate_value(bounds, 2, f32::from(active), crate::motion::STATE);
        let offset = if self.glass_motion.get() {
            -light + press * 2.
        } else {
            0.
        };
        let y = y + offset;
        let tint = material_fill(accent);
        let base = {
            [16_u32, 8, 0]
                .into_iter()
                .map(|shift| {
                    let lift = light * 13. + selection * 6. - press * 5.;
                    ((((tint >> shift) & 255) as f32 + lift).min(255.) as u32) << shift
                })
                .sum()
        };
        self.rect(x, y, w, h, radius, base);
        self.glass_edge(x, y, w, h, radius, light);
        if selection > 0.001 {
            // Keep the surface dark; a small opaque marker carries the page colour.
            let marker_w = (w * 0.24).clamp(8., 18.) * selection;
            self.rect(
                x + (w - marker_w) / 2.,
                y + h - 4.,
                marker_w,
                2.,
                1.,
                material_accent(accent),
            );
        }
        offset
    }
    pub fn glass_button(&self, bounds: (f32, f32, f32, f32), radius: f32, hovered: bool) -> f32 {
        self.glass_content(bounds, radius, hovered, None, |_| {})
    }
    pub fn glass_content(
        &self,
        bounds: (f32, f32, f32, f32),
        radius: f32,
        hovered: bool,
        active: Option<bool>,
        content: impl FnOnce((f32, f32, f32, f32)),
    ) -> f32 {
        unsafe {
            let light = self.hover_amount(bounds, hovered);
            let press = self.animate_value(
                bounds,
                1,
                f32::from(hovered && self.interaction_pressed.get()),
                crate::motion::PRESS,
            );
            let selection = active.map_or(0., |active| {
                self.animate_value(bounds, 2, f32::from(active), crate::motion::STATE)
            });
            let dy = if self.glass_motion.get() {
                -light + press * 2.
            } else {
                0.
            };
            let (x, y, w, h) = bounds;
            self.rect(
                x,
                y + dy,
                w,
                h,
                radius,
                crate::motion::mix(
                    crate::motion::mix(0x202022, 0x303033, (light - press * 0.25).max(0.)),
                    0x424244,
                    selection * 0.95,
                ),
            );
            content((x, y + dy, w, h));
            self.glass_finish((x, y + dy, w, h), radius, light);
            if selection > 0.001 {
                let marker = w.min(50.) * 0.26 * selection;
                self.rect(
                    x + (w - marker) / 2.,
                    y + dy + h - 5.,
                    marker,
                    2.,
                    1.,
                    0xe9e9ec,
                );
            }
            dy
        }
    }
    #[cfg(test)]
    pub fn glass_panel(&self, bounds: (f32, f32, f32, f32), radius: f32, fill: u32, hover: f32) {
        unsafe {
            self.rect(bounds.0, bounds.1, bounds.2, bounds.3, radius, fill);
            self.glass_finish(bounds, radius, hover);
        }
    }
    pub(super) unsafe fn glass_finish(
        &self,
        bounds: (f32, f32, f32, f32),
        radius: f32,
        hover: f32,
    ) {
        unsafe {
            let (x, y, w, h) = bounds;
            let mut transform = Matrix3x2::default();
            self.target.GetTransform(&mut transform);
            let pointer = self.interaction_pointer.get();
            let local_x = (pointer.0 - transform.M31) / transform.M11.max(0.001);
            let local_y = pointer.1 - transform.M32;
            let follow = if local_x >= x && local_x <= x + w && local_y >= y && local_y <= y + h {
                (local_x - x - w * 0.5) * hover * 0.6
            } else {
                0.
            };
            // A face reflection is composited over an opaque base. It does not
            // expose wallpaper or include another outline around the icon.
            let face_alpha = (16. + hover.clamp(0., 1.) * 12.) as u32;
            if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color((face_alpha << 24) | 0xffffff),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.55,
                        color: color(0x01ffffff),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(0x04ffffff),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: x + follow,
                        Y: y,
                    },
                    endPoint: Vector2 {
                        X: x + w * 0.25 + follow,
                        Y: y + h,
                    },
                },
                None,
                &stops,
            ) {
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                );
            }
            self.glass_edge(x, y, w, h, radius, hover);
        }
    }
    pub fn glass_edge(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, hover: f32) {
        unsafe {
            // One contour, with a stronger upper reflection fading toward the
            // lower edge. Hover changes light, never the corner geometry.
            {
                let alpha = (104. + hover.clamp(0., 1.) * 24.) as u32;
                let stroke = 1.;
                let colors = [(alpha << 24) | 0xffffff, 0x18ffffff, 0x28ffffff];
                let inset = stroke / 2.;
                let stops = self.target.CreateGradientStopCollection(
                    &[
                        D2D1_GRADIENT_STOP {
                            position: 0.,
                            color: color(colors[0]),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 0.42,
                            color: color(colors[1]),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.,
                            color: color(colors[2]),
                        },
                    ],
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                );
                if let Ok(stops) = stops
                    && let Ok(brush) = self.target.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: Vector2 {
                                X: x + w * 0.35,
                                Y: y,
                            },
                            endPoint: Vector2 {
                                X: x + w * 0.5,
                                Y: y + h,
                            },
                        },
                        None,
                        &stops,
                    )
                {
                    let shape = D2D1_ROUNDED_RECT {
                        rect: rect(x + inset, y + inset, w - inset * 2., h - inset * 2.),
                        radiusX: (radius - inset).max(1.),
                        radiusY: (radius - inset).max(1.),
                    };
                    self.target
                        .DrawRoundedRectangle(&shape, &brush, stroke, None);
                }
            }
        }
    }
    pub fn begin_palette(&self, colors: [u32; 3]) {
        unsafe {
            self.target.BeginDraw();
            self.target.Clear(Some(&color(0x17191c)));
            self.fill_palette(colors, self.height);
        }
    }
    #[cfg(test)]
    pub fn begin_shell_palette(&self, colors: [u32; 3], outline: ShellOutline) -> Result<()> {
        self.begin_shell_surface(colors, outline, 0., 1.)
    }
    pub fn begin_shell_surface(
        &self,
        colors: [u32; 3],
        outline: ShellOutline,
        glass: f32,
        glass_alpha: f32,
    ) -> Result<()> {
        unsafe {
            let mut cache = self.shell_mask.borrow_mut();
            if cache.as_ref().is_none_or(|(key, _)| *key != outline) {
                let geometry = factory()?.CreatePathGeometry()?;
                let sink = geometry.Open()?;
                let points = crate::layout::contour_styled(
                    outline.width,
                    outline.height,
                    outline.shape,
                    outline.radius,
                    outline.floating,
                );
                sink.BeginFigure(
                    Vector2 {
                        X: points[0].0 + outline.offset,
                        Y: points[0].1,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                for &(x, y) in &points[1..] {
                    sink.AddLine(Vector2 {
                        X: x + outline.offset,
                        Y: y,
                    });
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                *cache = Some((outline, geometry.cast()?));
            }
            let Some((_, mask)) = cache.as_ref() else {
                return Err(windows::Win32::Foundation::E_UNEXPECTED.into());
            };
            let mut parameters = D2D1_LAYER_PARAMETERS {
                contentBounds: rect(
                    outline.offset - 1.,
                    0.,
                    outline.width + 2.,
                    outline.height + 1.,
                ),
                geometricMask: std::mem::ManuallyDrop::new(Some(mask.clone())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2 {
                    M11: 1.,
                    M22: 1.,
                    ..Default::default()
                },
                opacity: 1.,
                ..Default::default()
            };
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F::default()));
            self.target.PushLayer(&parameters, None);
            std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
            self.shell_layer.set(true);
            let glass = glass.clamp(0., 1.);
            if glass <= 0.001 {
                let gradient_height = if self.height == crate::layout::COMPACT_BUFFER_HEIGHT {
                    crate::host_height() as u32
                } else {
                    self.height
                };
                self.fill_palette(colors, gradient_height);
            } else {
                self.fill_compact_glass_body(
                    (outline.offset, 0., outline.width, outline.height),
                    None,
                    colors,
                    glass,
                    glass_alpha,
                );
            }
            Ok(())
        }
    }
    pub(super) unsafe fn fill_compact_glass_body(
        &self,
        bounds: (f32, f32, f32, f32),
        radius: Option<f32>,
        solid_colors: [u32; 3],
        glass: f32,
        glass_alpha: f32,
    ) {
        unsafe {
            let (x, y, w, h) = bounds;
            let glass = glass.clamp(0., 1.);
            let clamped = glass_alpha.clamp(0.2, 1.);
            let alpha = (clamped + (1. - clamped) * (1. - glass)).clamp(0., 1.);
            let tint = |rgb: u32, a: f32| {
                let mut c = color(rgb);
                c.a = a.clamp(0., 1.);
                c
            };
            let top = crate::motion::mix(solid_colors[0], 0x242832, glass);
            let mid = crate::motion::mix(solid_colors[1], 0x1d2028, glass);
            let bot = crate::motion::mix(solid_colors[2], 0x181a21, glass);
            if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: tint(top, alpha),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.52,
                        color: tint(mid, alpha),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: tint(bot, (alpha + 0.04 * glass).min(1.)),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: x, Y: y },
                    endPoint: Vector2 { X: x, Y: y + h },
                },
                None,
                &stops,
            ) {
                if let Some(r) = radius {
                    self.target.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rect(x, y, w, h),
                            radiusX: r,
                            radiusY: r,
                        },
                        &brush,
                    );
                } else {
                    self.target.FillRectangle(&rect(x, y, w, h), &brush);
                }
            }
            if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: tint(0xffffff, 0.13 * glass),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.35,
                        color: tint(0xffffff, 0.02 * glass),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.72,
                        color: tint(0xffffff, 0.),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: tint(0xffffff, 0.02 * glass),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: x, Y: y },
                    endPoint: Vector2 {
                        X: x + w * 0.45,
                        Y: y + h * 0.85,
                    },
                },
                None,
                &stops,
            ) {
                if let Some(r) = radius {
                    self.target.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rect(x, y, w, h),
                            radiusX: r,
                            radiusY: r,
                        },
                        &brush,
                    );
                } else {
                    self.target.FillRectangle(&rect(x, y, w, h), &brush);
                }
            }
        }
    }
    pub(super) unsafe fn draw_liquid_rim_strokes(
        &self,
        bounds: (f32, f32, f32, f32),
        glass: f32,
        top_scale: f32,
        halo_width: f32,
        rim_width: f32,
        mut draw: impl FnMut(&ID2D1Brush, f32),
    ) {
        unsafe {
            let (x, y, w, h) = bounds;
            let glass = glass.clamp(0., 1.);
            if glass <= 0.001 {
                return;
            }
            if let Ok(ambient) = self.brush((((10. * glass).round() as u32) << 24) | 0xffffff) {
                draw(&ambient, rim_width);
            }
            let rim = |a: f32| D2D1_COLOR_F {
                r: 1.,
                g: 1.,
                b: 1.,
                a: (a * glass).clamp(0., 1.),
            };
            let poles = [
                (
                    Vector2 {
                        X: x + w * 0.16,
                        Y: y + h * 0.04,
                    },
                    (w * 0.44).max(h * 1.15),
                    (h * 0.62).max(16.),
                    0.42 * top_scale,
                    0.16 * top_scale,
                    0.03 * top_scale,
                ),
                (
                    Vector2 {
                        X: x + w * 0.84,
                        Y: y + h * 0.96,
                    },
                    (w * 0.40).max(h * 1.05),
                    (h * 0.58).max(15.),
                    0.26,
                    0.09,
                    0.015,
                ),
            ];
            for (center, radius_x, radius_y, a0, a1, a2) in poles {
                if let Ok(stops) = self.target.CreateGradientStopCollection(
                    &[
                        D2D1_GRADIENT_STOP {
                            position: 0.,
                            color: rim(a0),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 0.45,
                            color: rim(a1),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 0.80,
                            color: rim(a2),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.,
                            color: rim(0.),
                        },
                    ],
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) && let Ok(radial) = self.target.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center,
                        gradientOriginOffset: Vector2 { X: 0., Y: 0. },
                        radiusX: radius_x,
                        radiusY: radius_y,
                    },
                    None,
                    &stops,
                ) {
                    radial.SetOpacity(0.24);
                    draw(&radial, halo_width);
                    radial.SetOpacity(1.0);
                    draw(&radial, rim_width);
                }
            }
        }
    }
    pub fn draw_shell_glass_rim(&self, outline: ShellOutline, glass: f32) {
        let glass = glass.clamp(0., 1.);
        if glass <= 0.001 || !self.shell_layer.get() {
            return;
        }
        unsafe {
            let cache = self.shell_mask.borrow();
            let Some((_, geometry)) = cache.as_ref().filter(|(key, _)| *key == outline) else {
                return;
            };
            let top_scale = 0.25 + 0.75 * outline.floating.clamp(0., 1.);
            // Clipped inside shell_mask, centered strokes of 4.4px and 2.0px yield ~2.2px halo and 1px rim.
            self.draw_liquid_rim_strokes(
                (outline.offset, 0., outline.width, outline.height),
                glass,
                top_scale,
                4.4,
                2.0,
                |brush, width| {
                    self.target.DrawGeometry(geometry, brush, width, None);
                },
            );
        }
    }
    pub fn compact_glass_capsule(
        &self,
        bounds: (f32, f32, f32, f32),
        radius: f32,
        glass: f32,
        glass_alpha: f32,
    ) {
        let (x, y, w, h) = bounds;
        let glass = glass.clamp(0., 1.);
        if glass <= 0.001 {
            self.rect(x, y, w, h, radius, 0x000000);
            return;
        }
        unsafe {
            self.fill_compact_glass_body(bounds, Some(radius), [0x000000; 3], glass, glass_alpha);
            self.draw_liquid_rim_strokes(bounds, glass, 1.0, 2.2, 1.0, |brush, width| {
                let inset = width * 0.5;
                self.target.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(
                            x + inset,
                            y + inset,
                            (w - inset * 2.).max(1.),
                            (h - inset * 2.).max(1.),
                        ),
                        radiusX: (radius - inset).max(1.),
                        radiusY: (radius - inset).max(1.),
                    },
                    brush,
                    width,
                    None,
                );
            });
        }
    }
    pub(super) unsafe fn fill_palette(&self, colors: [u32; 3], gradient_height: u32) {
        unsafe {
            self.rect(0., 0., self.width as f32, self.height as f32, 0., 0x17191c);
            if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(colors[0]),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.5,
                        color: color(colors[1]),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(colors[2]),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: 0., Y: 0. },
                    endPoint: Vector2 {
                        X: self.width as f32 * 0.6,
                        Y: gradient_height as f32,
                    },
                },
                None,
                &stops,
            ) {
                self.target
                    .FillRectangle(&rect(0., 0., self.width as f32, self.height as f32), &brush);
            }
        }
    }
}
