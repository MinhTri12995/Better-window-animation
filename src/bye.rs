//! A window that is closed leaves slowly: it sinks back a little and dissolves.
//! Windows tells of a closed window only when it is gone, so its picture is taken while the cursor rests on the close button
//! and waits right behind the window. Once the window goes, the picture is already there and the compositor plays the rest by itself.
use crate::gfx::*;
use std::time::{Duration, Instant};
use windows::{core::*, Foundation::TimeSpan, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::{Foundation::*, UI::WindowsAndMessaging::*}};

const LEAVE: f32 = 0.62;
/// While the program cleans up and the windows beneath draw themselves, the machine is busy; the picture lies still for that moment.
const HOLD: f32 = 0.09;
const SMALL: f32 = 0.88;
/// A program that wants to ask something first must not stay hidden under its own picture.
const COVER: Duration = Duration::from_millis(600);

struct Ready { src: isize, win: RECT, v: SpriteVisual, over: Option<Instant>, at: Instant }
pub struct Bye { h: HWND, _t: DesktopWindowTarget, root: ContainerVisual, ready: Option<Ready>, gone: Vec<(SpriteVisual, f32)> }

/// The close button sits in the last 50 by 40 dips of the title bar, whoever draws it.
pub fn on_close(win: &RECT, p: POINT, s: f32) -> bool {
    let (dx, dy) = ((win.right - p.x) as f32 / s, (p.y - win.top) as f32 / s);
    (0.0..50.0).contains(&dx) && (0.0..40.0).contains(&dy)
}
/// How soon to look at the cursor again: often only near the button.
pub fn next_look(win: &RECT, p: POINT, s: f32) -> u32 {
    let (dx, dy) = ((win.right - p.x).abs() as f32 / s, (p.y - win.top).abs() as f32 / s);
    if dx < 420.0 && dy < 300.0 { 40 } else { 200 }
}

impl Bye {
    pub fn new(g: &Gfx, h: HWND) -> Result<Bye> {
        let (t, root) = g.target(h)?;
        // pixels, not dips: the picture has to match the window exactly
        root.SetScale(windows_numerics::Vector3 { x: 1.0, y: 1.0, z: 1.0 })?;
        Ok(Bye { h, _t: t, root, ready: None, gone: vec![] })
    }
    pub fn holds(&self, h: isize) -> bool { self.ready.as_ref().is_some_and(|r| r.src == h) }
    /// A picture that has waited long may no longer show what the window shows.
    pub fn fresh(&self) -> bool { self.ready.as_ref().is_some_and(|r| r.at.elapsed() < Duration::from_millis(1500)) }
    pub fn rect(&self) -> Option<RECT> { self.ready.as_ref().map(|r| r.win) }
    pub fn plays(&self) -> bool { !self.gone.is_empty() }

    /// Puts the picture in place, behind the window it shows.
    pub fn prepare(&mut self, g: &Gfx, src: HWND, win: RECT, im: &Image, round: bool) -> Result<()> {
        self.forget();
        let (w, h, s) = (im.w as f32, im.h as f32, g.s);
        let sf = g.surface(w / s, h / s, 1.0, |c| if round { c.round_image(im, 0.0, 0.0, w / s, h / s, 8.0) } else { c.image(im, 0.0, 0.0, w / s, h / s) })?;
        let v = g.comp.CreateSpriteVisual()?;
        v.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&sf)?)?;
        v.SetSize(v2(w, h))?;
        // one layer with its corners cut into the picture: a clip or a group would cost the graphics chip a pass of its own in every frame
        v.SetOffset(v3(win.left as f32, win.top as f32))?;
        v.SetCenterPoint(v3(w / 2.0, h / 2.0))?;
        // one that is still leaving keeps the front; this picture then waits unseen
        if self.plays() { v.SetOpacity(0.004)?; }
        self.root.Children()?.InsertAtBottom(&v)?;
        if !self.plays() { unsafe { let _ = SetWindowPos(self.h, Some(src), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); } }
        self.ready = Some(Ready { src: src.0 as isize, win, v, over: None, at: Instant::now() });
        Ok(())
    }

    fn front(&self) { unsafe { let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); } }

    /// The button is pressed: the picture covers the window, so that nothing blinks when it goes.
    pub fn cover(&mut self) {
        if self.plays() { return; }
        if let Some(r) = &mut self.ready { r.over = Some(Instant::now()); } else { return; }
        self.front();
    }

    /// The window is gone. True if it had a picture and now leaves in style.
    pub fn go(&mut self, g: &Gfx, src: isize, pace: f32) -> bool {
        let Some(r) = self.ready.take_if(|r| r.src == src) else { return false };
        let secs = LEAVE / pace;
        let run = || -> Result<()> {
            let c = &g.comp;
            // starts from rest and comes to rest: no jolt at either end
            let soft = c.CreateCubicBezierEasingFunction(v2(0.45, 0.0), v2(0.2, 1.0))?;
            let mist = c.CreateCubicBezierEasingFunction(v2(0.4, 0.0), v2(0.6, 1.0))?;
            let play = |what: &str, a: f32, z: f32, e: &CubicBezierEasingFunction| -> Result<()> {
                let k = c.CreateScalarKeyFrameAnimation()?;
                k.InsertKeyFrame(0.0, a)?;
                k.InsertKeyFrameWithEasingFunction(1.0, z, e)?;
                k.SetDelayTime(TimeSpan { duration: (HOLD * 1e7) as i64 })?;
                k.SetDuration(TimeSpan { duration: (secs * 1e7) as i64 })?;
                r.v.StartAnimation(&HSTRING::from(what), &k)
            };
            play("Scale.X", 1.0, SMALL, &soft)?;
            play("Scale.Y", 1.0, SMALL, &soft)?;
            play("Offset.Y", r.win.top as f32, r.win.top as f32 + 14.0 * g.s, &soft)?;
            play("Opacity", 1.0, 0.0, &mist)
        };
        if run().is_err() { self.clear(); return false; }
        self.front();
        self.gone.push((r.v, HOLD + secs));
        true
    }

    /// The cursor went elsewhere, or the window stays after all.
    pub fn forget(&mut self) {
        if let Some(r) = self.ready.take() { let _ = self.root.Children().and_then(|c| c.Remove(&r.v)); }
        if !self.plays() { unsafe { let _ = ShowWindow(self.h, SW_HIDE); } }
    }
    fn clear(&mut self) {
        (self.ready, self.gone) = (None, vec![]);
        let _ = self.root.Children().and_then(|c| c.RemoveAll());
        unsafe { let _ = ShowWindow(self.h, SW_HIDE); }
    }

    /// Only counts the time; true while a picture is on its way out.
    pub fn step(&mut self, dt: f32) -> bool {
        // still there after the click: perhaps it asks whether to save
        if self.ready.as_ref().is_some_and(|r| r.over.is_some_and(|t| t.elapsed() > COVER)) {
            // back behind the window, ready for when it does go
            let r = self.ready.as_mut().unwrap();
            r.over = None;
            unsafe { let _ = SetWindowPos(self.h, Some(HWND(r.src as _)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        }
        if self.gone.is_empty() { return false; }
        for g in &mut self.gone { g.1 -= dt; }
        let kids = self.root.Children();
        self.gone.retain(|g| { if g.1 < -0.03 { if let Ok(k) = &kids { let _ = k.Remove(&g.0); } } g.1 >= -0.03 });
        if self.gone.is_empty() { self.forget(); }
        true
    }
    pub fn covering(&self) -> bool { self.ready.as_ref().is_some_and(|r| r.over.is_some()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: RECT = RECT { left: 100, top: 50, right: 1100, bottom: 800 };
    #[test]
    fn knows_the_close_button() {
        let at = |x, y| on_close(&W, POINT { x, y }, 1.25);
        assert!(at(1099, 50) && at(1080, 70));
        assert!(!at(1020, 70) && !at(1080, 120) && !at(1101, 60) && !at(1080, 49));
    }
    #[test]
    fn looks_often_only_near_it() {
        assert!(next_look(&W, POINT { x: 900, y: 200 }, 1.25) < 60 && next_look(&W, POINT { x: 200, y: 700 }, 1.25) >= 200);
    }
}
