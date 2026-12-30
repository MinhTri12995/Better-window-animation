//! A minimized window flies into its dock icon and back out. One live DWM thumbnail, moved and scaled:
//! cutting it into strips for a curved shape looked closer to macOS but ran at 30 frames a second on an
//! integrated GPU, this runs at the full rate of the screen.
use windows::Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*};

const OUT: f32 = 0.30;
const BACK: f32 = 0.24;

pub struct Genie { host: HWND, src: HWND, thumb: isize, win: RECT, to: RECT, t: f32, back: bool, shown: bool }

fn lerp(a: i32, b: i32, t: f32) -> i32 { (a as f32 + (b - a) as f32 * t).round() as i32 }

/// Rect and opacity at progress `p`: 0 = the window in place, 1 = gone into the icon.
/// The sides close in first and the fall speeds up, which reads as being pulled in.
pub fn pose(win: &RECT, to: &RECT, p: f32) -> (RECT, u8) {
    let p = p.clamp(0.0, 1.0);
    let side = p * p * (3.0 - 2.0 * p);
    let fall = p * p;
    let r = RECT { left: lerp(win.left, to.left, side), right: lerp(win.right, to.right, side), top: lerp(win.top, to.top, fall), bottom: lerp(win.bottom, to.bottom, side.min(fall * 1.15)) };
    (r, (255.0 * ((1.0 - p) / 0.3).min(1.0)) as u8)
}

impl Genie {
    pub fn start(host: HWND, src: HWND, win: RECT, to: RECT, back: bool) -> Option<Genie> {
        if win.right - win.left < 40 || win.bottom - win.top < 40 { return None; }
        let thumb = unsafe { DwmRegisterThumbnail(host, src).ok()? };
        let g = Genie { host, src, thumb, win, to, t: 0.0, back, shown: false };
        let z = unsafe { DwmQueryThumbnailSourceSize(thumb).ok()? };
        if z.cx < 40 || z.cy < 40 { return None; }
        g.place();
        unsafe { let _ = SetWindowPos(host, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
        Some(g)
    }
    fn place(&self) {
        let t = self.t.min(1.0);
        let (r, a) = pose(&self.win, &self.to, if self.back { (1.0 - t) * (1.0 - t) } else { t });
        let d = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: r, opacity: a, fVisible: true.into(), ..Default::default()
        };
        unsafe { let _ = DwmUpdateThumbnailProperties(self.thumb, &d); }
    }
    /// True while running.
    pub fn step(&mut self, dt: f32) -> bool {
        self.t += dt / if self.back { BACK } else { OUT };
        self.place();
        // The real window is asked for early, so it is ready to use when the picture arrives.
        if self.back && !self.shown && self.t >= 0.7 { self.shown = true; unsafe { let _ = ShowWindowAsync(self.src, SW_RESTORE); let _ = SetForegroundWindow(self.src); } }
        self.t < if self.back { 1.15 } else { 1.0 }
    }
    pub fn source(&self) -> HWND { self.src }
}

impl Drop for Genie {
    fn drop(&mut self) {
        unsafe {
            if self.back && !self.shown { let _ = ShowWindowAsync(self.src, SW_RESTORE); }
            let _ = ShowWindow(self.host, SW_HIDE);
            let _ = DwmUnregisterThumbnail(self.thumb);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: RECT = RECT { left: 200, top: 100, right: 1400, bottom: 900 };
    const T: RECT = RECT { left: 900, top: 1010, right: 960, bottom: 1070 };
    #[test]
    fn begins_on_the_window_and_ends_in_the_icon() {
        assert_eq!(pose(&W, &T, 0.0), (W, 255));
        assert_eq!(pose(&W, &T, 1.0), (T, 0));
    }
    #[test]
    fn never_turns_inside_out() {
        for i in 0..=100 { let (r, _) = pose(&W, &T, i as f32 / 100.0); assert!(r.right > r.left && r.bottom > r.top, "{i}: {r:?}"); }
    }
}
