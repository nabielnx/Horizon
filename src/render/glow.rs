//! Ambient, design and lyric glows.
use super::*;

impl Canvas {
    pub fn ambient_glow(&self, width: f32, height: f32, offset: f32, c1: u32, c2: u32) {
        unsafe {
            if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: D2D1_COLOR_F {
                            r: 0.,
                            g: 0.,
                            b: 0.,
                            a: 0.,
                        },
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.28,
                        color: D2D1_COLOR_F {
                            r: 0.,
                            g: 0.,
                            b: 0.,
                            a: 0.,
                        },
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.72,
                        color: D2D1_COLOR_F {
                            r: ((c1 >> 16) & 255) as f32 / 255.,
                            g: ((c1 >> 8) & 255) as f32 / 255.,
                            b: (c1 & 255) as f32 / 255.,
                            a: 0.28,
                        },
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: D2D1_COLOR_F {
                            r: ((c2 >> 16) & 255) as f32 / 255.,
                            g: ((c2 >> 8) & 255) as f32 / 255.,
                            b: (c2 & 255) as f32 / 255.,
                            a: 0.45,
                        },
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: offset + width * 0.5,
                        Y: 0.,
                    },
                    endPoint: Vector2 {
                        X: offset + width * 0.5,
                        Y: height,
                    },
                },
                None,
                &stops,
            ) {
                self.target
                    .FillRectangle(&rect(offset, 0., width, height), &brush);
            }
        }
    }
    pub fn design_glow_at(&self, bounds: (f32, f32, f32, f32), tone: u32) {
        self.design_glow_scaled(bounds, tone, 1.);
    }
    pub fn design_glow_scaled(&self, bounds: (f32, f32, f32, f32), tone: u32, strength: f32) {
        unsafe {
            let (x, y, width, height) = bounds;
            let mut rgb = color(tone);
            rgb.r = ((rgb.r * 255. - 8.) / 0.34).clamp(0., 255.) / 255.;
            rgb.g = ((rgb.g * 255. - 8.) / 0.34).clamp(0., 255.) / 255.;
            rgb.b = ((rgb.b * 255. - 8.) / 0.34).clamp(0., 255.) / 255.;
            let peak = rgb.r.max(rgb.g).max(rgb.b);
            let gain = if peak > 0. { (0.43 / peak).max(1.) } else { 1. };
            rgb.r = (rgb.r * gain).min(1.);
            rgb.g = (rgb.g * gain).min(1.);
            rgb.b = (rgb.b * gain).min(1.);
            let luminance = rgb.r * 0.2126 + rgb.g * 0.7152 + rgb.b * 0.0722;
            rgb.a = if height < 150. { 0.76 } else { 0.65 }
                * (0.48 / luminance.max(0.001)).min(1.)
                * strength.clamp(0., 1.);
            let mut middle = rgb;
            middle.a *= 0.4;
            let clear = D2D1_COLOR_F { a: 0., ..rgb };
            let center = Vector2 {
                X: x + 35_f32.min(width * 0.08),
                Y: y + 35_f32.min(height * 0.4),
            };
            let radius_x = width * 0.65;
            let radius_y = height * 1.1;
            if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: rgb,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.48,
                        color: middle,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: clear,
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center,
                    gradientOriginOffset: Vector2 { X: 0., Y: 0. },
                    radiusX: radius_x,
                    radiusY: radius_y,
                },
                None,
                &stops,
            ) {
                // Complete radial falloff; only the outer shell clips it.
                self.target.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: center,
                        radiusX: radius_x,
                        radiusY: radius_y,
                    },
                    &brush,
                );
            }
        }
    }
    pub fn lyric_glow(
        &self,
        bounds: (f32, f32, f32, f32),
        palette: [u32; 3],
        seconds: f64,
        seed: u64,
        opacity: f32,
    ) {
        unsafe {
            let mut cache = self.lyric_glow_brushes.borrow_mut();
            if cache.as_ref().is_none_or(|(colors, _)| *colors != palette) {
                let create = |tone| -> Result<ID2D1RadialGradientBrush> {
                    let mut rgb = color(tone);
                    rgb.r = ((rgb.r * 255. - 8.) / 0.34).clamp(0., 255.) / 255.;
                    rgb.g = ((rgb.g * 255. - 8.) / 0.34).clamp(0., 255.) / 255.;
                    rgb.b = ((rgb.b * 255. - 8.) / 0.34).clamp(0., 255.) / 255.;
                    // Preserve hue while bounding overlapping glow brightness
                    // underneath white lyrics, even for a near-white cover.
                    let gain = 0.55 / rgb.r.max(rgb.g).max(rgb.b).max(0.001);
                    rgb.r *= gain;
                    rgb.g *= gain;
                    rgb.b *= gain;
                    rgb.a = 1.;
                    let stops = self.target.CreateGradientStopCollection(
                        &[
                            D2D1_GRADIENT_STOP {
                                position: 0.,
                                color: rgb,
                            },
                            D2D1_GRADIENT_STOP {
                                position: 0.45,
                                color: D2D1_COLOR_F { a: 0.32, ..rgb },
                            },
                            D2D1_GRADIENT_STOP {
                                position: 1.,
                                color: D2D1_COLOR_F { a: 0., ..rgb },
                            },
                        ],
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )?;
                    self.target.CreateRadialGradientBrush(
                        &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                            radiusX: 1.,
                            radiusY: 1.,
                            ..Default::default()
                        },
                        None,
                        &stops,
                    )
                };
                let brushes = (|| -> Result<_> {
                    Ok([
                        create(palette[0])?,
                        create(palette[1])?,
                        create(palette[2])?,
                    ])
                })();
                let Ok(brushes) = brushes else {
                    return;
                };
                *cache = Some((palette, brushes));
            }
            let (x, y, width, height) = bounds;
            let Some((_, brushes)) = cache.as_ref() else {
                return;
            };
            let blobs = crate::motion::glow_blobs(seconds, seed);
            for (brush, blob) in brushes.iter().zip(blobs) {
                let center = Vector2 {
                    X: x + width * blob.x,
                    Y: y + height * blob.y,
                };
                let radius_x = width * blob.radius_x;
                let radius_y = height * blob.radius_y;
                brush.SetCenter(center);
                brush.SetRadiusX(radius_x);
                brush.SetRadiusY(radius_y);
                brush.SetOpacity(blob.opacity * opacity);
                // Each ellipse fades to zero at its edge; no rectangular patch
                // or hard clipping boundary separates the two music columns.
                self.target.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: center,
                        radiusX: radius_x,
                        radiusY: radius_y,
                    },
                    brush,
                );
            }
        }
    }
}
