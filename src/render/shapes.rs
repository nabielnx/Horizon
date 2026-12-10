//! Basic primitives: rectangles, lines, ellipses, polygons and calendar markers.
use super::*;

impl Canvas {
    pub(crate) unsafe fn finish_shell_clip(&self) {
        if self.shell_layer.replace(false) {
            unsafe { self.target.PopLayer() };
        }
    }
    pub unsafe fn end(&self) -> Result<()> {
        unsafe {
            self.finish_shell_clip();
            let result = self.target.EndDraw(None, None);
            self.presented.set(result.is_ok());
            result
        }
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        unsafe {
            if let Ok(b) = self.brush(c) {
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: r,
                        radiusY: r,
                    },
                    &b,
                );
            }
        }
    }
    pub fn outline(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        unsafe {
            if let Ok(b) = self.brush(c) {
                self.target.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: r,
                        radiusY: r,
                    },
                    &b,
                    1.,
                    None,
                );
            }
        }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), weight: f32, c: u32) {
        unsafe {
            if let Ok(brush) = self.brush(c) {
                self.target.DrawLine(
                    Vector2 { X: a.0, Y: a.1 },
                    Vector2 { X: b.0, Y: b.1 },
                    &brush,
                    weight,
                    Some(&self.stroke),
                );
            }
        }
    }
    pub(crate) fn polyline(&self, points: &[(f32, f32)], weight: f32, c: u32) -> Result<()> {
        if let Some((&(x, y), rest)) = points.split_first()
            && !rest.is_empty()
        {
            unsafe {
                let path = factory()?.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(Vector2 { X: x, Y: y }, D2D1_FIGURE_BEGIN_HOLLOW);
                for &(x, y) in rest {
                    sink.AddLine(Vector2 { X: x, Y: y });
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                self.target
                    .DrawGeometry(&path, &self.brush(c)?, weight, Some(&self.stroke));
            }
        }
        Ok(())
    }
    pub fn ellipse(&self, x: f32, y: f32, w: f32, h: f32, c: u32) {
        unsafe {
            if let Ok(brush) = self.brush(c) {
                self.target.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 {
                            X: x + w / 2.,
                            Y: y + h / 2.,
                        },
                        radiusX: w / 2.,
                        radiusY: h / 2.,
                    },
                    &brush,
                );
            }
        }
    }
    pub fn calendar_marker(&self, x: f32, y: f32, selected: bool, today: bool, hover: f32) {
        unsafe {
            if !selected && !today && hover < 0.001 {
                return;
            }
            let shape = D2D1_ELLIPSE {
                point: Vector2 {
                    X: x + 11.,
                    Y: y + 11.,
                },
                radiusX: 10.5,
                radiusY: 10.5,
            };
            if selected {
                if let Ok(stops) = self.target.CreateGradientStopCollection(
                    &[
                        D2D1_GRADIENT_STOP {
                            position: 0.,
                            color: color(0x76548f),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.,
                            color: color(0x432850),
                        },
                    ],
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { X: x, Y: y },
                        endPoint: Vector2 { X: x, Y: y + 22. },
                    },
                    None,
                    &stops,
                ) {
                    self.target.FillEllipse(&shape, &brush);
                }
            } else if hover > 0.001 {
                self.ellipse(
                    x + 0.5,
                    y + 0.5,
                    21.,
                    21.,
                    crate::motion::mix(0x191919, 0x3d3048, hover),
                );
            }
            if today && !selected {
                if let Ok(brush) = self.brush(0xd99bff) {
                    self.target.DrawEllipse(&shape, &brush, 1.2, None);
                }
            } else if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(if selected { 0xb0ffffff } else { 0x40ffffff }),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(if selected { 0x35ffffff } else { 0x10ffffff }),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: x, Y: y },
                    endPoint: Vector2 { X: x, Y: y + 22. },
                },
                None,
                &stops,
            ) {
                self.target
                    .DrawEllipse(&shape, &brush, if today { 1.2 } else { 0.8 }, None);
            }
        }
    }
    pub fn polygon(&self, points: &[(f32, f32)], c: u32) {
        unsafe {
            if points.len() < 3 {
                return;
            }
            if let Ok(path) = factory().and_then(|f| f.CreatePathGeometry())
                && let Ok(sink) = path.Open()
            {
                sink.BeginFigure(
                    Vector2 {
                        X: points[0].0,
                        Y: points[0].1,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                for &(x, y) in &points[1..] {
                    sink.AddLine(Vector2 { X: x, Y: y });
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if sink.Close().is_ok()
                    && let Ok(brush) = self.brush(c)
                {
                    self.target.FillGeometry(&path, &brush, None);
                }
            }
        }
    }
}
