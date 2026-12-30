//! The memory card under the menu bar.
use crate::{gfx::*, ram::{size, Use}, startup::{Entry, LIMIT}};
use std::{collections::HashMap, rc::Rc};
use windows::{core::*, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::Foundation::HWND};

pub const W: f32 = 340.0;
pub const H: f32 = 508.0;
const M: f32 = 14.0;
const X: f32 = 20.0;
const IN: f32 = W - 2.0 * X;
const ROWS: f32 = 196.0;
const ROW: f32 = 34.0;
/// The list on the second page.
const LIST: f32 = 68.0;
const LINE: f32 = 39.0;
pub const LINES: usize = 9;
const GREEN: Rgba = [0.2, 0.78, 0.4, 1.0];
const CACHE: Rgba = [0.62, 0.55, 0.95, 1.0];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Clean, Deep, Auto, Less, More, Row(usize), Close(usize), Page(bool), Switch(usize), Lean }

pub struct View<'a> { pub split: (f32, f32, f32), pub hist: &'a [f32], pub auto: bool, pub limit: u32, pub cleaning: bool, pub note: (&'a str, &'a str), pub starts: &'a [Entry], pub lean: bool, pub lean_note: (&'a str, &'a str), pub keep: &'a [String], pub imgs: &'a HashMap<String, Rc<Image>> }

pub struct Panel { pub h: HWND, _t: DesktopWindowTarget, body: ContainerVisual, sf: CompositionDrawingSurface, t: f32, pub closing: bool, pub over: Option<Act>, pub top: Vec<Use>, pub starts: bool, pub scroll: usize, shown: Option<(f32, f32)>, to: (f32, f32), since: f32 }

/// Memory figures wobble every second. Only a change worth seeing glides; redrawing the card for each wobble cost a whole CPU core.
fn glides(a: (f32, f32), b: (f32, f32)) -> bool { (a.0 - b.0).abs() + (a.1 - b.1).abs() > 0.25 }

impl Panel {
    pub fn size() -> (f32, f32) { (W + 2.0 * M, H + 2.0 * M) }
    pub fn new(g: &Gfx, h: HWND) -> Result<Panel> {
        let (t, root) = g.target(h)?;
        let body = g.comp.CreateContainerVisual()?;
        let (glass, _) = g.glass(W, H, 18.0)?;
        glass.SetOffset(v3(M, M))?;
        let frame = g.frame(18.0, M, [0.07, 0.07, 0.10, 0.80])?;
        frame.SetSize(v2(W + 2.0 * M, H + 2.0 * M))?;
        let sf = g.surface(W, H, 1.0, |_| {})?;
        let v = g.comp.CreateSpriteVisual()?;
        v.SetSize(v2(W, H))?;
        v.SetOffset(v3(M, M))?;
        v.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&sf)?)?;
        for x in [&glass, &frame, &v] { body.Children()?.InsertAtTop(x)?; }
        body.SetCenterPoint(v3(W / 2.0, 0.0))?;
        body.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&body)?;
        Ok(Panel { h, _t: t, body, sf, t: 0.0, closing: false, over: None, top: vec![], starts: false, scroll: 0, shown: None, to: (0.0, 0.0), since: 0.0 })
    }

    pub fn hit(starts: bool, x: f32, y: f32) -> Option<Act> {
        let (x, y) = (x - M, y - M);
        if !(X - 6.0..W - X + 6.0).contains(&x) { return None; }
        if (10.0..40.0).contains(&y) && x < X + 184.0 { return Some(Act::Page(x >= X + 92.0)); }
        if starts {
            if (LIST..LIST + LINES as f32 * LINE).contains(&y) { return Some(Act::Switch(((y - LIST) / LINE) as usize)); }
            return ((424.0..452.0).contains(&y)).then_some(Act::Lean);
        }
        if (ROWS..ROWS + 5.0 * ROW).contains(&y) {
            let n = ((y - ROWS) / ROW) as usize;
            return Some(if x > W - X - 24.0 { Act::Close(n) } else { Act::Row(n) });
        }
        if (378.0..414.0).contains(&y) { return Some(if x < X + 196.0 { Act::Clean } else { Act::Deep }); }
        if (424.0..452.0).contains(&y) {
            return Some(match x { x if x >= W - X - 42.0 => Act::Auto, x if x >= 226.0 => Act::More, x if x >= 160.0 && x < 190.0 => Act::Less, _ => return None });
        }
        None
    }

    /// None once it has closed; Some((moving, needs drawing)) before.
    pub fn step(&mut self, dt: f32) -> Option<(bool, bool)> {
        let to = if self.closing { 0.0 } else { 1.0 };
        let mut moving = false;
        if self.t != to {
            self.t = to + (self.t - to) * (-18.0 * dt).exp();
            if (self.t - to).abs() < 0.004 { self.t = to; }
            let k = 0.94 + 0.06 * self.t;
            let _ = self.body.SetScale(windows_numerics::Vector3 { x: k, y: k, z: 1.0 });
            let _ = self.body.SetOpacity(self.t);
            moving = true;
        } else if self.closing { return None; }
        let mut draw = false;
        if let Some(s) = &mut self.shown { if *s != self.to {
            let f = (-7.0 * dt).exp();
            *s = (self.to.0 + (s.0 - self.to.0) * f, self.to.1 + (s.1 - self.to.1) * f);
            if (s.0 - self.to.0).abs() + (s.1 - self.to.1).abs() < 0.01 { *s = self.to; }
            moving = true;
            // thirty pictures a second are plenty for a number
            self.since += dt;
            if self.since > 0.03 || *s == self.to { self.since = 0.0; draw = true; }
        } }
        Some((moving, draw))
    }

    pub fn draw(&mut self, g: &Gfx, v: &View) {
        let total = (v.split.0 + v.split.1 + v.split.2).max(0.1);
        self.to = (v.split.0, v.split.1);
        // the figures glide to a new value, so what a cleaning gained can be seen
        let s = self.shown.get_or_insert(self.to);
        if !glides(*s, self.to) { *s = self.to; }
        let (used, cached) = *s;
        let pct = used / total;
        let hue = if pct > 0.88 { [1.0, 0.48, 0.38, 1.0] } else if pct > 0.75 { [1.0, 0.74, 0.35, 1.0] } else { [0.32, 0.82, 0.56, 1.0] };
        let _ = g.redraw(&self.sf, g.s, |c| {
            c.fill(X, 13.0, 184.0, 26.0, 9.0, white(0.09));
            c.fill(X + if self.starts { 92.0 } else { 0.0 } + 2.0, 15.0, 88.0, 22.0, 7.5, white(0.2));
            for (n, t) in ["Bộ nhớ", "Tự chạy"].iter().enumerate() {
                c.text(t, X + n as f32 * 92.0, 13.0, 92.0, 25.0, 12.5, 600, Align::Center, white(if self.starts == (n == 1) { 1.0 } else { 0.6 }));
            }
            let switch = |c: &Cv, y: f32, on: bool| {
                c.fill(W - X - 38.0, y, 38.0, 22.0, 11.0, if on { GREEN } else { white(0.2) });
                c.fill(W - X - if on { 20.0 } else { 36.0 }, y + 2.0, 18.0, 18.0, 9.0, WHITE);
            };
            if self.starts {
                c.text("App tự mở cùng Windows", X, 44.0, 200.0, 18.0, 12.0, 500, Align::Left, white(0.6));
                c.text(&format!("{} đang bật", v.starts.iter().filter(|e| e.on).count()), W - X - 100.0, 44.0, 100.0, 18.0, 12.0, 500, Align::Right, white(0.6));
                for (n, e) in v.starts.iter().skip(self.scroll).take(LINES).enumerate() {
                    let y = LIST + n as f32 * LINE;
                    if self.over == Some(Act::Switch(n)) { c.fill(X - 6.0, y, IN + 12.0, LINE - 1.0, 8.0, white(0.08)); }
                    if let Some(im) = v.imgs.get(&e.icon) { c.image(im, X, y + 8.0, 22.0, 22.0); } else { c.fill(X, y + 8.0, 22.0, 22.0, 5.0, white(0.12)); }
                    c.text(&e.name, X + 32.0, y + 2.0, 214.0, 19.0, 12.5, 500, Align::Left, white(if e.on { 0.95 } else { 0.6 }));
                    let when = match (e.needed, e.opened, e.idle) {
                        (true, ..) => "Nên giữ, không bị tự tắt".to_string(),
                        (_, true, 0) => "Dùng hôm nay".into(),
                        (_, true, d) => format!("{d} ngày chưa dùng"),
                        (_, _, 0) => "Mới bắt đầu theo dõi".into(),
                        (_, _, d) => format!("Chưa mở lần nào trong {d} ngày"),
                    };
                    c.text(&when, X + 32.0, y + 19.0, 214.0, 16.0, 11.0, 400, Align::Left, white(0.48));
                    switch(c, y + 8.0, e.on);
                }
                if v.starts.is_empty() { c.text("Không có app nào", X, 200.0, IN, 24.0, 12.5, 500, Align::Center, white(0.5)); }
                if v.starts.len() > LINES {
                    let (all, h) = (v.starts.len() as f32, LINES as f32 * LINE);
                    c.fill(W - 8.0, LIST + h * self.scroll as f32 / all, 3.0, h * LINES as f32 / all, 1.5, white(0.25));
                }
                c.text(&format!("Tự tắt app {LIMIT} ngày không dùng"), X, 426.0, 240.0, 24.0, 12.5, 500, Align::Left, white(0.9));
                switch(c, 427.0, v.lean);
                c.text(v.lean_note.0, X, 459.0, IN, 18.0, 12.0, 600, Align::Left, white(0.88));
                c.text(v.lean_note.1, X, 477.0, IN, 18.0, 11.5, 400, Align::Left, white(0.55));
                return;
            }
            c.text(&format!("{:.0}%", pct * 100.0), W - X - 100.0, 12.0, 100.0, 32.0, 24.0, 700, Align::Right, hue);
            c.text(&format!("{used:.1} GB đang dùng trên {total:.1} GB"), X, 41.0, 220.0, 18.0, 12.5, 400, Align::Left, white(0.65));
            // what memory is made of
            let (a, b) = (IN * pct, IN * cached / total);
            c.fill(X, 70.0, IN, 10.0, 5.0, white(0.10));
            c.fill(X, 70.0, (a + b).min(IN), 10.0, 5.0, CACHE);
            c.fill(X, 70.0, a, 10.0, 5.0, hue);
            let free = (total - used - cached).max(0.0);
            for (n, (t, k)) in [(format!("App {used:.1}"), hue), (format!("Đệm {cached:.1}"), CACHE), (format!("Trống {free:.1} GB"), white(0.35))].iter().enumerate() {
                let x = X + [0.0, 88.0, 180.0][n];
                c.fill(x, 92.0, 7.0, 7.0, 3.5, *k);
                c.text(t, x + 12.0, 86.0, 120.0, 19.0, 11.5, 500, Align::Left, white(0.7));
            }
            // the last minutes
            c.fill(X, 114.0, IN, 48.0, 10.0, white(0.055));
            let n = 90usize;
            let step = (IN - 4.0) / n as f32;
            for (i, p) in v.hist.iter().rev().take(n).enumerate() {
                let h = (p * 42.0).max(1.0);
                c.fill(W - X - 2.0 - (i + 1) as f32 * step, 159.0 - h, step - 0.8, h, 1.0, [hue[0], hue[1], hue[2], 0.62]);
            }
            c.text("Dùng nhiều nhất", X, 170.0, 200.0, 20.0, 12.0, 600, Align::Left, white(0.55));
            let max = self.top.first().map_or(1, |t| t.bytes).max(1) as f32;
            for (n, u) in self.top.iter().take(5).enumerate() {
                let y = ROWS + n as f32 * ROW;
                let over = matches!(self.over, Some(Act::Row(i) | Act::Close(i)) if i == n);
                if over { c.fill(X - 6.0, y, IN + 12.0, ROW - 1.0, 8.0, white(0.08)); }
                if let Some(im) = v.imgs.get(&u.path) { c.image(im, X, y + 6.0, 20.0, 20.0); } else { c.fill(X, y + 6.0, 20.0, 20.0, 5.0, white(0.12)); }
                c.text(&u.title, X + 30.0, y + 2.0, if over { 146.0 } else { 170.0 }, 20.0, 12.5, 500, Align::Left, white(0.93));
                c.fill(X + 30.0, y + 25.0, IN - 30.0, 2.5, 1.2, white(0.08));
                c.fill(X + 30.0, y + 25.0, (IN - 30.0) * u.bytes as f32 / max, 2.5, 1.2, [ACCENT[0], ACCENT[1], ACCENT[2], 0.8]);
                if over { c.glyph("\u{E711}", W - X - 20.0, y + 2.0, 20.0, 20.0, 10.0, if self.over == Some(Act::Close(n)) { [1.0, 0.45, 0.4, 1.0] } else { white(0.7) }); }
                let tag = if v.keep.contains(&u.exe) { "giữ · " } else if u.hidden { "ngầm · " } else { "" };
                c.text(&format!("{tag}{}", size(u.bytes)), W - X - 120.0 - if over { 24.0 } else { 0.0 }, y + 2.0, 120.0, 20.0, 12.5, 500, Align::Right, white(0.7));
            }
            let lit = |a: Act| self.over == Some(a) && !v.cleaning;
            c.fill(X, 378.0, 190.0, 36.0, 10.0, [0.22, 0.50, 0.95, if v.cleaning { 0.4 } else if lit(Act::Clean) { 1.0 } else { 0.85 }]);
            c.text(if v.cleaning { "Đang dọn…" } else { "Dọn ngay" }, X, 377.0, 190.0, 36.0, 13.5, 600, Align::Center, WHITE);
            c.fill(X + 200.0, 378.0, 100.0, 36.0, 10.0, white(if lit(Act::Deep) { 0.2 } else { 0.11 }));
            c.glyph("\u{EA18}", X + 210.0, 378.0, 16.0, 36.0, 13.0, white(0.85));
            c.text("Dọn sâu", X + 230.0, 377.0, 66.0, 36.0, 12.5, 600, Align::Left, white(0.92));
            c.text("Tự dọn khi trên", X, 426.0, 140.0, 24.0, 12.5, 500, Align::Left, white(0.9));
            for (x, t, a) in [(164.0, "−", Act::Less), (230.0, "+", Act::More)] {
                c.fill(x, 427.0, 22.0, 22.0, 7.0, white(if lit(a) { 0.24 } else { 0.11 }));
                c.text(t, x, 425.0, 22.0, 23.0, 14.0, 600, Align::Center, WHITE);
            }
            c.text(&format!("{}%", v.limit), 186.0, 426.0, 44.0, 24.0, 12.5, 600, Align::Center, WHITE);
            switch(c, 427.0, v.auto);
            c.text(v.note.0, X, 459.0, IN, 18.0, 12.0, 600, Align::Left, white(0.88));
            c.text(v.note.1, X, 477.0, IN, 18.0, 11.5, 400, Align::Left, white(0.55));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_wobbles_do_not_animate() {
        assert!(!glides((11.9, 2.5), (11.98, 2.44)));
        assert!(glides((11.9, 2.5), (10.7, 2.5)));
    }
    #[test]
    fn buttons_are_where_they_are_drawn() {
        let at = |x: f32, y: f32| Panel::hit(false, x + M, y + M);
        assert_eq!(at(100.0, 395.0), Some(Act::Clean));
        assert_eq!(at(270.0, 395.0), Some(Act::Deep));
        assert_eq!(at(175.0, 438.0), Some(Act::Less));
        assert_eq!(at(241.0, 438.0), Some(Act::More));
        assert_eq!(at(300.0, 438.0), Some(Act::Auto));
        assert_eq!(at(60.0, 438.0), None);
        assert_eq!(at(100.0, 200.0), Some(Act::Row(0)));
        assert_eq!(at(310.0, 340.0), Some(Act::Close(4)));
        assert_eq!(at(150.0, 25.0), Some(Act::Page(true)));
        let at = |x: f32, y: f32| Panel::hit(true, x + M, y + M);
        assert_eq!(at(300.0, 80.0), Some(Act::Switch(0)));
        assert_eq!(at(300.0, 415.0), Some(Act::Switch(8)));
        assert_eq!(at(300.0, 438.0), Some(Act::Lean));
        assert_eq!(at(60.0, 25.0), Some(Act::Page(false)));
    }
}
