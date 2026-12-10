//! Cover art, previews, thumbnails and file icons.
use super::*;

impl Canvas {
    pub fn cover(&self, key: &str, bytes: &[u8], x: f32, y: f32, size: f32) -> Result<()> {
        self.cover_rect(key, bytes, (x, y, size, size), 10.)
    }
    pub fn cover_rect(
        &self,
        key: &str,
        bytes: &[u8],
        b: (f32, f32, f32, f32),
        radius: f32,
    ) -> Result<()> {
        unsafe {
            let (x, y, w, h) = b;
            let mut cache = self.cover_cache.borrow_mut();
            if cache.as_ref().is_none_or(|(old, _, _, _)| old != key) {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let source = crate::artwork::source(bytes, 160)?;
                let bitmap = self.target.CreateBitmapFromWicBitmap(&source, None)?;
                let size = bitmap.GetSize();
                let brush = self.target.CreateBitmapBrush(
                    Some(&bitmap),
                    Some(&D2D1_BITMAP_BRUSH_PROPERTIES {
                        extendModeX: D2D1_EXTEND_MODE_CLAMP,
                        extendModeY: D2D1_EXTEND_MODE_CLAMP,
                        interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    }),
                    None,
                )?;
                *cache = Some((key.into(), brush, size.width.max(1.), size.height.max(1.)));
            }
            if let Some((_, brush, bw, bh)) = &*cache {
                brush.SetTransform(&Matrix3x2 {
                    M11: w / *bw,
                    M22: h / *bh,
                    M31: x,
                    M32: y,
                    ..Default::default()
                });
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    brush,
                );
            }
            Ok(())
        }
    }
    pub(super) unsafe fn preview_bitmap(
        &self,
        image: &crate::artwork::PreviewImage,
    ) -> Result<ID2D1Bitmap> {
        unsafe {
            self.target.CreateBitmap(
                D2D_SIZE_U {
                    width: image.width,
                    height: image.height,
                },
                Some(image.pixels.as_ptr().cast()),
                image.width * 4,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                },
            )
        }
    }
    pub fn attachment_thumbnail(
        &self,
        key: &str,
        bytes: &[u8],
        (x, y, size): (f32, f32, f32),
    ) -> Result<()> {
        unsafe {
            let mut cache = self.file_icons.borrow_mut();
            if !cache.iter().any(|(name, _)| name == key) {
                let source = crate::artwork::source(bytes, 44)?;
                let bitmap = self.target.CreateBitmapFromWicBitmap(&source, None)?;
                if cache.len() >= 12 {
                    cache.pop_front();
                }
                cache.push_back((key.into(), bitmap));
            }
            if let Some((_, bitmap)) = cache.iter().find(|(name, _)| name == key) {
                self.target.DrawBitmap(
                    bitmap,
                    Some(&rect(x, y, size, size)),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
            Ok(())
        }
    }
    pub fn file_icon(
        &self,
        path: &str,
        image: &crate::artwork::PreviewImage,
        (x, y, size): (f32, f32, f32),
    ) -> Result<()> {
        unsafe {
            let mut cache = self.file_icons.borrow_mut();
            let index = match cache.iter().position(|(key, _)| key == path) {
                Some(index) => index,
                None => {
                    let bitmap = self.preview_bitmap(image)?;
                    if cache.len() >= 12 {
                        cache.pop_front();
                    }
                    cache.push_back((path.into(), bitmap));
                    cache.len() - 1
                }
            };
            let bitmap = &cache[index].1;
            self.target.DrawBitmap(
                bitmap,
                Some(&rect(x, y, size, size)),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            Ok(())
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn image_preview(
        &self,
        key: &str,
        image: &crate::artwork::PreviewImage,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Result<()> {
        unsafe {
            let mut cache = self.preview_cache.borrow_mut();
            if cache.as_ref().is_none_or(|(old, _)| old != key) {
                *cache = Some((key.into(), self.preview_bitmap(image)?));
            }
            if let Some((_, bitmap)) = &*cache {
                let mask: ID2D1Geometry = factory()?
                    .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: radius,
                        radiusY: radius,
                    })?
                    .cast()?;
                let mut parameters = D2D1_LAYER_PARAMETERS {
                    contentBounds: rect(x, y, w, h),
                    geometricMask: std::mem::ManuallyDrop::new(Some(mask)),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2 {
                        M11: 1.,
                        M22: 1.,
                        ..Default::default()
                    },
                    opacity: 1.,
                    ..Default::default()
                };
                self.target.PushLayer(&parameters, None);
                let scale = (w / image.width as f32).min(h / image.height as f32);
                let iw = image.width as f32 * scale;
                let ih = image.height as f32 * scale;
                self.target.DrawBitmap(
                    bitmap,
                    Some(&rect(x + (w - iw) / 2., y + (h - ih) / 2., iw, ih)),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
                self.target.PopLayer();
                std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
            }
            Ok(())
        }
    }
}
