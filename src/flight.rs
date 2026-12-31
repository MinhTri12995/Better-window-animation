//! A hidden window comes back: its picture flies out of the dock icon and lies over the window until the program has drawn itself.
//! The screen's compositor runs the movement by itself, at whatever rate the screen has; a busy program cannot make it stutter.
use crate::gfx::*;
use windows::{core::*, Foundation::TimeSpan, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::{Foundation::*, UI::WindowsAndMessaging::*}};

const FLY: f32 = 0.25;
/// By now the picture has all but landed. Waking the program earlier gains little and makes it fight the movement for the graphics chip.
const WAKE: f32 = 0.200;
const FADE: f32 = 0.10;

pub struct Stage { h: HWND, _t: DesktopWindowTarget, root: ContainerVisual }
pub struct Flight { pub src: HWND, v: ContainerVisual, wake: f32, t: f32, asked: bool, fade: Option<f32>, out: bool }
/// What flies: the picture of the window, or, when there is none yet, a plain pane with the icon of the program.
pub enum Look<'a> { Pic(&'a CompositionDrawingSurface), Icon(CompositionBrush, bool) }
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

    pub fn start(&self, g: &Gfx, look: Look, src: HWND, win: RECT, from: RECT, round: bool, covered: bool) -> Result<Flight> {
        let c = &g.comp;
        let (w, h) = ((win.right - win.left) as f32, (win.bottom - win.top) as f32);
        let v = c.CreateSpriteVisual()?;
        let all = c.CreateContainerVisual()?;
        let mut icon = None;
        // a picture has its corners cut already; a clip costs the graphics chip more
        let round = round && matches!(look, Look::Icon(..));
        match look {
            Look::Pic(p) => { let b = c.CreateSurfaceBrushWithSurface(p)?; b.SetStretch(CompositionStretch::Fill)?; v.SetBrush(&b)?; }
            Look::Icon(b, dark) => {
                let k = if dark { 32 } else { 243 };
                v.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: k, G: k, B: k })?)?;
                let i = c.CreateSpriteVisual()?;
                i.SetBrush(&b)?;
                icon = Some(i);
            }
        }
        v.SetSize(v2(w, h))?;
        if round { let r = v2(8.0 * g.s, 8.0 * g.s); v.SetClip(&c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, w, h, r, r, r, r)?)?; }
        let out = c.CreateCubicBezierEasingFunction(v2(0.16, 1.0), v2(0.3, 1.0))?;
        // the sides open a little later than the rise, which reads as pouring out of the icon
        let wide = c.CreateCubicBezierEasingFunction(v2(0.25, 0.9), v2(0.3, 1.0))?;
        let run = |v: &Visual, what: &str, a: f32, z: f32, e: &CubicBezierEasingFunction, secs: f32| -> Result<()> {
            let k = c.CreateScalarKeyFrameAnimation()?;
            k.InsertKeyFrame(0.0, a)?;
            k.InsertKeyFrameWithEasingFunction(1.0, z, e)?;
            k.SetDuration(TimeSpan { duration: (secs / crate::motion::pace() * 1e7) as i64 })?;
            v.StartAnimation(&HSTRING::from(what), &k)
        };
        let pane: Visual = v.cast()?;
        run(&pane, "Offset.X", from.left as f32, win.left as f32, &wide, FLY)?;
        run(&pane, "Offset.Y", from.top as f32, win.top as f32, &out, FLY)?;
        run(&pane, "Scale.X", (from.right - from.left) as f32 / w, 1.0, &wide, FLY)?;
        run(&pane, "Scale.Y", (from.bottom - from.top) as f32 / h, 1.0, &out, FLY)?;
        run(&all.cast()?, "Opacity", 0.0, 1.0, &out, if covered { 0.06 } else { 0.09 })?;
        all.Children()?.InsertAtTop(&v)?;
        let quick = icon.is_some();
        if let Some(i) = icon {
            // the icon itself keeps its shape while the pane opens around it
            let z = 88.0 * g.s;
            i.SetSize(v2(z, z))?;
            let k = (from.right - from.left) as f32 / z;
            let i: Visual = i.cast()?;
            run(&i, "Offset.X", from.left as f32, win.left as f32 + (w - z) / 2.0, &wide, FLY)?;
            run(&i, "Offset.Y", from.top as f32, win.top as f32 + (h - z) / 2.0, &out, FLY)?;
            run(&i, "Scale.X", k, 1.0, &out, FLY)?;
            run(&i, "Scale.Y", k, 1.0, &out, FLY)?;
            all.Children()?.InsertAtTop(&i)?;
        }
        self.end();
        self.root.Children()?.InsertAtTop(&all)?;
        unsafe { let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
        Ok(Flight { src, v: all, wake: if covered { 0.07 } else if quick { 0.12 } else { WAKE }, t: 0.0, asked: false, fade: None, out: false })
    }

    pub fn end(&self) {
        let _ = self.root.Children().and_then(|c| c.RemoveAll());
        unsafe { let _ = ShowWindow(self.h, SW_HIDE); }
    }
}

impl Flight {
    pub fn step(&mut self, dt: f32) -> Now {
        self.t += dt;
        if !self.asked && self.t >= self.wake { self.asked = true; return Now::Wake; }
        // should no word come, the picture must not stay for ever
        if self.fade.is_none() && self.t > 2.2 { self.drawn(); }
        if let Some(f) = &mut self.fade {
            // not before the picture has landed
            if self.t < FLY { return Now::Fly; }
            *f += dt;
            if !self.out {
                self.out = true;
                let [l] = crate::motion::ahead([1.0], { let mut a = 1.0f32; move |dt| { a = (a - dt / FADE).max(0.0); ([a], a > 0.0) } });
                let _ = self.v.cast().and_then(|v| Gfx::play(&v, "Opacity", &l));
            }
            if *f > FADE + 0.015 { return Now::Done; }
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
