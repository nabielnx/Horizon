use svgtypes::{PathParser, PathSegment as S};
use windows::{
    Win32::Graphics::{Direct2D::Common::*, Direct2D::*},
    core::*,
};
use windows_numerics::Vector2;
pub unsafe fn outline(factory: &ID2D1Factory, name: &str) -> Result<ID2D1Geometry> {
    unsafe {
        let source = match name {
            "bell" | "bell-ringing" => include_str!("../assets/icons/bell-ringing.svg"),
            "check" | "check-fat" => include_str!("../assets/icons/check-fat.svg"),
            "chevron-left" | "caret-left" => include_str!("../assets/icons/caret-left.svg"),
            "chevron-right" | "caret-right" => include_str!("../assets/icons/caret-right.svg"),
            "chevron-down" | "caret-down" => include_str!("../assets/icons/caret-down.svg"),
            "chevron-up" | "caret-up" => include_str!("../assets/icons/caret-up.svg"),
            "external-link" | "arrow-square-out" => {
                include_str!("../assets/icons/arrow-square-out.svg")
            }
            "music-2" | "music-notes" => include_str!("../assets/icons/music-notes.svg"),
            "music-note" => include_str!("../assets/icons/music-note.svg"),
            "timer" => include_str!("../assets/icons/timer.svg"),
            "calendar-days" | "calendar-dots" => {
                include_str!("../assets/icons/calendar-dots.svg")
            }
            "droplet" | "drop" => include_str!("../assets/icons/drop.svg"),
            "list-checks" => include_str!("../assets/icons/list-checks.svg"),
            "monitor-pulse" => {
                r#"<path d="M2 11H6L9 5L13 19L16.5 11H22V13H17.75L12.5 23L8.5 10.5L7.25 13H2Z"/>"#
            }
            "play" => include_str!("../assets/icons/play.svg"),
            "pause" => include_str!("../assets/icons/pause.svg"),
            "skip-back" => include_str!("../assets/icons/skip-back.svg"),
            "skip-forward" => include_str!("../assets/icons/skip-forward.svg"),
            "rotate-ccw" | "repeat" => include_str!("../assets/icons/repeat.svg"),
            "sliders-horizontal" => include_str!("../assets/icons/sliders-horizontal.svg"),
            "settings-gear" => {
                let source = include_str!("../assets/figma/nav-settings.svg");
                let glyph = source.find("<path ").expect("Settings gear path");
                return from_svg_scaled(factory, &source[glyph..], 24. / 40.);
            }
            "headphones" => include_str!("../assets/icons/headphones.svg"),
            "x" => include_str!("../assets/icons/x.svg"),
            "plus" => include_str!("../assets/icons/plus.svg"),
            "minus" => include_str!("../assets/icons/minus.svg"),
            "info" => include_str!("../assets/icons/info.svg"),
            "chat-bubble" => {
                r#"<path d="M6 3H18C19.105 3 20 3.895 20 5V15C20 16.105 19.105 17 18 17H9.2L4.9 20.7C4.45 21.08 4 20.76 4 20.18V5C4 3.895 4.895 3 6 3ZM7 8V9.6H17V8H7ZM7 11.4V13H13.5V11.4H7Z"/>"#
            }
            "image" => {
                r#"<path d="M5 4H19C20.1 4 21 4.9 21 6V18C21 19.1 20.1 20 19 20H5C3.9 20 3 19.1 3 18V6C3 4.9 3.9 4 5 4ZM5.5 6V18H18.5V6H5.5ZM6.5 16.5L10 12L12.8 14.8L15 12.6L17.5 16.5H6.5ZM8.5 8.2C9.22 8.2 9.8 8.78 9.8 9.5C9.8 10.22 9.22 10.8 8.5 10.8C7.78 10.8 7.2 10.22 7.2 9.5C7.2 8.78 7.78 8.2 8.5 8.2Z"/>"#
            }
            "sparkles" | "sparkle" => include_str!("../assets/icons/sparkle.svg"),
            "mic-2" | "microphone-stage" => include_str!("../assets/icons/microphone-stage.svg"),
            "speaker" => include_str!("../assets/icons/speaker.svg"),
            "speaker-muted" => include_str!("../assets/icons/speaker-muted.svg"),
            "search" => include_str!("../assets/icons/search.svg"),
            "heart" => include_str!("../assets/icons/heart.svg"),
            "heart-fill" => include_str!("../assets/icons/heart-fill.svg"),
            "clock" => include_str!("../assets/icons/clock.svg"),
            "pencil" | "pencil-simple" => include_str!("../assets/icons/pencil-simple.svg"),
            "folder" => include_str!("../assets/icons/folder.svg"),
            "files" => include_str!("../assets/icons/files.svg"),
            "copy" => include_str!("../assets/icons/copy.svg"),
            "file-text" => include_str!("../assets/icons/file-text.svg"),
            "paperclip" => {
                r#"<path d="M17.35 7L17.35 16A5.35 5.35 0 0 1 6.65 16L6.65 7A3.85 3.85 0 0 1 14.35 7L14.35 15A2.35 2.35 0 0 1 9.65 15L9.65 8.5A0.85 0.85 0 0 1 11.35 8.5L11.35 15A0.65 0.65 0 0 0 12.65 15L12.65 7A2.15 2.15 0 0 0 8.35 7L8.35 16A3.65 3.65 0 0 0 15.65 16L15.65 7A0.85 0.85 0 0 1 17.35 7Z"/>"#
            }
            "spotify" | "spotify-logo" => include_str!("../assets/icons/spotify-logo.svg"),
            _ => {
                return Err(Error::new(
                    windows::Win32::Foundation::E_INVALIDARG,
                    "Unknown icon",
                ));
            }
        };
        from_svg(factory, source)
    }
}
pub unsafe fn from_svg(factory: &ID2D1Factory, source: &str) -> Result<ID2D1Geometry> {
    let scale = if source.contains("256") {
        24. / 256.
    } else {
        1.
    };
    unsafe { from_svg_scaled(factory, source, scale) }
}
unsafe fn from_svg_scaled(
    factory: &ID2D1Factory,
    source: &str,
    scale: f64,
) -> Result<ID2D1Geometry> {
    unsafe {
        let mut shapes: Vec<Option<ID2D1Geometry>> = vec![];
        for tag in source.split('<') {
            let geom: Option<ID2D1Geometry> = if tag.starts_with("path ") {
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.SetFillMode(D2D1_FILL_MODE_WINDING);
                let mut current = (0., 0.);
                let mut start = (0., 0.);
                let mut last_control = (0., 0.);
                let mut open = false;
                for parsed in PathParser::from(attr(tag, "d").unwrap_or("")) {
                    let s = parsed.map_err(|e| {
                        Error::new(windows::Win32::Foundation::E_INVALIDARG, e.to_string())
                    })?;
                    match s {
                        S::MoveTo { abs, x, y } => {
                            if open {
                                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                            }
                            current = point(current, abs, x * scale, y * scale);
                            start = current;
                            sink.BeginFigure(v(current), D2D1_FIGURE_BEGIN_FILLED);
                            open = true;
                        }
                        S::LineTo { abs, x, y } => {
                            current = point(current, abs, x * scale, y * scale);
                            sink.AddLine(v(current));
                        }
                        S::HorizontalLineTo { abs, x } => {
                            current.0 = if abs {
                                x * scale
                            } else {
                                current.0 + x * scale
                            };
                            sink.AddLine(v(current));
                        }
                        S::VerticalLineTo { abs, y } => {
                            current.1 = if abs {
                                y * scale
                            } else {
                                current.1 + y * scale
                            };
                            sink.AddLine(v(current));
                        }
                        S::CurveTo {
                            abs,
                            x1,
                            y1,
                            x2,
                            y2,
                            x,
                            y,
                        } => {
                            let a = point(current, abs, x1 * scale, y1 * scale);
                            let b = point(current, abs, x2 * scale, y2 * scale);
                            current = point(current, abs, x * scale, y * scale);
                            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                                point1: v(a),
                                point2: v(b),
                                point3: v(current),
                            });
                            last_control = b;
                        }
                        S::SmoothCurveTo { abs, x2, y2, x, y } => {
                            let a = (
                                2. * current.0 - last_control.0,
                                2. * current.1 - last_control.1,
                            );
                            let b = point(current, abs, x2 * scale, y2 * scale);
                            current = point(current, abs, x * scale, y * scale);
                            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                                point1: v(a),
                                point2: v(b),
                                point3: v(current),
                            });
                            last_control = b;
                        }
                        S::Quadratic { abs, x1, y1, x, y } => {
                            let a = point(current, abs, x1 * scale, y1 * scale);
                            current = point(current, abs, x * scale, y * scale);
                            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                                point1: v(a),
                                point2: v(current),
                            });
                            last_control = a;
                        }
                        S::SmoothQuadratic { abs, x, y } => {
                            let a = (
                                2. * current.0 - last_control.0,
                                2. * current.1 - last_control.1,
                            );
                            current = point(current, abs, x * scale, y * scale);
                            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                                point1: v(a),
                                point2: v(current),
                            });
                            last_control = a;
                        }
                        S::EllipticalArc {
                            abs,
                            rx,
                            ry,
                            x_axis_rotation,
                            large_arc,
                            sweep,
                            x,
                            y,
                        } => {
                            current = point(current, abs, x * scale, y * scale);
                            sink.AddArc(&D2D1_ARC_SEGMENT {
                                point: v(current),
                                size: D2D_SIZE_F {
                                    width: (rx * scale) as f32,
                                    height: (ry * scale) as f32,
                                },
                                rotationAngle: x_axis_rotation as f32,
                                sweepDirection: if sweep {
                                    D2D1_SWEEP_DIRECTION_CLOCKWISE
                                } else {
                                    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                                },
                                arcSize: if large_arc {
                                    D2D1_ARC_SIZE_LARGE
                                } else {
                                    D2D1_ARC_SIZE_SMALL
                                },
                            });
                        }
                        S::ClosePath { .. } => {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            current = start;
                            open = false;
                        }
                    }
                }
                if open {
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                }
                sink.Close()?;
                Some(path.cast()?)
            } else if tag.starts_with("polygon ") {
                let coordinates: Vec<f32> = attr(tag, "points")
                    .unwrap_or("")
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse::<f32>().ok().map(|c| c * scale as f32))
                    .collect();
                if coordinates.len() < 6 || !coordinates.len().is_multiple_of(2) {
                    return Err(Error::new(
                        windows::Win32::Foundation::E_INVALIDARG,
                        "Invalid polygon",
                    ));
                }
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.SetFillMode(D2D1_FILL_MODE_WINDING);
                sink.BeginFigure(
                    Vector2 {
                        X: coordinates[0],
                        Y: coordinates[1],
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                for pair in coordinates[2..].as_chunks::<2>().0 {
                    sink.AddLine(Vector2 {
                        X: pair[0],
                        Y: pair[1],
                    });
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                Some(path.cast()?)
            } else if tag.starts_with("circle ") {
                let sc = scale as f32;
                Some(
                    factory
                        .CreateEllipseGeometry(&D2D1_ELLIPSE {
                            point: Vector2 {
                                X: n(tag, "cx") * sc,
                                Y: n(tag, "cy") * sc,
                            },
                            radiusX: n(tag, "r") * sc,
                            radiusY: n(tag, "r") * sc,
                        })?
                        .cast()?,
                )
            } else if tag.starts_with("line ") {
                let sc = scale as f32;
                let path = factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(
                    Vector2 {
                        X: n(tag, "x1") * sc,
                        Y: n(tag, "y1") * sc,
                    },
                    D2D1_FIGURE_BEGIN_HOLLOW,
                );
                sink.AddLine(Vector2 {
                    X: n(tag, "x2") * sc,
                    Y: n(tag, "y2") * sc,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                Some(path.cast()?)
            } else if tag.starts_with("rect ") {
                let sc = scale as f32;
                Some(
                    factory
                        .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: n(tag, "x") * sc,
                                top: n(tag, "y") * sc,
                                right: (n(tag, "x") + n(tag, "width")) * sc,
                                bottom: (n(tag, "y") + n(tag, "height")) * sc,
                            },
                            radiusX: n(tag, "rx") * sc,
                            radiusY: n(tag, "rx") * sc,
                        })?
                        .cast()?,
                )
            } else {
                None
            };
            if let Some(g) = geom {
                shapes.push(Some(g));
            }
        }
        factory
            .CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &shapes)?
            .cast()
    }
}
fn point(p: (f64, f64), abs: bool, x: f64, y: f64) -> (f64, f64) {
    if abs { (x, y) } else { (p.0 + x, p.1 + y) }
}
fn v(p: (f64, f64)) -> Vector2 {
    Vector2 {
        X: p.0 as f32,
        Y: p.1 as f32,
    }
}
fn attr<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let pattern = format!(" {key}=\"");
    let start = s.find(&pattern)? + pattern.len();
    s[start..].split('"').next()
}
fn n(s: &str, key: &str) -> f32 {
    attr(s, key).and_then(|n| n.parse().ok()).unwrap_or(0.)
}
