use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::{HashMap, VecDeque},
    path::Path,
};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{Direct2D::Common::*, Direct2D::*, DirectWrite::*, Dxgi::Common::*, Imaging::*},
        System::Com::*,
    },
    core::*,
};
use windows_numerics::{Matrix3x2, Vector2};
pub(super) const DESIGN_CENTERED: u8 = 5;
mod design;
mod eyes;
mod glass;
mod glow;
mod glyphs;
mod images;
#[cfg(test)]
#[path = "mascot/render.rs"]
mod mascot_render;
mod shapes;
mod text;
mod water;
mod wave;
thread_local! {static FACTORY:OnceCell<ID2D1Factory>=const{OnceCell::new()};static FONTS:OnceCell<IDWriteFontCollection>=const{OnceCell::new()};static ICONS:RefCell<HashMap<&'static str,ID2D1Geometry>>=RefCell::new(HashMap::new());}
thread_local! {
    static MOON_SHAPE: OnceCell<ID2D1Geometry> = const { OnceCell::new() };
    static CHARACTER_SHAPE: OnceCell<ID2D1Geometry> = const { OnceCell::new() };
}
unsafe fn factory() -> Result<ID2D1Factory> {
    FACTORY.with(|cell| {
        if let Some(f) = cell.get() {
            return Ok(f.clone());
        }
        let f: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let _ = cell.set(f.clone());
        Ok(f)
    })
}
unsafe fn fonts(write: &IDWriteFactory) -> Result<IDWriteFontCollection> {
    FONTS.with(|cell| {
        if let Some(f) = cell.get() {
            return Ok(f.clone());
        }
        unsafe {
            let advanced: IDWriteFactory5 = write.cast()?;
            let builder = advanced.CreateFontSetBuilder()?;
            let root = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.join("fonts")))
                .filter(|p| p.exists())
                .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts"));
            for name in ["Medium", "SemiBold", "Bold"] {
                let path = root.join(format!("PlusJakartaSans-{name}.ttf"));
                let file = write.CreateFontFileReference(
                    &HSTRING::from(path.to_string_lossy().as_ref()),
                    None,
                )?;
                builder.AddFontFile(&file)?;
            }
            let collection: IDWriteFontCollection = advanced
                .CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?
                .cast()?;
            let _ = cell.set(collection.clone());
            Ok(collection)
        }
    })
}
struct KaraokeLayout {
    text: String,
    width: u32,
    style: (u16, u16, u8),
    scroll: bool,
    layout: IDWriteTextLayout,
}
#[derive(Clone, Copy, PartialEq)]
pub struct ShellOutline {
    pub floating: f32,
    pub width: f32,
    pub height: f32,
    pub shape: f32,
    pub radius: f32,
    pub offset: f32,
}
pub struct Canvas {
    target: ID2D1RenderTarget,
    write: IDWriteFactory,
    fonts: IDWriteFontCollection,
    formats: RefCell<HashMap<(u16, bool, u8), IDWriteTextFormat>>,
    design_formats: RefCell<HashMap<(u16, u16, u8), IDWriteTextFormat>>,
    karaoke_layout: RefCell<VecDeque<KaraokeLayout>>,
    #[allow(clippy::type_complexity)]
    design_measurements: RefCell<std::collections::VecDeque<(String, u16, u16, u16, u8, f32, f32)>>,
    design_assets: RefCell<HashMap<&'static str, ID2D1Bitmap>>,
    lyric_glow_brushes: RefCell<Option<([u32; 3], [ID2D1RadialGradientBrush; 3])>>,
    #[cfg(test)]
    mascot_art: RefCell<Option<mascot_render::Art>>,
    bitmap: Option<IWICBitmap>,
    dpi: crate::dpi::Scale,
    width: u32,
    height: u32,
    presented: Cell<bool>,
    cover_cache: RefCell<Option<(String, ID2D1BitmapBrush, f32, f32)>>,
    preview_cache: RefCell<Option<(String, ID2D1Bitmap)>>,
    file_icons: RefCell<std::collections::VecDeque<(String, ID2D1Bitmap)>>,
    solid_brush: ID2D1SolidColorBrush,
    tabular: Option<IDWriteTypography>,
    stroke: ID2D1StrokeStyle,
    glass_motion: Cell<bool>,
    icon_scale: Cell<f32>,
    interaction_pressed: Cell<bool>,
    interaction_pointer: Cell<(f32, f32)>,
    shell_mask: RefCell<Option<(ShellOutline, ID2D1Geometry)>>,
    shell_layer: Cell<bool>,
    #[allow(clippy::type_complexity)]
    glass_states: RefCell<HashMap<(i32, i32, i32, i32, u8), crate::motion::Tween>>,
}
impl Canvas {
    pub fn height(&self) -> u32 {
        self.height
    }
    pub unsafe fn resize_shell(&mut self, width: u32, height: u32) -> Result<()> {
        // Width changes keep the existing recreation path because they change layout.
        let previous = unsafe { self.target.GetPixelSize() };
        if width != previous.width || height == 0 {
            return Err(Error::new(
                windows::Win32::Foundation::E_INVALIDARG,
                "Shell layout size changed",
            ));
        }
        if height != previous.height {
            unsafe {
                self.target
                    .cast::<ID2D1HwndRenderTarget>()?
                    .Resize(&D2D_SIZE_U { width, height })?;
            }
            self.height = self.dpi.dip(height as i32) as u32;
            self.presented.set(false);
            if self.height == crate::layout::COMPACT_BUFFER_HEIGHT {
                // Keep text formats and static UI assets warm to avoid hover-frame hitches;
                // only drop large expanded-only caches.
                self.karaoke_layout.borrow_mut().clear();
                self.design_measurements.borrow_mut().clear();
                self.lyric_glow_brushes.borrow_mut().take();
                self.preview_cache.borrow_mut().take();
                self.file_icons.borrow_mut().clear();
                let now = std::time::Instant::now();
                self.glass_states
                    .borrow_mut()
                    .retain(|_, value| value.active(now));
            }
        }
        Ok(())
    }
    pub unsafe fn new(
        hwnd: HWND,
        width: u32,
        height: u32,
        alpha: bool,
        dpi: crate::dpi::Scale,
    ) -> Result<Self> {
        unsafe {
            let target = factory()?
                .CreateHwndRenderTarget(
                    &D2D1_RENDER_TARGET_PROPERTIES {
                        r#type: if std::env::args().any(|a| a == "--hardware-render") {
                            D2D1_RENDER_TARGET_TYPE_DEFAULT
                        } else {
                            D2D1_RENDER_TARGET_TYPE_SOFTWARE
                        },
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: if alpha {
                                D2D1_ALPHA_MODE_PREMULTIPLIED
                            } else {
                                D2D1_ALPHA_MODE_IGNORE
                            },
                        },
                        dpiX: dpi.dpi(),
                        dpiY: dpi.dpi(),
                        ..Default::default()
                    },
                    &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                        hwnd,
                        pixelSize: D2D_SIZE_U { width, height },
                        presentOptions: D2D1_PRESENT_OPTIONS_RETAIN_CONTENTS,
                    },
                )?
                .cast()?;
            Self::from_target(target, None, width, height, dpi)
        }
    }
    pub unsafe fn image(width: u32, height: u32) -> Result<Self> {
        unsafe { Self::image_at_dpi(width, height, crate::dpi::Scale::STANDARD) }
    }
    pub unsafe fn image_at_dpi(width: u32, height: u32, dpi: crate::dpi::Scale) -> Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = wic.CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let target = factory()?.CreateWicBitmapRenderTarget(
                &bitmap,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: dpi.dpi(),
                    dpiY: dpi.dpi(),
                    ..Default::default()
                },
            )?;
            Self::from_target(target, Some(bitmap), width, height, dpi)
        }
    }
    unsafe fn from_target(
        target: ID2D1RenderTarget,
        bitmap: Option<IWICBitmap>,
        width: u32,
        height: u32,
        dpi: crate::dpi::Scale,
    ) -> Result<Self> {
        unsafe {
            crate::trace("canvas: text factory");
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            crate::trace("canvas: fonts");
            let fonts = fonts(&write)?;
            crate::trace("canvas: ready");
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            // Seed the retained backing surface before any region is exposed or copied.
            target.BeginDraw();
            target.Clear(Some(&color(0x090a0c)));
            target.EndDraw(None, None)?;
            let solid_brush = target.CreateSolidColorBrush(&color(0xffffff), None)?;
            let tabular = write.CreateTypography().ok().inspect(|t| {
                let _ = t.AddFontFeature(DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                });
            });
            Ok(Self {
                target,
                write,
                fonts,
                formats: RefCell::new(HashMap::new()),
                design_formats: RefCell::new(HashMap::new()),
                karaoke_layout: RefCell::new(VecDeque::new()),
                design_measurements: RefCell::new(std::collections::VecDeque::new()),
                design_assets: RefCell::new(HashMap::new()),
                lyric_glow_brushes: RefCell::new(None),
                #[cfg(test)]
                mascot_art: RefCell::new(None),
                presented: Cell::new(false),
                glass_motion: Cell::new(false),
                icon_scale: Cell::new(1.),
                glass_states: RefCell::new(HashMap::new()),
                interaction_pressed: Cell::new(false),
                interaction_pointer: Cell::new((-1., -1.)),
                shell_mask: RefCell::new(None),
                shell_layer: Cell::new(false),
                cover_cache: RefCell::new(None),
                preview_cache: RefCell::new(None),
                file_icons: RefCell::new(std::collections::VecDeque::new()),
                solid_brush,
                tabular,
                stroke: factory()?.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        ..Default::default()
                    },
                    None,
                )?,
                bitmap,
                dpi,
                width: dpi.dip(width as i32) as u32,
                height: dpi.dip(height as i32) as u32,
            })
        }
    }
    unsafe fn brush(&self, c: u32) -> Result<ID2D1SolidColorBrush> {
        unsafe {
            self.solid_brush.SetColor(&color(c));
            Ok(self.solid_brush.clone())
        }
    }
    pub fn release_preview(&self) {
        self.preview_cache.borrow_mut().take();
        self.file_icons.borrow_mut().clear();
    }
    #[expect(dead_code, reason = "Legacy selected rect")]
    pub fn selected_rect(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe {
            if let Ok(stops) = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(0x30ffffff),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(0x18ffffff),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) && let Ok(brush) = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: x, Y: y },
                    endPoint: Vector2 { X: x + w, Y: y + h },
                },
                None,
                &stops,
            ) {
                let radius = (w * 0.25).clamp(7., 10.);
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &brush,
                );
            }
        }
    }
    pub unsafe fn snapshot(&self) -> Result<ID2D1Bitmap> {
        if !self.presented.get() {
            return Err(Error::new(
                windows::Win32::Foundation::E_UNEXPECTED,
                "No frame has been presented",
            ));
        }
        unsafe {
            let bitmap = self.target.CreateBitmap(
                self.target.GetPixelSize(),
                None,
                0,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: self.target.GetPixelFormat(),
                    dpiX: self.dpi.dpi(),
                    dpiY: self.dpi.dpi(),
                },
            )?;
            bitmap.CopyFromRenderTarget(None, &self.target, None)?;
            Ok(bitmap)
        }
    }
    pub fn has_frame(&self) -> bool {
        self.presented.get()
    }
    pub unsafe fn overlay(
        &self,
        bitmap: &ID2D1Bitmap,
        opacity: f32,
        shell: bool,
        drift: f32,
        content_left: f32,
    ) {
        unsafe {
            let x = if shell { 0. } else { content_left };
            let y = if shell { 0. } else { 14. };
            let size = bitmap.GetSize();
            let width = (self.width as f32).min(size.width) - x;
            let height = (self.height as f32).min(size.height) - y;
            if width <= 0. || height <= 0. {
                return;
            }
            let bounds = rect(x, y, width, height);
            self.target
                .PushAxisAlignedClip(&bounds, D2D1_ANTIALIAS_MODE_ALIASED);
            let destination = rect(x, y + drift, width, height);
            self.target.DrawBitmap(
                bitmap,
                Some(&destination),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                Some(&bounds),
            );
            self.target.PopAxisAlignedClip();
        }
    }
    pub fn clip_scroll(&self, x: f32, y: f32, w: f32, h: f32, scroll: f32) {
        unsafe {
            self.target
                .PushAxisAlignedClip(&rect(x, y, w, h), D2D1_ANTIALIAS_MODE_ALIASED);
            self.target.SetTransform(&Matrix3x2 {
                M11: 1.,
                M22: 1.,
                M32: -scroll,
                ..Default::default()
            });
        }
    }
    pub fn end_clip(&self) {
        unsafe {
            self.target.SetTransform(&Matrix3x2 {
                M11: 1.,
                M22: 1.,
                ..Default::default()
            });
            self.target.PopAxisAlignedClip();
        }
    }
}
// Opaque material colours. Glass highlights are applied as a separate layer.
pub(crate) const FOCUS_FILL: u32 = 0x3b2633;
pub(crate) const WATER_FILL: u32 = 0x262626;
pub(crate) const TASK_FILL: u32 = 0x1b2521;
#[cfg(test)]
pub(crate) const TASK_PROGRESS_FILL: u32 = 0xff76e48b;
pub(crate) const TASK_ACCENT: u32 = 0x75d6a0;
pub(crate) const ASSISTANT_FILL: u32 = 0x1b2b47;
pub(crate) const ASSISTANT_ACCENT: u32 = 0x7ba4f2;
pub(crate) const SHELF_FILL: u32 = 0x443621;
fn material_fill(accent: Option<u32>) -> u32 {
    match accent.map(|c| c & 0xffffff) {
        Some(0xfa5f5f | 0xe0858c | 0xe0a3b0 | 0xe6a3af | 0xe88b4f | 0xff9317 | FOCUS_FILL) => {
            FOCUS_FILL
        }
        Some(0x818cf8 | 0x9da9d8 | 0xa5b4fc | 0xb89ee8) => 0x382d4c,
        Some(ASSISTANT_FILL | ASSISTANT_ACCENT) => ASSISTANT_FILL,
        Some(0x5fe0fa | 0x3de8ff | 0x38bdf8 | 0x5cb8d1 | WATER_FILL) => WATER_FILL,
        Some(0x5ffa88 | 0x59daa2 | TASK_FILL | TASK_ACCENT) => TASK_FILL,
        Some(0x75e6ba) => 0x19302a,
        Some(0xf59e0b | 0xfbbf24 | 0xeec16c | 0xe5a95c | SHELF_FILL) => SHELF_FILL,
        _ => 0x1b2228,
    }
}
fn material_accent(accent: Option<u32>) -> u32 {
    match material_fill(accent) {
        FOCUS_FILL => 0xe6a3af,
        WATER_FILL => 0x5cb8d1,
        TASK_FILL => TASK_ACCENT,
        ASSISTANT_FILL => ASSISTANT_ACCENT,
        0x19302a => 0x75e6ba,
        SHELF_FILL => 0xe5a95c,
        0x382d4c => 0xb89ee8,
        _ => 0xffffff,
    }
}
pub fn palette(theme: usize) -> [u32; 3] {
    match theme {
        1 => [0x303a39, 0x252e2c, 0x171e1c],
        2 => [0x3a3531, 0x2c2825, 0x1b1917],
        _ => [0x2e3135, 0x222529, 0x141619],
    }
}
pub(crate) fn compact_glass_alpha(opacity: u8) -> f32 {
    let t = (f32::from(opacity.max(51) - 51) / (255. - 51.)).clamp(0., 1.);
    0.26 + 0.30 * t
}
pub(super) fn wave_front_color(primary: u32) -> u32 {
    crate::motion::mix(primary, 0xffffff, 0.32)
}
fn color(hex: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 255) as f32 / 255.,
        g: ((hex >> 8) & 255) as f32 / 255.,
        b: (hex & 255) as f32 / 255.,
        a: if hex >> 24 == 0 {
            1.
        } else {
            (hex >> 24) as f32 / 255.
        },
    }
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

pub fn wave_height(x: f64, span: f64, phase: f64, back: bool) -> f64 {
    if span <= 0. {
        return 0.;
    }
    let head = (x / 18.).clamp(0., 1.);
    let tail = ((span - x) / 18.).clamp(0., 1.);
    let envelope = head * head * (3. - 2. * head) * tail * tail * (3. - 2. * tail);
    let (w1, w2, w3, shift, a, b, c) = if back {
        (180., 280., 420., 1.3, 0.65, 0.4, 0.22)
    } else {
        (150., 240., 360., 0., 0.75, 0.48, 0.28)
    };
    let tau = std::f64::consts::TAU;
    12. * if back { 0.88 } else { 1. }
        * (0.54
            + 0.25 * (tau * x / w1 - phase * a - shift).sin()
            + 0.13 * (tau * x / w2 - phase * b - shift * 0.6 + 1.1).sin()
            + 0.08 * (tau * x / w3 - phase * c + 2.2).cos())
        .max(0.)
        * envelope
}
#[cfg(test)]
mod tests;
