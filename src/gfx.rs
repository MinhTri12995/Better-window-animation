//! Direct2D drawing into Windows.UI.Composition surfaces. DWM does the compositing, so idle cost is nil.
use std::{cell::RefCell, collections::HashMap};
use windows::{
    core::*, Foundation::Size, Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat},
    UI::Composition::{Desktop::DesktopWindowTarget, *},
    Win32::{
        Foundation::*, Graphics::{Direct2D::{Common::*, *}, Direct3D::*, Direct3D11::*, DirectWrite::*, Dxgi::{Common::*, IDXGIDevice, IDXGIDevice3}},
        System::WinRT::Composition::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

pub type Rgba = [f32; 4];
pub const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
pub const ACCENT: Rgba = [0.36, 0.68, 1.0, 1.0];
pub const fn white(a: f32) -> Rgba { [1.0, 1.0, 1.0, a] }
pub const fn black(a: f32) -> Rgba { [0.0, 0.0, 0.0, a] }

#[derive(Debug)]
pub struct Image { pub w: u32, pub h: u32, pub px: Vec<u8> }

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center, Right }

pub struct Gfx { d2d: ID2D1Device, d3d: ID3D11Device,
    pub comp: Compositor,
    dev: CompositionGraphicsDevice,
    dw: IDWriteFactory,
    fmts: RefCell<HashMap<(u32, i32, bool, u8), IDWriteTextFormat>>,
    pub s: f32,
}

pub fn v3(x: f32, y: f32) -> Vector3 { Vector3 { x, y, z: 0.0 } }
pub fn v2(x: f32, y: f32) -> Vector2 { Vector2 { x, y } }

impl Gfx {
    pub fn new(s: f32) -> Result<Gfx> {
        unsafe {
            let mut d3d = None;
            // Drawing is rare and small, DWM moves the finished pictures on the GPU. The software renderer keeps
            // the graphics driver out of this process: 30 MB instead of 72, and the discrete card stays asleep.
            let warp = std::env::var_os("LUMEN_GPU").is_none();
            for t in if warp { [D3D_DRIVER_TYPE_WARP, D3D_DRIVER_TYPE_HARDWARE] } else { [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] } {
                if D3D11CreateDevice(None, t, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None).is_ok() { break; }
            }
            let d3d: ID3D11Device = d3d.ok_or(Error::from(E_FAIL))?;
            let d2d = D2D1CreateDevice(&d3d.cast::<IDXGIDevice>()?, None)?;
            let comp = Compositor::new()?;
            let dev = comp.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d2d)?;
            Ok(Gfx { d2d, d3d, comp, dev, dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?, fmts: Default::default(), s })
        }
    }

    /// Hands back what drawing left behind. A card is several megabytes of pictures that nobody looks at once it is closed.
    pub fn trim(&self) { unsafe { self.d2d.ClearResources(0); if let Ok(d) = self.d3d.cast::<IDXGIDevice3>() { d.Trim(); } } }

    pub fn target(&self, h: HWND) -> Result<(DesktopWindowTarget, ContainerVisual)> {
        unsafe {
            let t = self.comp.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, true)?;
            let root = self.comp.CreateContainerVisual()?;
            root.SetScale(Vector3 { x: self.s, y: self.s, z: 1.0 })?;
            t.SetRoot(&root)?;
            Ok((t, root))
        }
    }

    /// A sprite `w` x `h` (in dips) with its own surface, drawn by `f` in dips.
    pub fn sprite(&self, w: f32, h: f32, f: impl FnOnce(&Cv)) -> Result<SpriteVisual> {
        let v = self.comp.CreateSpriteVisual()?;
        self.paint(&v, w, h, 1.0, f)?;
        Ok(v)
    }

    /// `over` renders at a higher resolution than shown, for visuals that get magnified.
    pub fn paint(&self, v: &SpriteVisual, w: f32, h: f32, over: f32, f: impl FnOnce(&Cv)) -> Result<()> {
        let sf = self.surface(w, h, over, f)?;
        let b = self.comp.CreateSurfaceBrushWithSurface(&sf)?;
        b.SetStretch(CompositionStretch::Fill)?;
        v.SetBrush(&b)?;
        v.SetSize(v2(w, h))
    }

    pub fn surface(&self, w: f32, h: f32, over: f32, f: impl FnOnce(&Cv)) -> Result<CompositionDrawingSurface> {
        let k = self.s * over;
        let size = Size { Width: (w * k).round().max(1.0), Height: (h * k).round().max(1.0) };
        let sf = self.dev.CreateDrawingSurface(size, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)?;
        self.redraw(&sf, k, f)?;
        Ok(sf)
    }

    pub fn redraw(&self, sf: &CompositionDrawingSurface, k: f32, f: impl FnOnce(&Cv)) -> Result<()> {
        unsafe {
            let it: ICompositionDrawingSurfaceInterop = sf.cast()?;
            let mut o = POINT::default();
            let dc: ID2D1DeviceContext = it.BeginDraw(None, &mut o)?;
            dc.SetDpi(96.0, 96.0);
            dc.SetTransform(&Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: o.x as f32, m32: o.y as f32 });
            dc.Clear(Some(&col(black(0.0))));
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            f(&Cv { dc: dc.clone(), g: self });
            it.EndDraw()
        }
    }

    fn fmt(&self, size: f32, weight: i32, icon: bool, al: Align) -> IDWriteTextFormat {
        let key = ((size * 10.0) as u32, weight, icon, al as u8);
        self.fmts.borrow_mut().entry(key).or_insert_with(|| unsafe {
            let fam = if icon { w!("Segoe Fluent Icons") } else { w!("Segoe UI Variable Text") };
            let f = self.dw.CreateTextFormat(fam, None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("vi-vn")).unwrap();
            let _ = f.SetTextAlignment(match al { Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING, Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER, Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING });
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            if let Ok(sign) = self.dw.CreateEllipsisTrimmingSign(&f) {
                let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign);
            }
            f
        }).clone()
    }

    pub fn measure(&self, t: &str, size: f32, weight: i32) -> f32 {
        unsafe {
            let u: Vec<u16> = t.encode_utf16().collect();
            let mut m = DWRITE_TEXT_METRICS::default();
            if let Ok(l) = self.dw.CreateTextLayout(&u, &self.fmt(size, weight, false, Align::Left), 4000.0, 100.0) { let _ = l.GetMetrics(&mut m); }
            m.widthIncludingTrailingWhitespace.ceil()
        }
    }

    /// Lets the compositor play a movement that was worked out ahead.
    pub fn play(v: &Visual, what: &str, l: &[f32]) -> Result<()> {
        let c = v.Compositor()?;
        let (k, line) = (c.CreateScalarKeyFrameAnimation()?, c.CreateLinearEasingFunction()?);
        let n = (l.len() - 1).max(1) as f32;
        for (i, x) in l.iter().enumerate() { k.InsertKeyFrameWithEasingFunction(i as f32 / n, *x, &line)?; }
        k.SetDuration(windows::Foundation::TimeSpan { duration: (crate::motion::lasts(l) * 1e7).max(10_000.0) as i64 })?;
        v.StartAnimation(&HSTRING::from(what), &k)
    }

    /// Frosted wallpaper with rounded corners; falls back to a plain dark fill where DWM refuses.
    pub fn glass(&self, w: f32, h: f32, r: f32) -> Result<(SpriteVisual, RectangleClip)> {
        let v = self.comp.CreateSpriteVisual()?;
        match self.comp.TryCreateBlurredWallpaperBackdropBrush() {
            Ok(b) => v.SetBrush(&b)?,
            Err(_) => v.SetBrush(&self.comp.CreateColorBrushWithColor(windows::UI::Color { A: 235, R: 28, G: 28, B: 32 })?)?,
        }
        v.SetSize(v2(w, h))?;
        let rr = v2(r, r);
        let c = self.comp.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, rr, rr, rr, rr)?;
        v.SetClip(&c)?;
        Ok((v, c))
    }

    /// Tint, hairline and soft shadow around a rounded rect, stretchable without distortion. `m` is the shadow margin.
    pub fn frame(&self, r: f32, m: f32, tint: Rgba) -> Result<SpriteVisual> {
        let e = (r + m).ceil();
        let sz = e * 2.0 + 4.0;
        let sf = self.surface(sz, sz, 1.0, |c| {
            let n = m as i32;
            for i in (1..n).rev() {
                let k = i as f32;
                let a = 0.030 * (1.0 - k / m).powi(2);
                c.stroke(m - k, m - k + 3.0, sz - 2.0 * (m - k), sz - 2.0 * (m - k), r + k, 2.0, black(a * 2.0));
            }
            c.fill(m, m, sz - 2.0 * m, sz - 2.0 * m, r, tint);
            c.stroke(m + 0.5, m + 0.5, sz - 2.0 * m - 1.0, sz - 2.0 * m - 1.0, r - 0.5, 1.0, white(0.16));
        })?;
        let b = self.comp.CreateSurfaceBrushWithSurface(&sf)?;
        b.SetStretch(CompositionStretch::Fill)?;
        let n = self.comp.CreateNineGridBrush()?;
        n.SetInsets(e * self.s)?;
        n.SetInsetScales(1.0 / self.s)?;
        n.SetSource(&b)?;
        let v = self.comp.CreateSpriteVisual()?;
        v.SetBrush(&n)?;
        Ok(v)
    }
}

pub fn col(c: Rgba) -> D2D1_COLOR_F { D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] } }

pub struct Cv<'a> { pub dc: ID2D1DeviceContext, g: &'a Gfx }

impl Cv<'_> {
    fn br(&self, c: Rgba) -> ID2D1SolidColorBrush { unsafe { self.dc.CreateSolidColorBrush(&col(c), None).unwrap() } }
    fn rr(x: f32, y: f32, w: f32, h: f32, r: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r }
    }
    pub fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) { unsafe { self.dc.FillRoundedRectangle(&Self::rr(x, y, w, h, r), &self.br(c)) } }
    /// From one corner to the opposite one.
    pub fn grad(&self, x: f32, y: f32, w: f32, h: f32, r: f32, k: &[Rgba]) {
        unsafe {
            let n = (k.len().max(2) - 1) as f32;
            let s: Vec<D2D1_GRADIENT_STOP> = k.iter().enumerate().map(|(i, c)| D2D1_GRADIENT_STOP { position: i as f32 / n, color: col(*c) }).collect();
            let Ok(s) = self.dc.cast::<ID2D1RenderTarget>().and_then(|t| t.CreateGradientStopCollection(&s, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)) else { return };
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(x, y), endPoint: v2(x + w, y + h) };
            if let Ok(b) = self.dc.CreateLinearGradientBrush(&p, None, &s) { self.dc.FillRoundedRectangle(&Self::rr(x, y, w, h, r), &b); }
        }
    }
    pub fn stroke(&self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: Rgba) { unsafe { self.dc.DrawRoundedRectangle(&Self::rr(x, y, w, h, r), &self.br(c), t, None) } }
    pub fn text(&self, t: &str, x: f32, y: f32, w: f32, h: f32, size: f32, weight: i32, al: Align, c: Rgba) { self.run(t, x, y, w, h, size, weight, false, al, c) }
    pub fn glyph(&self, t: &str, x: f32, y: f32, w: f32, h: f32, size: f32, c: Rgba) { self.run(t, x, y, w, h, size, 400, true, Align::Center, c) }
    fn run(&self, t: &str, x: f32, y: f32, w: f32, h: f32, size: f32, weight: i32, icon: bool, al: Align, c: Rgba) {
        let u: Vec<u16> = t.encode_utf16().collect();
        unsafe {
            self.dc.DrawText(&u, &self.g.fmt(size, weight, icon, al), &D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h },
                &self.br(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
    pub fn image(&self, im: &Image, x: f32, y: f32, w: f32, h: f32) {
        unsafe { if let Some(b) = self.bitmap(im) { self.dc.DrawBitmap(&b, Some(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None); } }
    }
    pub fn round_image(&self, im: &Image, x: f32, y: f32, w: f32, h: f32, r: f32) {
        unsafe {
            let Some(b) = self.bitmap(im) else { return };
            let Ok(q) = self.dc.CreateBitmapBrush(&b, None, None) else { return };
            q.SetTransform(&Matrix3x2 { m11: w / im.w as f32, m12: 0.0, m21: 0.0, m22: h / im.h as f32, m31: x, m32: y });
            self.dc.FillRoundedRectangle(&Self::rr(x, y, w, h, r), &q);
        }
    }
    fn bitmap(&self, im: &Image) -> Option<ID2D1Bitmap1> {
        unsafe {
            let p = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0, dpiY: 96.0, ..Default::default()
            };
            self.dc.CreateBitmap(D2D_SIZE_U { width: im.w, height: im.h }, Some(im.px.as_ptr() as _), im.w * 4, &p).ok()
        }
    }
}
