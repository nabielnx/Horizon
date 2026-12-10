//! Presence eyes.
use super::*;

impl Canvas {
    pub fn presence_eyes(&self, b: (f32, f32, f32, f32), pose: crate::mascot::EyePose) {
        unsafe {
            let moon = MOON_SHAPE.with(|cell| -> Result<ID2D1Geometry> {
                if let Some(geometry) = cell.get() {
                    return Ok(geometry.clone());
                }
                let geometry = crate::icons::from_svg(
                    &factory()?,
                    include_str!("../../assets/branding/crescent-moon.svg"),
                )?;
                let _ = cell.set(geometry.clone());
                Ok(geometry)
            });
            let character = CHARACTER_SHAPE.with(|cell| -> Result<ID2D1Geometry> {
                if let Some(geometry) = cell.get() {
                    return Ok(geometry.clone());
                }
                let geometry = crate::icons::from_svg(
                    &factory()?,
                    include_str!("../../assets/branding/crescent-character.svg"),
                )?;
                let _ = cell.set(geometry.clone());
                Ok(geometry)
            });
            let (Ok(moon), Ok(character)) = (moon, character) else {
                return;
            };

            let (x, y, w, h) = b;
            let scale = (w / 44.).min(h / 40.).clamp(0.65, 1.25);
            let breathe = if pose.sleep > 0. {
                (pose.sleep_phase * std::f32::consts::TAU).sin() * 0.45 * scale
            } else {
                0.
            };
            let look_x = pose.look.0.clamp(-1., 1.) * 1.4 * scale;
            let look_y = pose.look.1.clamp(-1., 1.) * 0.8 * scale;
            let ox = x + (w - 40. * scale) * 0.5 + look_x * 0.5;
            let oy = y + (h - 40. * scale) * 0.5 + look_y * 0.5;

            // Ambient moon glow
            let glow_alpha = if pose.sleep > 0. { 14 } else { 22 };
            self.ellipse(
                ox + 3. * scale,
                oy + 6. * scale + breathe,
                30. * scale,
                30. * scale,
                (glow_alpha << 24) | 0xfed285,
            );

            let mut previous = Matrix3x2::default();
            self.target.GetTransform(&mut previous);
            let transform = Matrix3x2::scale(scale, scale)
                * Matrix3x2::translation(ox, oy + breathe)
                * previous;
            self.target.SetTransform(&transform);

            // 1. Draw Crescent Moon with rich golden/amber liquid glass gradient
            if let Ok(moon_stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(0xfffef2),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.35,
                        color: color(0xfed586),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.72,
                        color: color(0xe5983e),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(0xb86c28),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(moon_brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: 6., Y: 4. },
                    endPoint: Vector2 { X: 21., Y: 36. },
                },
                None,
                &moon_stops,
            ) {
                self.target.FillGeometry(&moon, &moon_brush, None);
            }

            // 2. Moon 1px liquid glass rim highlight
            if let Ok(rim_stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(0xf0ffffff),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.45,
                        color: color(0x55ffffff),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(0x18ffffff),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(rim_brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: 4., Y: 6. },
                    endPoint: Vector2 { X: 21., Y: 36. },
                },
                None,
                &rim_stops,
            ) {
                self.target.DrawGeometry(&moon, &rim_brush, 0.9, None);
            }

            // 3. Draw Seated Character (DreamWorks twilight silhouette)
            if let Ok(char_stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(0xe8ddf5),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.45,
                        color: color(0x9278a8),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(0x3b2c4c),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(char_brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: 13., Y: 13. },
                    endPoint: Vector2 { X: 18., Y: 34. },
                },
                None,
                &char_stops,
            ) {
                self.target.FillGeometry(&character, &char_brush, None);
            }

            // 4. Little hanging star on a delicate thread from the upper tip of the crescent
            let sway = if pose.sleep > 0. {
                (pose.sleep_phase * std::f32::consts::TAU).sin() * 0.8
            } else {
                pose.look.0 * 0.5
            };
            let star_tip = Vector2 {
                X: 24. + sway,
                Y: 11.,
            };
            if let Ok(thread_brush) = self.brush(0x88ffd38b) {
                self.target.DrawLine(
                    Vector2 { X: 21., Y: 4. },
                    star_tip,
                    &thread_brush,
                    0.5,
                    None,
                );
            }
            if let Ok(star_brush) = self.brush(0xfffed586) {
                let sx = star_tip.X;
                let sy = star_tip.Y;
                self.target.DrawLine(
                    Vector2 { X: sx - 1.6, Y: sy },
                    Vector2 { X: sx + 1.6, Y: sy },
                    &star_brush,
                    0.7,
                    None,
                );
                self.target.DrawLine(
                    Vector2 { X: sx, Y: sy - 1.6 },
                    Vector2 { X: sx, Y: sy + 1.6 },
                    &star_brush,
                    0.7,
                    None,
                );
                self.target.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: star_tip,
                        radiusX: 0.6,
                        radiusY: 0.6,
                    },
                    &star_brush,
                );
            }

            self.target.SetTransform(&previous);

            // 5. Character face / eye sparkle
            let open = pose.open[0].max(pose.open[1]).clamp(0., 1.);
            if open > 0.18 {
                let eye_x = ox + (15.2 + look_x) * scale;
                let eye_y = oy + (17.2 + look_y) * scale + breathe;
                let eye_alpha = (open * 255.).round() as u32;
                self.ellipse(
                    eye_x,
                    eye_y,
                    1.2 * scale,
                    (0.8 + open * 0.5) * scale,
                    (eye_alpha << 24) | 0xffffff,
                );
            }

            // 6. Floating Zzz sleep bubbles when sleeping
            if pose.sleep > 0. {
                let z_scale = (b.2 / 64.).clamp(0.6, 1.28);
                let cx = b.0 + b.2 * 0.5 + pose.look.0.clamp(-1., 1.) * 3.2 * z_scale;
                let cy = b.1 + b.3 * 0.5 + pose.look.1.clamp(-1., 1.) * 2. * z_scale;
                for offset in [0., 1. / 3., 2. / 3.] {
                    let travel = (pose.sleep_phase + offset).fract();
                    let fade = (travel / 0.16).min((1. - travel) / 0.28).min(1.);
                    let alpha = (240. * pose.sleep * fade).round() as u32;
                    if alpha == 0 {
                        continue;
                    }
                    let zx = cx + (6. + 17. * travel) * z_scale;
                    let zy = cy - (7. + 10. * travel) * z_scale;
                    let end = (3. + 2.6 * travel) * z_scale;
                    let stroke = 1.05 * z_scale;
                    let opacity = alpha << 24;
                    self.line((zx, zy), (zx + end, zy), stroke, opacity | 0xf6faff);
                    self.line((zx + end, zy), (zx, zy + end), stroke, opacity | 0xc6d0de);
                    self.line(
                        (zx, zy + end),
                        (zx + end, zy + end),
                        stroke,
                        opacity | 0x98a6b8,
                    );
                }
            }
        }
    }
}
