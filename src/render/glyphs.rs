//! SVG icons, labels and contours.
use super::*;

impl Canvas {
    pub fn draw_contour(&self, width: f32, height: f32, p: f32, radius: f32, offset: f32, c: u32) {
        unsafe {
            let pts = crate::layout::contour(width, height, p, radius);
            if pts.len() < 3 {
                return;
            }
            if let Ok(path) = factory().and_then(|f| f.CreatePathGeometry())
                && let Ok(sink) = path.Open()
            {
                // Stroke starts at pts[1] (w, 0.) and follows shoulders, sides, and bottom,
                // leaving the top screen bezel (y=0) flush without an artificial line.
                sink.BeginFigure(
                    Vector2 {
                        X: pts[1].0 + offset,
                        Y: pts[1].1,
                    },
                    D2D1_FIGURE_BEGIN_HOLLOW,
                );
                for pt in &pts[2..] {
                    sink.AddLine(Vector2 {
                        X: pt.0 + offset,
                        Y: pt.1,
                    });
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok()
                    && let Ok(brush) = self.brush(c)
                {
                    self.target.DrawGeometry(&path, &brush, 1.0, None);
                }
            }
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Drawing text includes its bounds and typography"
    )]
    pub(super) unsafe fn label(
        &self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        bold: bool,
        c: u32,
        align: u8,
    ) {
        unsafe {
            let key = ((size * 10.) as u16, bold, align);
            let mut formats = self.formats.borrow_mut();
            if let std::collections::hash_map::Entry::Vacant(entry) = formats.entry(key)
                && let Ok(f) = self.write.CreateTextFormat(
                    w!("Plus Jakarta Sans"),
                    &self.fonts,
                    if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_MEDIUM
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("id-ID"),
                )
            {
                let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = f.SetTextAlignment(if align == 1 {
                    DWRITE_TEXT_ALIGNMENT_CENTER
                } else {
                    DWRITE_TEXT_ALIGNMENT_LEADING
                });
                if let Ok(sign) = self.write.CreateEllipsisTrimmingSign(&f) {
                    let _ = f.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &sign,
                    );
                }
                entry.insert(f);
            }
            if let (Some(format), Ok(brush)) = (formats.get(&key), self.brush(c)) {
                let chars: Vec<u16> = text.encode_utf16().collect();
                self.target.DrawText(
                    &chars,
                    format,
                    &rect(x, y, w, size * 1.8),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }
    }
    pub fn icon(&self, name: &'static str, x: f32, y: f32, size: f32, color: u32) {
        unsafe { self.draw_icon(name, x, y, size, color) }
    }
    pub(super) unsafe fn draw_icon(&self, name: &'static str, x: f32, y: f32, size: f32, ink: u32) {
        unsafe {
            let result = ICONS.with(|icons| -> Result<ID2D1Geometry> {
                if let Some(g) = icons.borrow().get(name) {
                    return Ok(g.clone());
                }
                let g = crate::icons::outline(&factory()?, name)?;
                icons.borrow_mut().insert(name, g.clone());
                Ok(g)
            });
            if let (Ok(g), Ok(b)) = (result, self.brush(ink)) {
                let full_scale = size / 24.;
                let scale = full_scale * self.icon_scale.get();
                let (x, y) = if scale != full_scale
                    && let Ok(ink) = g.GetBounds(None)
                {
                    let inset = (full_scale - scale) / 2.;
                    (
                        x + (ink.left + ink.right) * inset,
                        y + (ink.top + ink.bottom) * inset,
                    )
                } else {
                    (x, y)
                };
                let mut transform = Matrix3x2 {
                    M11: scale,
                    M12: 0.,
                    M21: 0.,
                    M22: scale,
                    M31: x,
                    M32: y,
                };
                let mut previous = Matrix3x2::default();
                self.target.GetTransform(&mut previous);
                transform.M11 = scale * previous.M11;
                transform.M12 = scale * previous.M12;
                transform.M21 = scale * previous.M21;
                transform.M22 = scale * previous.M22;
                transform.M31 = x * previous.M11 + y * previous.M21 + previous.M31;
                transform.M32 = x * previous.M12 + y * previous.M22 + previous.M32;
                self.target.SetTransform(&transform);
                self.target.FillGeometry(&g, &b, None);

                self.target.SetTransform(&previous);
            }
        }
    }
    pub fn icon_centered(&self, name: &'static str, bounds: (f32, f32, f32, f32), size: f32) {
        self.icon_centered_tinted(name, bounds, size, 0xffffff)
    }
    pub fn icon_centered_tinted(
        &self,
        name: &'static str,
        bounds: (f32, f32, f32, f32),
        size: f32,
        tint: u32,
    ) {
        unsafe {
            let geometry = ICONS.with(|icons| -> Result<ID2D1Geometry> {
                if let Some(g) = icons.borrow().get(name) {
                    return Ok(g.clone());
                }
                let g = crate::icons::outline(&factory()?, name)?;
                icons.borrow_mut().insert(name, g.clone());
                Ok(g)
            });
            if let Ok(g) = geometry
                && let Ok(ink) = g.GetBounds(None)
            {
                let scale = size / 24.;
                self.draw_icon(
                    name,
                    bounds.0 + bounds.2 / 2. - (ink.left + ink.right) * 0.5 * scale,
                    bounds.1 + bounds.3 / 2. - (ink.top + ink.bottom) * 0.5 * scale,
                    size,
                    tint,
                );
            }
        }
    }
    pub fn icon_filled(&self, name: &'static str, x: f32, y: f32, size: f32, color: u32) {
        let actual_name = match name {
            "heart" => "heart-fill",
            other => other,
        };
        self.icon(actual_name, x, y, size, color);
    }
    pub unsafe fn save_bmp(&self, path: &Path) -> Result<()> {
        unsafe {
            let Some(bitmap) = &self.bitmap else {
                return Err(Error::new(
                    windows::Win32::Foundation::E_FAIL,
                    "Image target required",
                ));
            };
            let D2D_SIZE_U { width, height } = self.target.GetPixelSize();
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            bitmap.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
            let mut file = Vec::with_capacity(54 + pixels.len());
            file.extend_from_slice(b"BM");
            file.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
            file.extend_from_slice(&[0u8; 4]);
            file.extend_from_slice(&54u32.to_le_bytes());
            file.extend_from_slice(&40u32.to_le_bytes());
            file.extend_from_slice(&(width as i32).to_le_bytes());
            file.extend_from_slice(&(-(height as i32)).to_le_bytes());
            file.extend_from_slice(&1u16.to_le_bytes());
            file.extend_from_slice(&32u16.to_le_bytes());
            file.extend_from_slice(&[0u8; 24]);
            file.extend_from_slice(&pixels);
            std::fs::write(path, file)
                .map_err(|e| Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))
        }
    }
}
