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
#[cfg(test)]
#[path = "mascot/render.rs"]
mod mascot_render;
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
    unsafe fn glass_finish(&self, bounds: (f32, f32, f32, f32), radius: f32, hover: f32) {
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
    unsafe fn fill_compact_glass_body(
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
    unsafe fn draw_liquid_rim_strokes(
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
    unsafe fn fill_palette(&self, colors: [u32; 3], gradient_height: u32) {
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
    unsafe fn preview_bitmap(&self, image: &crate::artwork::PreviewImage) -> Result<ID2D1Bitmap> {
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
    #[allow(clippy::too_many_arguments)]
    pub fn water_bottle(
        &self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        fraction: f32,
        seconds: f64,
        moving: bool,
    ) {
        unsafe {
            let cap_w = (width * 0.40).clamp(28., 36.);
            let cap_h = 9.0;
            let neck_w = (width * 0.28).clamp(20., 26.);
            let neck_h = 7.0;
            let body_x = x;
            let body_y = y + cap_h + neck_h;
            let body_w = width;
            let body_h = height - (cap_h + neck_h);
            let top_r = 14.0f32;
            let bot_r = 6.0f32;
            let k_top = 0.552_284_8 * top_r;
            let k_bot = 0.552_284_8 * bot_r;

            let cap_x = x + (width - cap_w) * 0.5;
            let cap_y = y;
            let neck_x = x + (width - neck_w) * 0.5;
            let neck_y = y + cap_h;

            self.rect(cap_x, cap_y, cap_w, cap_h, 3.0, 0x222e38);
            self.outline(cap_x, cap_y, cap_w, cap_h, 3.0, 0x3d4f5e);
            self.rect(cap_x + 3., cap_y + 1., cap_w - 6., 1.0, 0.5, 0x48ffffff);
            self.rect(
                cap_x + cap_w * 0.3 - 0.5,
                cap_y + 3.,
                1.0,
                4.0,
                0.5,
                0x364654,
            );
            self.rect(
                cap_x + cap_w * 0.5 - 0.5,
                cap_y + 3.,
                1.0,
                4.0,
                0.5,
                0x364654,
            );
            self.rect(
                cap_x + cap_w * 0.7 - 0.5,
                cap_y + 3.,
                1.0,
                4.0,
                0.5,
                0x364654,
            );

            self.rect(neck_x, neck_y, neck_w, neck_h, 2.0, 0x0c1822);
            self.outline(neck_x, neck_y, neck_w, neck_h, 2.0, 0x1f3647);
            self.rect(neck_x + 2., neck_y + 1., 1.5, neck_h - 2., 0.75, 0x20ffffff);

            let mut opt_body_path = None;
            if let Ok(bp) = factory().and_then(|f| f.CreatePathGeometry())
                && let Ok(bsink) = bp.Open()
            {
                bsink.BeginFigure(
                    Vector2 {
                        X: body_x + top_r,
                        Y: body_y,
                    },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                bsink.AddLine(Vector2 {
                    X: body_x + body_w - top_r,
                    Y: body_y,
                });
                bsink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: Vector2 {
                        X: body_x + body_w - top_r + k_top,
                        Y: body_y,
                    },
                    point2: Vector2 {
                        X: body_x + body_w,
                        Y: body_y + top_r - k_top,
                    },
                    point3: Vector2 {
                        X: body_x + body_w,
                        Y: body_y + top_r,
                    },
                });
                bsink.AddLine(Vector2 {
                    X: body_x + body_w,
                    Y: body_y + body_h - bot_r,
                });
                bsink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: Vector2 {
                        X: body_x + body_w,
                        Y: body_y + body_h - bot_r + k_bot,
                    },
                    point2: Vector2 {
                        X: body_x + body_w - bot_r + k_bot,
                        Y: body_y + body_h,
                    },
                    point3: Vector2 {
                        X: body_x + body_w - bot_r,
                        Y: body_y + body_h,
                    },
                });
                bsink.AddLine(Vector2 {
                    X: body_x + bot_r,
                    Y: body_y + body_h,
                });
                bsink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: Vector2 {
                        X: body_x + bot_r - k_bot,
                        Y: body_y + body_h,
                    },
                    point2: Vector2 {
                        X: body_x,
                        Y: body_y + body_h - bot_r + k_bot,
                    },
                    point3: Vector2 {
                        X: body_x,
                        Y: body_y + body_h - bot_r,
                    },
                });
                bsink.AddLine(Vector2 {
                    X: body_x,
                    Y: body_y + top_r,
                });
                bsink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: Vector2 {
                        X: body_x,
                        Y: body_y + top_r - k_top,
                    },
                    point2: Vector2 {
                        X: body_x + top_r - k_top,
                        Y: body_y,
                    },
                    point3: Vector2 {
                        X: body_x + top_r,
                        Y: body_y,
                    },
                });
                bsink.EndFigure(D2D1_FIGURE_END_CLOSED);
                if bsink.Close().is_ok() {
                    if let Ok(dark_glass) = self.brush(0x09141d) {
                        self.target.FillGeometry(&bp, &dark_glass, None);
                    }
                    opt_body_path = Some(bp);
                }
            }

            // Fill liquid directly without an offscreen surface allocation.
            let inner_inset = 2.5;
            let inner_x = body_x + inner_inset;
            let inner_y = body_y + inner_inset;
            let inner_w = body_w - inner_inset * 2.0;
            let inner_h = body_h - inner_inset * 2.0;

            let frac = fraction.clamp(0.0, 1.0);
            if frac > 0.002 {
                let liquid_bottom = inner_y + inner_h;
                let fill_h = ((inner_h - 4.0) * frac).max(2.0);
                let surface_y = liquid_bottom - fill_h;
                let liquid_r = 4.0f32.min(fill_h * 0.5);
                let k_liq = 0.552_284_8 * liquid_r;

                let phase = if moving { seconds * 3.0 } else { 0.0 };
                let count = 28;

                // Layer 0: Back wave with curved bottom corners
                if let Ok(path) = factory().and_then(|f| f.CreatePathGeometry())
                    && let Ok(sink) = path.Open()
                {
                    sink.BeginFigure(
                        Vector2 {
                            X: inner_x,
                            Y: surface_y,
                        },
                        D2D1_FIGURE_BEGIN_FILLED,
                    );
                    for i in 0..=count {
                        let px = inner_w * i as f32 / count as f32;
                        let angle = px as f64 * 0.13 + phase * 0.85;
                        let wave_h = (angle.sin() * 2.8) as f32;
                        sink.AddLine(Vector2 {
                            X: inner_x + px,
                            Y: surface_y + wave_h,
                        });
                    }
                    if fill_h >= liquid_r {
                        sink.AddLine(Vector2 {
                            X: inner_x + inner_w,
                            Y: liquid_bottom - liquid_r,
                        });
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: Vector2 {
                                X: inner_x + inner_w,
                                Y: liquid_bottom - liquid_r + k_liq,
                            },
                            point2: Vector2 {
                                X: inner_x + inner_w - liquid_r + k_liq,
                                Y: liquid_bottom,
                            },
                            point3: Vector2 {
                                X: inner_x + inner_w - liquid_r,
                                Y: liquid_bottom,
                            },
                        });
                        sink.AddLine(Vector2 {
                            X: inner_x + liquid_r,
                            Y: liquid_bottom,
                        });
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: Vector2 {
                                X: inner_x + liquid_r - k_liq,
                                Y: liquid_bottom,
                            },
                            point2: Vector2 {
                                X: inner_x,
                                Y: liquid_bottom - liquid_r + k_liq,
                            },
                            point3: Vector2 {
                                X: inner_x,
                                Y: liquid_bottom - liquid_r,
                            },
                        });
                    } else {
                        sink.AddLine(Vector2 {
                            X: inner_x + inner_w,
                            Y: liquid_bottom,
                        });
                        sink.AddLine(Vector2 {
                            X: inner_x,
                            Y: liquid_bottom,
                        });
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    if sink.Close().is_ok()
                        && let Ok(wave_brush) = self.brush(0x703de8ff)
                    {
                        self.target.FillGeometry(&path, &wave_brush, None);
                    }
                }

                // Layer 1: Front wave + deep liquid base with flat bottom
                if let Ok(path) = factory().and_then(|f| f.CreatePathGeometry())
                    && let Ok(sink) = path.Open()
                {
                    sink.BeginFigure(
                        Vector2 {
                            X: inner_x,
                            Y: surface_y,
                        },
                        D2D1_FIGURE_BEGIN_FILLED,
                    );
                    let mut crest_points = [Vector2::default(); 29];
                    for i in 0..=count {
                        let px = inner_w * i as f32 / count as f32;
                        let angle = px as f64 * 0.17 - phase * 1.15 + 1.6;
                        let wave_h = (angle.sin() * 2.4) as f32;
                        let pt = Vector2 {
                            X: inner_x + px,
                            Y: surface_y + wave_h,
                        };
                        sink.AddLine(pt);
                        if i < crest_points.len() {
                            crest_points[i] = pt;
                        }
                    }
                    if fill_h >= liquid_r {
                        sink.AddLine(Vector2 {
                            X: inner_x + inner_w,
                            Y: liquid_bottom - liquid_r,
                        });
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: Vector2 {
                                X: inner_x + inner_w,
                                Y: liquid_bottom - liquid_r + k_liq,
                            },
                            point2: Vector2 {
                                X: inner_x + inner_w - liquid_r + k_liq,
                                Y: liquid_bottom,
                            },
                            point3: Vector2 {
                                X: inner_x + inner_w - liquid_r,
                                Y: liquid_bottom,
                            },
                        });
                        sink.AddLine(Vector2 {
                            X: inner_x + liquid_r,
                            Y: liquid_bottom,
                        });
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: Vector2 {
                                X: inner_x + liquid_r - k_liq,
                                Y: liquid_bottom,
                            },
                            point2: Vector2 {
                                X: inner_x,
                                Y: liquid_bottom - liquid_r + k_liq,
                            },
                            point3: Vector2 {
                                X: inner_x,
                                Y: liquid_bottom - liquid_r,
                            },
                        });
                    } else {
                        sink.AddLine(Vector2 {
                            X: inner_x + inner_w,
                            Y: liquid_bottom,
                        });
                        sink.AddLine(Vector2 {
                            X: inner_x,
                            Y: liquid_bottom,
                        });
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    if sink.Close().is_ok()
                        && let Ok(wave_brush) = self.brush(0xe83de8ff)
                    {
                        self.target.FillGeometry(&path, &wave_brush, None);
                    }

                    // Surface crest stroke
                    if let Ok(crest_path) = factory().and_then(|f| f.CreatePathGeometry())
                        && let Ok(crest_sink) = crest_path.Open()
                    {
                        crest_sink.BeginFigure(crest_points[0], D2D1_FIGURE_BEGIN_HOLLOW);
                        for &pt in crest_points.iter().skip(1) {
                            crest_sink.AddLine(pt);
                        }
                        crest_sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        if crest_sink.Close().is_ok()
                            && let Ok(crest_brush) = self.brush(0xffffffff)
                        {
                            self.target
                                .DrawGeometry(&crest_path, &crest_brush, 2.0, None);
                        }
                    }
                }

                // Micro-bubbles rising
                if fill_h > 14.0 && moving {
                    let bubbles = [
                        (0.22f32, 18.0f64, 0.0f64, 1.8f32),
                        (0.50f32, 26.0f64, 2.3f64, 1.4f32),
                        (0.74f32, 21.0f64, 4.2f64, 2.2f32),
                        (0.38f32, 23.0f64, 1.2f64, 1.5f32),
                    ];
                    for &(x_ratio, speed, seed, radius) in &bubbles {
                        let travel = (fill_h - 8.0).max(4.0) as f64;
                        let progress = ((seconds * speed + seed * 20.0) % travel) as f32;
                        let by = liquid_bottom - 4.0 - progress;
                        let wobble = ((seconds * 2.4 + seed).sin() * 2.2) as f32;
                        let bx = inner_x + 6.0 + (inner_w - 12.0) * x_ratio + wobble;
                        if by > surface_y + 4.0 && by < liquid_bottom - 2.0 {
                            self.ellipse(
                                bx - radius,
                                by - radius,
                                radius * 2.0,
                                radius * 2.0,
                                0xc03de8ff,
                            );
                            self.ellipse(
                                bx - radius * 0.4,
                                by - radius * 0.4,
                                0.8,
                                0.8,
                                0xffffffff,
                            );
                        }
                    }
                }
            }

            // 5. Specular cylindrical glass reflections
            self.rect(
                body_x + 6.0,
                body_y + top_r,
                3.0,
                body_h - top_r - bot_r - 6.0,
                1.5,
                0x22ffffff,
            );
            self.rect(
                body_x + 11.0,
                body_y + top_r + 6.0,
                1.2,
                body_h - top_r - bot_r - 18.0,
                0.6,
                0x10ffffff,
            );
            self.rect(
                body_x + body_w - 7.0,
                body_y + top_r + 4.0,
                1.5,
                body_h - top_r - bot_r - 12.0,
                0.75,
                0x12ffffff,
            );
            self.rect(
                body_x + top_r,
                body_y + 1.5,
                body_w - top_r * 2.0,
                1.0,
                0.5,
                0x25ffffff,
            );

            // 6. Base boot reinforcement (stable tumbler base)
            let boot_h = 7.0f32;
            let boot_y = body_y + body_h - boot_h;
            self.rect(body_x + 1.0, boot_y, body_w - 2.0, boot_h, 4.0, 0x14202b);
            self.outline(body_x + 1.0, boot_y, body_w - 2.0, boot_h, 4.0, 0x1e3242);
            self.rect(
                body_x + 8.0,
                body_y + body_h - 2.0,
                body_w - 16.0,
                1.0,
                0.5,
                0x15ffffff,
            );

            // 7. Outer bottle glass outline
            if let Some(bp) = opt_body_path
                && let Ok(outline_brush) = self.brush(0x203c4f)
            {
                self.target.DrawGeometry(&bp, &outline_brush, 1.0, None);
            }
            self.rect(
                body_x + top_r,
                body_y,
                body_w - top_r * 2.0,
                1.0,
                0.5,
                0x403de8ff,
            );
        }
    }
    pub(super) unsafe fn finish_shell_clip(&self) {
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
    pub(super) fn polyline(&self, points: &[(f32, f32)], weight: f32, c: u32) -> Result<()> {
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
    pub fn presence_eyes(&self, b: (f32, f32, f32, f32), pose: crate::mascot::EyePose) {
        unsafe {
            let moon = MOON_SHAPE.with(|cell| -> Result<ID2D1Geometry> {
                if let Some(geometry) = cell.get() {
                    return Ok(geometry.clone());
                }
                let geometry = crate::icons::from_svg(
                    &factory()?,
                    include_str!("../assets/branding/crescent-moon.svg"),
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
                    include_str!("../assets/branding/crescent-character.svg"),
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
    #[expect(
        clippy::too_many_arguments,
        reason = "Drawing text includes its bounds and typography"
    )]
    pub fn text(&self, text: &str, x: f32, y: f32, w: f32, size: f32, bold: bool, c: u32) {
        unsafe { self.label(text, x, y, w, size, bold, c, 0) }
    }
    pub fn design_asset(
        &self,
        name: &'static str,
        bytes: &[u8],
        b: (f32, f32, f32, f32),
    ) -> Result<()> {
        unsafe {
            let mut assets = self.design_assets.borrow_mut();
            if !assets.contains_key(name) {
                let source = crate::artwork::source_native(bytes)?;
                assets.insert(name, self.target.CreateBitmapFromWicBitmap(&source, None)?);
            }
            let mut previous = Matrix3x2::default();
            self.target.GetTransform(&mut previous);
            if matches!(name, "calendar-next" | "media-next") {
                self.target.SetTransform(&Matrix3x2 {
                    M11: -previous.M11,
                    M22: if name == "media-next" {
                        previous.M22
                    } else {
                        -previous.M22
                    },
                    M31: previous.M31 + (2. * b.0 + b.2) * previous.M11,
                    M32: if name == "media-next" {
                        previous.M32
                    } else {
                        previous.M32 + 2. * b.1 + b.3
                    },
                    ..Default::default()
                });
            }
            if name == "fire" {
                let brush = self.brush(0xffffff)?;
                let antialias = self.target.GetAntialiasMode();
                self.target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
                self.target.FillOpacityMask(
                    &assets[name],
                    &brush,
                    D2D1_OPACITY_MASK_CONTENT_GRAPHICS,
                    Some(&rect(b.0, b.1, b.2, b.3)),
                    None,
                );
                self.target.SetAntialiasMode(antialias);
            } else {
                self.target.DrawBitmap(
                    &assets[name],
                    Some(&rect(b.0, b.1, b.2, b.3)),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
            if matches!(name, "calendar-next" | "media-next") {
                self.target.SetTransform(&previous);
            }
            Ok(())
        }
    }
    pub fn design_scale(&self, scale: f32) {
        self.design_transform(scale, 0.);
    }
    pub fn design_transform(&self, scale: f32, offset: f32) {
        self.design_transform_y(scale, offset, 0.)
    }
    pub fn design_transform_y(&self, scale: f32, offset: f32, y: f32) {
        unsafe {
            self.target.SetTransform(&Matrix3x2 {
                M11: scale,
                M22: 1.,
                M31: offset,
                M32: y,
                ..Default::default()
            });
        }
    }
    unsafe fn design_format(&self, style: (f32, u16, u8)) -> Result<IDWriteTextFormat> {
        unsafe {
            let (size, weight, align) = style;
            let key = ((size * 10.) as u16, weight, align);
            let mut formats = self.design_formats.borrow_mut();
            if let Some(format) = formats.get(&key) {
                return Ok(format.clone());
            }
            let f = self.write.CreateTextFormat(
                w!("Plus Jakarta Sans"),
                &self.fonts,
                DWRITE_FONT_WEIGHT(weight as i32),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("id-ID"),
            )?;
            f.SetWordWrapping(if matches!(align, 2 | 3) {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })?;
            f.SetTextAlignment(match align {
                1 | 2 | DESIGN_CENTERED => DWRITE_TEXT_ALIGNMENT_CENTER,
                4 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            })?;
            if align == DESIGN_CENTERED {
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            }
            f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * 1.5, size * 1.1)?;
            if let Ok(sign) = self.write.CreateEllipsisTrimmingSign(&f) {
                let _ = f.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &sign,
                );
            }
            formats.insert(key, f.clone());
            Ok(f)
        }
    }
    pub fn design_measure(&self, text: &str, width: f32, style: (f32, u16, u8)) -> (f32, f32) {
        unsafe {
            let wk = (width * 10.).round() as u16;
            let sk = (style.0 * 10.).round() as u16;
            if let Some(value) =
                self.design_measurements.borrow().iter().find(|v| {
                    v.0 == text && v.1 == wk && v.2 == sk && v.3 == style.1 && v.4 == style.2
                })
            {
                return (value.5, value.6);
            }
            let measured = (|| -> Result<(f32, f32)> {
                let format = self.design_format(style)?;
                let chars: Vec<u16> = text.encode_utf16().collect();
                let layout = self.tabular_layout(&chars, &format, width.max(1.), 10000.)?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                Ok((
                    metrics.widthIncludingTrailingWhitespace,
                    metrics.height.max(style.0 * 1.5),
                ))
            })()
            .unwrap_or((width, style.0 * 1.5));
            if text.len() <= 4096 {
                let mut cache = self.design_measurements.borrow_mut();
                if cache.len() >= 128 {
                    cache.pop_front();
                }
                cache.push_back((
                    text.into(),
                    wk,
                    sk,
                    style.1,
                    style.2,
                    measured.0,
                    measured.1,
                ));
            }
            measured
        }
    }
    pub fn push_design_clip(&self, b: (f32, f32, f32, f32)) {
        unsafe {
            self.target
                .PushAxisAlignedClip(&rect(b.0, b.1, b.2, b.3), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }
    pub fn pop_design_clip(&self) {
        unsafe {
            self.target.PopAxisAlignedClip();
        }
    }
    pub fn push_design_opacity(&self, b: (f32, f32, f32, f32), opacity: f32) {
        let parameters = D2D1_LAYER_PARAMETERS {
            contentBounds: rect(b.0, b.1, b.2, b.3),
            maskTransform: Matrix3x2 {
                M11: 1.,
                M22: 1.,
                ..Default::default()
            },
            opacity,
            ..Default::default()
        };
        unsafe { self.target.PushLayer(&parameters, None) };
    }
    pub fn pop_design_opacity(&self) {
        unsafe { self.target.PopLayer() };
    }
    pub fn design_karaoke(
        &self,
        line: &crate::lyrics::Line,
        timing: (f64, f64),
        b: (f32, f32, f32, f32),
        style: (f32, u16, u8),
        scroll: bool,
        opacity: f32,
    ) {
        let alpha = (opacity.clamp(0., 1.) * 255.).round() as u32;
        if alpha == 0 || line.text.is_empty() {
            return;
        }
        let tint = |rgb: u32| (alpha << 24) | rgb;
        unsafe {
            let width_key = (b.2 * 10.).round() as u32;
            let style_key = ((style.0 * 10.) as u16, style.1, style.2);
            let layout = (|| -> Result<IDWriteTextLayout> {
                let mut cache = self.karaoke_layout.borrow_mut();
                if let Some(index) = cache.iter().position(|old| {
                    old.text == line.text
                        && old.width == width_key
                        && old.style == style_key
                        && old.scroll == scroll
                }) && let Some(old) = cache.remove(index)
                {
                    let layout = old.layout.clone();
                    cache.push_front(old);
                    return Ok(layout);
                }
                let format =
                    self.design_format((style.0, style.1, if scroll { 0 } else { style.2 }))?;
                let layout = self.write.CreateTextLayout(
                    &line.text.encode_utf16().collect::<Vec<_>>(),
                    &format,
                    if scroll { 10000. } else { b.2.max(1.) },
                    10000.,
                )?;
                if cache.len() == 2 {
                    cache.pop_back();
                }
                cache.push_front(KaraokeLayout {
                    text: line.text.clone(),
                    width: width_key,
                    style: style_key,
                    scroll,
                    layout: layout.clone(),
                });
                Ok(layout)
            })();
            let Ok(layout) = layout else {
                self.design_text(&line.text, b, style, tint(0xffffff));
                return;
            };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_err() {
                return;
            }
            let count = line.text.encode_utf16().count() as u32;
            let units = line.sung_units(timing.0, timing.1).clamp(0., count as f32);
            let mut hit = DWRITE_HIT_TEST_METRICS::default();
            let (mut caret_x, mut caret_y) = (0., 0.);
            if layout
                .HitTestTextPosition(
                    (units.floor() as u32).min(count.saturating_sub(1)),
                    false,
                    &mut caret_x,
                    &mut caret_y,
                    &mut hit,
                )
                .is_err()
            {
                return;
            }
            let fraction =
                ((units - hit.textPosition as f32) / hit.length.max(1) as f32).clamp(0., 1.);
            let caret = hit.left + hit.width * fraction;
            let offset = if scroll {
                crate::layout::karaoke_scroll(caret, metrics.widthIncludingTrailingWhitespace, b.2)
            } else {
                0.
            };
            let center = if scroll && matches!(style.2, 1 | 2) {
                ((b.2 - metrics.widthIncludingTrailingWhitespace) / 2.).max(0.)
            } else {
                0.
            };
            let origin = windows_numerics::Vector2 {
                X: b.0 + center - offset,
                Y: b.1,
            };
            self.push_design_clip(b);
            let unsung_ink = if scroll { 0xadb8c6 } else { 0x828b98 };
            if let Ok(brush) = self.brush(tint(unsung_ink)) {
                self.target
                    .DrawTextLayout(origin, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            if units > 0.
                && let Ok(brush) = self.brush(tint(0xffffff))
            {
                let mut regions = Vec::new();
                if hit.textPosition > 0 {
                    let mut needed = 0;
                    let _ = layout.HitTestTextRange(0, hit.textPosition, 0., 0., None, &mut needed);
                    if needed <= 256 {
                        regions.resize(needed as usize, DWRITE_HIT_TEST_METRICS::default());
                        if layout
                            .HitTestTextRange(
                                0,
                                hit.textPosition,
                                0.,
                                0.,
                                Some(&mut regions),
                                &mut needed,
                            )
                            .is_err()
                        {
                            regions.clear();
                        }
                    }
                }
                if fraction > 0. {
                    hit.width *= fraction;
                    regions.push(hit);
                }
                for region in regions {
                    self.push_design_clip((
                        origin.X + region.left,
                        origin.Y + region.top,
                        region.width,
                        region.height,
                    ));
                    self.target.DrawTextLayout(
                        origin,
                        &layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                    self.pop_design_clip();
                }
            }
            self.pop_design_clip();
        }
    }
    unsafe fn tabular_layout(
        &self,
        text: &[u16],
        format: &IDWriteTextFormat,
        w: f32,
        h: f32,
    ) -> Result<IDWriteTextLayout> {
        unsafe {
            let layout = self
                .write
                .CreateTextLayout(text, format, w.max(1.), h.max(1.))?;
            if let Some(typography) = &self.tabular {
                let _ = layout.SetTypography(
                    typography,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: text.len() as u32,
                    },
                );
            }
            Ok(layout)
        }
    }
    pub fn design_text(
        &self,
        text: &str,
        b: (f32, f32, f32, f32),
        style: (f32, u16, u8),
        ink: u32,
    ) {
        unsafe {
            let wide: Vec<u16> = text.encode_utf16().collect();
            if let (Ok(format), Ok(brush)) = (self.design_format(style), self.brush(ink)) {
                if text.bytes().any(|byte| byte.is_ascii_digit())
                    && let Ok(layout) = self.tabular_layout(&wide, &format, b.2, b.3)
                {
                    self.target.DrawTextLayout(
                        Vector2 { X: b.0, Y: b.1 },
                        &layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                } else {
                    self.target.DrawText(
                        &wide,
                        &format,
                        &rect(b.0, b.1, b.2, b.3),
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
        }
    }
    pub fn design_glass_clock(&self, text: &str, bounds: (f32, f32, f32, f32)) {
        self.design_glass_clock_sized(text, bounds, 36.);
    }
    pub fn design_glass_clock_sized(&self, text: &str, bounds: (f32, f32, f32, f32), size: f32) {
        unsafe {
            let Ok(format) = self.design_format((size, 600, 0)) else {
                return;
            };
            let text = text.encode_utf16().collect::<Vec<_>>();
            let (x, y, w, h) = bounds;
            let layout = self.tabular_layout(&text, &format, w, h).ok();
            // Subpixel rim and shallow lower bevel belong to the glyphs only;
            // the clock has no glow or translucent rectangular backdrop.
            for (dx, dy, ink) in [(-0.45, -0.45, 0x58ffffff), (0.55, 0.7, 0x80363840)] {
                if let Ok(brush) = self.brush(ink) {
                    if let Some(layout) = &layout {
                        self.target.DrawTextLayout(
                            Vector2 {
                                X: x + dx,
                                Y: y + dy,
                            },
                            layout,
                            &brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    } else {
                        self.target.DrawText(
                            &text,
                            &format,
                            &rect(x + dx, y + dy, w, h),
                            &brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }
            }
            let compact_clock = size <= 24.5;
            let stops = self.target.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(if compact_clock { 0xfafcff } else { 0xf4f7fb }),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.4,
                        color: color(if compact_clock { 0xd4dde8 } else { 0xa8b0bb }),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.48,
                        color: color(if compact_clock { 0xf1f5fa } else { 0xe3e8ee }),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.57,
                        color: color(if compact_clock { 0xc0cad7 } else { 0x919ba8 }),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(if compact_clock { 0xaab6c5 } else { 0x737d8b }),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            );
            if let Ok(stops) = stops
                && let Ok(brush) = self.target.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 { X: x, Y: y + 12. },
                        endPoint: Vector2 {
                            X: x + 18.,
                            Y: y + 43.,
                        },
                    },
                    None,
                    &stops,
                )
            {
                if let Some(layout) = &layout {
                    self.target.DrawTextLayout(
                        Vector2 { X: x, Y: y },
                        layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                } else {
                    self.target.DrawText(
                        &text,
                        &format,
                        &rect(x, y, w, h),
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
        }
    }
    pub fn liquid_level(&self, b: (f32, f32, f32, f32), fraction: f32, seconds: f32, ink: u32) {
        unsafe {
            let (x, y, w, h) = b;
            let radius = if h < 100. { 11. } else { 30. };
            if fraction >= 0.999 {
                self.rect(x, y, w, h, radius, ink);
                return;
            }
            let mask: ID2D1Geometry = match factory()
                .and_then(|f| {
                    f.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                        rect: rect(x, y, w, h),
                        radiusX: radius,
                        radiusY: radius,
                    })
                })
                .and_then(|m| m.cast())
            {
                Ok(m) => m,
                Err(_) => return,
            };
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
            let level = y + h * (1. - fraction.clamp(0., 1.));
            let mut points = Vec::with_capacity(35);
            points.push((x, y + h));
            for i in 0..=32 {
                let xx = i as f32 / 32.;
                points.push((
                    x + w * xx,
                    level
                        + ((xx * 18. + seconds * 2.).sin() + (xx * 47. - seconds * 1.4).sin())
                            * 1.1,
                ));
            }
            points.push((x + w, y + h));
            self.polygon(&points, ink);
            self.target.PopLayer();
            std::mem::ManuallyDrop::drop(&mut parameters.geometricMask);
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Drawing text includes its bounds and typography"
    )]
    pub fn center(&self, text: &str, x: f32, y: f32, w: f32, size: f32, bold: bool, c: u32) {
        unsafe { self.label(text, x, y, w, size, bold, c, 1) }
    }
    pub fn measure_text(&self, text: &str, size: f32, bold: bool) -> f32 {
        unsafe {
            let key = ((size * 10.) as u16, bold, 2);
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
                let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                entry.insert(f);
            }
            if let Some(format) = formats.get(&key) {
                let chars: Vec<u16> = text.encode_utf16().collect();
                if let Ok(layout) = self
                    .write
                    .CreateTextLayout(&chars, format, 10000., size * 2.)
                {
                    let mut metrics = DWRITE_TEXT_METRICS::default();
                    if layout.GetMetrics(&mut metrics).is_ok() {
                        return metrics.width;
                    }
                }
            }
            text.chars().count() as f32 * size * 0.6
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Drawing marquee text includes bounds, typography and animation phase"
    )]
    pub fn marquee(
        &self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        bold: bool,
        c: u32,
        elapsed_sec: f64,
    ) {
        unsafe {
            let text_w = self.measure_text(text, size, bold);
            if text_w <= w {
                self.center(text, x, y, w, size, bold, c);
                return;
            }
            let overflow = text_w - w;
            let pause_start = 1.8;
            let pause_end = 1.4;
            let speed = 36.0;
            let scroll_duration = (overflow as f64 + 18.0) / speed;
            let reset_duration = 0.8;
            let total_cycle = pause_start + scroll_duration + pause_end + reset_duration;
            let phase = elapsed_sec % total_cycle;

            let offset = if phase < pause_start {
                0.0
            } else if phase < pause_start + scroll_duration {
                let progress = ((phase - pause_start) / scroll_duration) as f32;
                progress * (overflow + 18.0)
            } else if phase < pause_start + scroll_duration + pause_end {
                overflow + 18.0
            } else {
                let r =
                    ((phase - (pause_start + scroll_duration + pause_end)) / reset_duration) as f32;
                (overflow + 18.0) * (1.0 - crate::motion::ease(r))
            };

            self.target.PushAxisAlignedClip(
                &rect(x, y - 2., w, size * 2. + 4.),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );

            let key = ((size * 10.) as u16, bold, 2);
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
                let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                entry.insert(f);
            }
            if let (Some(format), Ok(brush)) = (formats.get(&key), self.brush(c)) {
                let chars: Vec<u16> = text.encode_utf16().collect();
                self.target.DrawText(
                    &chars,
                    format,
                    &rect(x - offset, y, text_w + 32., size * 1.8),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            self.target.PopAxisAlignedClip();
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Drawing marquee text includes bounds, typography and animation phase"
    )]
    pub fn marquee_left(
        &self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        bold: bool,
        c: u32,
        elapsed_sec: f64,
    ) {
        unsafe {
            let text_w = self.measure_text(text, size, bold);
            if text_w <= w {
                self.text(text, x, y, w, size, bold, c);
                return;
            }
            let overflow = text_w - w;
            let pause_start = 1.8;
            let pause_end = 1.4;
            let speed = 36.0;
            let scroll_duration = (overflow as f64 + 18.0) / speed;
            let reset_duration = 0.8;
            let total_cycle = pause_start + scroll_duration + pause_end + reset_duration;
            let phase = elapsed_sec % total_cycle;

            let offset = if phase < pause_start {
                0.0
            } else if phase < pause_start + scroll_duration {
                let progress = ((phase - pause_start) / scroll_duration) as f32;
                progress * (overflow + 18.0)
            } else if phase < pause_start + scroll_duration + pause_end {
                overflow + 18.0
            } else {
                let r =
                    ((phase - (pause_start + scroll_duration + pause_end)) / reset_duration) as f32;
                (overflow + 18.0) * (1.0 - crate::motion::ease(r))
            };

            self.target.PushAxisAlignedClip(
                &rect(x, y - 2., w, size * 2. + 4.),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );

            let key = ((size * 10.) as u16, bold, 2);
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
                let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                entry.insert(f);
            }
            if let (Some(format), Ok(brush)) = (formats.get(&key), self.brush(c)) {
                let chars: Vec<u16> = text.encode_utf16().collect();
                self.target.DrawText(
                    &chars,
                    format,
                    &rect(x - offset, y, text_w + 32., size * 1.8),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            self.target.PopAxisAlignedClip();
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "Drawing lyric scroll text includes bounds, typography and progress"
    )]
    pub fn lyric_scroll(
        &self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        bold: bool,
        c: u32,
        line_progress: f32,
    ) {
        unsafe {
            let text_w = self.measure_text(text, size, bold);
            let progress = line_progress.clamp(0.0, 1.0);
            let active_c = c;
            let inactive_c = 0x525c68;

            let key = ((size * 10.) as u16, bold, 2);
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
                let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                entry.insert(f);
            }

            let Some(format) = formats.get(&key) else {
                return;
            };
            let chars: Vec<u16> = text.encode_utf16().collect();

            if text_w <= w {
                // 1. Draw entire line in dimmed unplayed color
                if let Ok(brush) = self.brush(inactive_c) {
                    self.target.DrawText(
                        &chars,
                        format,
                        &rect(x, y, text_w + 32., size * 1.8),
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                // 2. Overlay sung portion in crisp active color with clipping
                if progress > 0.001
                    && let Ok(brush) = self.brush(active_c)
                {
                    let active_w = text_w * progress;
                    self.target.PushAxisAlignedClip(
                        &rect(x, y - 2., active_w, size * 2. + 4.),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                    self.target.DrawText(
                        &chars,
                        format,
                        &rect(x, y, text_w + 32., size * 1.8),
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                    self.target.PopAxisAlignedClip();
                }
                return;
            }

            let overflow = text_w - w;
            let offset = if progress < 0.10 {
                0.0
            } else if progress < 0.90 {
                let p = (progress - 0.10) / (0.90 - 0.10);
                crate::motion::ease(p) * (overflow + 14.0)
            } else {
                overflow + 14.0
            };

            self.target.PushAxisAlignedClip(
                &rect(x, y - 2., w, size * 2. + 4.),
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );

            // 1. Draw entire scrolled text in dimmed unplayed color
            if let Ok(brush) = self.brush(inactive_c) {
                self.target.DrawText(
                    &chars,
                    format,
                    &rect(x - offset, y, text_w + 32., size * 1.8),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            // 2. Overlay sung portion in crisp active color with clip
            if progress > 0.001
                && let Ok(brush) = self.brush(active_c)
            {
                let sweep_w = (text_w * progress - offset).clamp(0.0, w);
                if sweep_w > 0.0 {
                    self.target.PushAxisAlignedClip(
                        &rect(x, y - 2., sweep_w, size * 2. + 4.),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    );
                    self.target.DrawText(
                        &chars,
                        format,
                        &rect(x - offset, y, text_w + 32., size * 1.8),
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                    self.target.PopAxisAlignedClip();
                }
            }

            self.target.PopAxisAlignedClip();
        }
    }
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
    unsafe fn label(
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
    unsafe fn draw_icon(&self, name: &'static str, x: f32, y: f32, size: f32, ink: u32) {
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
