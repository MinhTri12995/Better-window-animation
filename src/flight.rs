//! A hidden window comes back: its picture flies out of the dock icon and lies over the window until the program has drawn itself.
//! The screen's compositor runs the movement by itself, at whatever rate the screen has; a busy program cannot make it stutter.
use crate::gfx::*;
use windows::{core::*, Foundation::TimeSpan, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::{Foundation::*, UI::WindowsAndMessaging::*}};

const FLY: f32 = 0.25;
/// By now the picture has all but landed. Waking the program earlier gains little and makes it fight the movement for the graphics chip.
const WAKE: f32 = 0.200;
const FADE: f32 = 0.10;

pub struct Stage { h: HWND, _t: DesktopWindowTarget, root: ContainerVisual }
pub struct Flight { pub src: HWND, v: SpriteVisual, t: f32, asked: bool, fade: Option<f32> }
/// What the caller has to do now.
#[derive(PartialEq, Debug)]
pub enum Now { Fly, Wake, Done }

impl Stage {
    pub fn new(g: &Gfx, h: HWND) -> Result<Stage> {
        let (t, root) = g.target(h)?;
        // pixels, not dips: the picture has to match the window exactly
        root.SetScale(windows_numerics::Vector3 { x: 1.0, y: 1.0, z: 1.0 })?;
        Ok(Stage { h, _t: t, root })
    }

    /// Shows the picture all but invisibly, so that it has reached the graphics chip before the click.
    pub fn preload(&self, g: &Gfx, pic: &CompositionDrawingSurface) -> Result<()> {
        self.end();
        let v = g.comp.CreateSpriteVisual()?;
        v.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(pic)?)?;
        v.SetSize(v2(8.0, 8.0))?;
        v.SetOpacity(0.004)?;
        self.root.Children()?.InsertAtTop(&v)?;
        unsafe { let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
        Ok(())
    }

    pub fn start(&self, g: &Gfx, pic: &CompositionDrawingSurface, src: HWND, win: RECT, from: RECT, round: bool) -> Result<Flight> {
        let c = &g.comp;
        let (w, h) = ((win.right - win.left) as f32, (win.bottom - win.top) as f32);
        let v = c.CreateSpriteVisual()?;
        let b = c.CreateSurfaceBrushWithSurface(pic)?;
        b.SetStretch(CompositionStretch::Fill)?;
        v.SetBrush(&b)?;
        v.SetSize(v2(w, h))?;
        if round { let r = v2(8.0 * g.s, 8.0 * g.s); v.SetClip(&c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, r, r, r, r)?)?; }
        let out = c.CreateCubicBezierEasingFunction(v2(0.16, 1.0), v2(0.3, 1.0))?;
        // the sides open a little later than the rise, which reads as pouring out of the icon
        let wide = c.CreateCubicBezierEasingFunction(v2(0.25, 0.9), v2(0.3, 1.0))?;
        let run = |what: &str, a: f32, z: f32, e: &CubicBezierEasingFunction, secs: f32| -> Result<()> {
            let k = c.CreateScalarKeyFrameAnimation()?;
            k.InsertKeyFrame(0.0, a)?;
            k.InsertKeyFrameWithEasingFunction(1.0, z, e)?;
            k.SetDuration(TimeSpan { duration: (secs * 1e7) as i64 })?;
            v.StartAnimation(&HSTRING::from(what), &k)
        };
        run("Offset.X", from.left as f32, win.left as f32, &wide, FLY)?;
        run("Offset.Y", from.top as f32, win.top as f32, &out, FLY)?;
        run("Scale.X", (from.right - from.left) as f32 / w, 1.0, &wide, FLY)?;
        run("Scale.Y", (from.bottom - from.top) as f32 / h, 1.0, &out, FLY)?;
        run("Opacity", 0.0, 1.0, &out, 0.09)?;
        self.root.Children()?.InsertAtTop(&v)?;
        unsafe { let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
        Ok(Flight { src, v, t: 0.0, asked: false, fade: None })
    }

    pub fn end(&self) {
        let _ = self.root.Children().and_then(|c| c.RemoveAll());
        unsafe { let _ = ShowWindow(self.h, SW_HIDE); }
    }
}

impl Flight {
    pub fn step(&mut self, dt: f32) -> Now {
        self.t += dt;
        if !self.asked && self.t >= WAKE { self.asked = true; return Now::Wake; }
        // should no word come, the picture must not stay for ever
        if self.fade.is_none() && self.t > 2.2 { self.drawn(); }
        if let Some(f) = &mut self.fade {
            // not before the picture has landed
            if self.t < FLY { return Now::Fly; }
            *f += dt;
            let a = (1.0 - *f / FADE).max(0.0);
            let _ = self.v.StopAnimation(&HSTRING::from("Opacity"));
            let _ = self.v.SetOpacity(a);
            if a == 0.0 { return Now::Done; }
        }
        Now::Fly
    }
    /// The real window is ready beneath.
    pub fn drawn(&mut self) { self.fade.get_or_insert(0.0); }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_window_is_woken_under_the_picture() { assert!(super::WAKE < super::FLY && super::FLY < 0.3); }
}
