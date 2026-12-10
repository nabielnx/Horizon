//! Decorative waveforms.
use super::*;

impl Canvas {
    pub fn wave(&self, x: f32, y: f32, width: f32, fraction: f32, seconds: f64, moving: bool) {
        unsafe {
            let inset = 7.;
            let length = (width - inset * 2.).max(0.);
            let end = length * fraction.clamp(0., 1.);
            let span = (end - 8.).max(0.);
            let base = y + 23.;
            self.rect(x + inset, base, length, 5., 2.5, 0x50565b);
            if span > 0. {
                for layer in 0..2 {
                    let geometry = factory().and_then(|f| f.CreatePathGeometry());
                    if let Ok(path) = geometry
                        && let Ok(sink) = path.Open()
                    {
                        sink.BeginFigure(
                            Vector2 {
                                X: x + inset,
                                Y: base + 5.,
                            },
                            D2D1_FIGURE_BEGIN_FILLED,
                        );
                        let count = (span / 2.).ceil().max(2.) as usize;
                        let phase = if moving { seconds * 3.6 } else { 0. };
                        for i in 0..=count {
                            let px = span * i as f32 / count as f32;
                            let h = wave_height(px as f64, span as f64, phase, layer == 0) as f32;
                            sink.AddLine(Vector2 {
                                X: x + inset + px,
                                Y: base - h,
                            });
                        }
                        sink.AddLine(Vector2 {
                            X: x + inset + span,
                            Y: base + 5.,
                        });
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok()
                            && let Ok(brush) = self.target.CreateSolidColorBrush(
                                &D2D1_COLOR_F {
                                    r: 0.84,
                                    g: 0.86,
                                    b: 0.88,
                                    a: if layer == 0 { 0.35 } else { 0.7 },
                                },
                                None,
                            )
                        {
                            self.target.FillGeometry(&path, &brush, None);
                        }
                    }
                }
            }
            self.rect(x + inset, base, end, 5., 2.5, 0xbcc5cc);
            self.rect(x + inset + end - 6., base - 3.5, 12., 12., 6., 0xe7edf2);
        }
    }
    pub fn mini_wave(&self, x: f32, y: f32, width: f32, fraction: f32, seconds: f64, moving: bool) {
        self.mini_wave_tinted((x, y, width, 4.2), fraction, seconds, moving, None, 2.5);
    }
    pub fn mini_wave_tinted(
        &self,
        bounds: (f32, f32, f32, f32),
        fraction: f32,
        seconds: f64,
        moving: bool,
        tint: Option<[u32; 2]>,
        rail_h: f32,
    ) {
        unsafe {
            let (x, y, width, amplitude) = bounds;
            let inset = 2.;
            let length = (width - inset * 2.).max(1.);
            let played_end = inset + length * fraction.clamp(0., 1.);
            // Coloured idle timelines must end at the same position as the
            // playhead, including the opening seconds of a track.
            let played_span = played_end - inset;
            let active_span = if tint.is_some() {
                played_span
            } else {
                played_span.max(if moving || fraction > 0. { 24. } else { 0. })
            };
            let wave_end = (inset + active_span).min(inset + length);
            let rail_y = y + 5.;
            let wave_colors = tint.map(|[primary, secondary]| {
                let front = wave_front_color(primary);
                let mut back = crate::motion::mix(secondary, 0xffffff, 0.12);
                let distinct = [0, 8, 16]
                    .into_iter()
                    .any(|shift| ((front >> shift) & 255).abs_diff((back >> shift) & 255) >= 56);
                if !distinct {
                    back = crate::motion::mix(front, 0x101217, 0.4);
                }
                [back, front]
            });

            // A zero rail thickness draws only the wave, flush to its baseline.
            if rail_h > 0. {
                self.rect(
                    x + inset,
                    rail_y,
                    length,
                    rail_h,
                    rail_h / 2.,
                    tint.map_or(0x485057, |[primary, _]| {
                        crate::motion::mix(primary, 0x14161a, 0.68)
                    }),
                );
            }

            // 2. Liquid wave animation
            if active_span > if rail_h > 0. { 4. } else { 0. } {
                let amplitude = if rail_h > 0. {
                    amplitude
                } else {
                    amplitude * (active_span / 16.).min(1.)
                };
                let samples = (active_span / 2.).ceil().max(16.) as usize;
                let phase = if moving || tint.is_some() {
                    seconds * 3.6
                } else {
                    0.
                };
                let span = f64::from(active_span);
                let (flat, taper) = if tint.is_some() {
                    // Give the playhead and the start of the rail a flat run-in.
                    // Scale it down on short fills to leave room for the crests.
                    (
                        if rail_h > 0. {
                            (f64::from(rail_h) + 2.).min(span * 0.08)
                        } else {
                            0.
                        },
                        (12. + f64::from(amplitude)).min(span * 0.32),
                    )
                } else {
                    (0., 8.)
                };

                for layer in 0..2 {
                    let back = layer == 0;
                    // Long, slow swells in back cross the shorter, quicker
                    // crests in front. Both use the same tapered endpoints.
                    let (baseline, wavelengths, speeds, weights, offset) =
                        match (tint.is_some(), back) {
                            (true, true) => (
                                0.55,
                                [112., 186., 278.],
                                [0.35, 0.22, 0.15],
                                [0.25, 0.13, 0.07],
                                1.6,
                            ),
                            (true, false) => (
                                0.47,
                                [51., 87., 145.],
                                [0.99, 0.61, 0.30],
                                [0.26, 0.13, 0.08],
                                0.15,
                            ),
                            (false, true) => (
                                0.54 * 0.88,
                                [85., 135., 200.],
                                [0.65, 0.40, 0.22],
                                [0.25 * 0.88, 0.13 * 0.88, 0.08 * 0.88],
                                1.3,
                            ),
                            (false, false) => (
                                0.54,
                                [70., 110., 160.],
                                [0.75, 0.48, 0.28],
                                [0.25, 0.13, 0.08],
                                0.,
                            ),
                        };
                    let scale = if tint.is_some() {
                        (f64::from(length) / 250.).clamp(0.65, 1.)
                    } else {
                        1.
                    };
                    let [w1, w2, w3] = wavelengths.map(|w| std::f64::consts::TAU / (w * scale));
                    let [p1, p2, p3] = [
                        phase * speeds[0] + offset,
                        phase * speeds[1] + offset * 0.6 - 1.1,
                        phase * speeds[2] - 2.2,
                    ];
                    let geometry = factory().and_then(|f| f.CreatePathGeometry());
                    if let Ok(path) = geometry
                        && let Ok(sink) = path.Open()
                    {
                        sink.BeginFigure(
                            Vector2 {
                                X: x + inset,
                                Y: rail_y + rail_h,
                            },
                            D2D1_FIGURE_BEGIN_FILLED,
                        );
                        for i in 0..=samples {
                            let cur_x = inset + active_span * i as f32 / samples as f32;
                            let u = (cur_x - inset) as f64;
                            let t_head = ((u - flat) / taper).clamp(0., 1.);
                            let t_tail =
                                ((f64::from(wave_end - cur_x) - flat) / taper).clamp(0., 1.);
                            let env = (t_head * t_head * (3. - 2. * t_head))
                                * (t_tail * t_tail * (3. - 2. * t_tail));

                            let elevation = (baseline
                                + weights[0] * (u * w1 - p1).sin()
                                + weights[1] * (u * w2 - p2).sin()
                                + weights[2] * (u * w3 - p3).cos())
                            .max(0.);
                            let h = (amplitude as f64 * elevation * env) as f32;

                            sink.AddLine(Vector2 {
                                X: x + cur_x,
                                Y: rail_y - h,
                            });
                        }
                        sink.AddLine(Vector2 {
                            X: x + wave_end,
                            Y: rail_y + rail_h,
                        });
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok()
                            && let Ok(brush) = self.target.CreateSolidColorBrush(
                                &wave_colors.map_or(
                                    D2D1_COLOR_F {
                                        r: 0.84,
                                        g: 0.88,
                                        b: 0.92,
                                        a: if back { 0.45 } else { 0.82 },
                                    },
                                    |colors| color(colors[layer]),
                                ),
                                None,
                            )
                        {
                            self.target.FillGeometry(&path, &brush, None);
                        }
                    }
                }
            }

            // 3. Solid played rail
            let bar_w = if tint.is_some() {
                played_span
            } else {
                played_span.max(if moving { 6. } else { 0. })
            };
            if rail_h > 0. && bar_w > 0. {
                self.rect(
                    x + inset,
                    rail_y,
                    bar_w,
                    rail_h,
                    rail_h / 2.,
                    wave_colors.map_or(0xd0d7de, |colors| colors[1]),
                );
            }
        }
    }
}
