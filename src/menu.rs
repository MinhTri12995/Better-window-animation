//! Menus in Lumen's own glass: the one behind the moon, and the small lists that a right click opens.
use crate::{card::{Card, M}, gfx::*, lang::tr, motion::Spring};
use windows::{core::*, Win32::Foundation::HWND};

const RED: Rgba = [0.90, 0.28, 0.26, 1.0];
const HOME: f32 = 288.0;
const RULE: f32 = 391.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Look { Tile(Rgba), Line(Rgba), Mode(Rgba, bool), Round, Plain(bool), Rule }
#[derive(Clone, PartialEq, Debug)]
pub struct Item { pub id: usize, look: Look, glyph: &'static str, text: String, at: [f32; 4] }

/// What the menu was opened for.
pub enum For { Home, Dock(Option<(String, Vec<isize>)>), Row(usize, crate::ram::Use) }

pub struct Menu { pub card: Card, pub from: For, pub items: Vec<Item>, over: Option<usize>, sure: Option<usize>, light: (Spring, f32), dirty: bool, w: f32 }

/// Restarting and shutting down ask once more, on the button itself.
fn asks(id: usize) -> bool { matches!(id, 45 | 46) }

/// The number of the first mode, the others follow.
pub const MODES: usize = 60;
/// The menu behind the moon, and how high it is. `on` is the mode that runs and what stands below it instead of its name.
pub fn home(on: Option<(crate::focus::Mode, String)>) -> (Vec<Item>, f32, f32) {
    let mut l = vec![];
    let w = (HOME - 24.0 - 16.0) / 3.0;
    for (n, (id, glyph, text, k)) in [(41, "\u{E9D9}", tr("Tác vụ", "Tasks"), [0.24, 0.55, 1.0, 1.0]), (47, "\u{EA8F}", tr("Báo thức", "Alarms"), [0.95, 0.36, 0.34, 1.0]), (48, "\u{F0E3}", "Clipboard", [0.95, 0.60, 0.18, 1.0])].into_iter().enumerate() {
        l.push(Item { id, look: Look::Tile(k), glyph, text: text.into(), at: [12.0 + n as f32 * (w + 8.0), 12.0, w, 80.0] });
    }
    for (n, (id, glyph, text, k)) in [(49, "\u{E7C4}", tr("Toàn cảnh cửa sổ", "All windows"), [0.20, 0.68, 0.56, 1.0]), (50, "\u{E9D2}", tr("Chế độ và thống kê", "Modes and statistics"), [0.90, 0.42, 0.30, 1.0]), (29, "\u{E713}", tr("Cài đặt Lumen", "Lumen settings"), [0.52, 0.42, 0.98, 1.0]), (40, "\u{E770}", tr("Cài đặt Windows", "Windows settings"), [0.18, 0.60, 0.86, 1.0]), (25, "\u{E70E}", tr("Khay của Windows", "Windows tray"), [0.45, 0.47, 0.52, 1.0])].into_iter().enumerate() {
        l.push(Item { id, look: Look::Line(k), glyph, text: text.into(), at: [8.0, 184.0 + n as f32 * 40.0, HOME - 16.0, 38.0] });
    }
    let w = (HOME - 16.0) / 4.0;
    for (n, m) in crate::focus::Mode::ALL.into_iter().enumerate() {
        let run = on.as_ref().filter(|o| o.0 == m);
        l.push(Item { id: MODES + n, look: Look::Mode(m.color(), run.is_some()), glyph: m.glyph(), text: run.map_or(m.name().into(), |o| o.1.clone()), at: [8.0 + n as f32 * w, 102.0, w, 74.0] });
    }
    l.push(Item { id: 0, look: Look::Rule, glyph: "", text: String::new(), at: [20.0, RULE, HOME - 40.0, 1.0] });
    let w = (HOME - 16.0) / 4.0;
    for (n, (id, glyph, text)) in [(43, "\u{E72E}", tr("Khoá", "Lock")), (44, "\u{E708}", tr("Ngủ", "Sleep")), (45, "\u{E72C}", tr("Khởi động lại", "Restart")), (46, "\u{E7E8}", tr("Tắt máy", "Shut down"))].into_iter().enumerate() {
        l.push(Item { id, look: Look::Round, glyph, text: text.into(), at: [8.0 + n as f32 * w, RULE + 9.0, w, 72.0] });
    }
    (l, HOME, RULE + 89.0)
}

/// A plain list from (number, text, ticked); number 0 draws a line.
pub fn list(g: &Gfx, m: &[(usize, String, bool)]) -> (Vec<Item>, f32, f32) {
    let w = m.iter().map(|x| g.measure(&x.1, 13.0, 500) + 84.0).fold(200.0, f32::max).min(340.0).ceil();
    let mut y = 7.0;
    let l = m.iter().map(|(id, text, on)| {
        let h = if *id == 0 { 11.0 } else { 34.0 };
        y += h;
        Item { id: *id, look: if *id == 0 { Look::Rule } else { Look::Plain(*on) }, glyph: glyph(*id), text: text.clone(), at: if *id == 0 { [16.0, y - 6.0, w - 32.0, 1.0] } else { [7.0, y - h, w - 14.0, h] } }
    }).collect();
    (l, w, y + 7.0)
}

fn glyph(id: usize) -> &'static str {
    match id { 1 => "\u{E8A7}", 2 => "\u{E718}", 3 => "\u{E711}", 4 => "\u{E74D}", 5 => "\u{E7FC}", 11 => "\u{EA99}", 12 => "\u{E83D}", 13 => "\u{E711}", 14 => "\u{E7E8}", 20 => "\u{E8A3}", 22 => "\u{E70D}", 29 => "\u{E713}", _ => "\u{E737}" }
}

impl Menu {
    /// `x` is where it grows from; `up` when that is its lower edge.
    pub fn new(g: &Gfx, h: HWND, (items, w, height): (Vec<Item>, f32, f32), x: f32, up: bool, from: For) -> Result<Menu> {
        let mut card = Card::sized(g, h, w, height, x)?;
        if up { card.rise(x, height + 2.0 * M)?; }
        Ok(Menu { card, from, items, over: None, sure: None, light: (Spring::new(0.0, 30.0, 0.9), 0.0), dirty: true, w })
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = (x - M, y - M);
        self.items.iter().position(|i| i.id != 0 && (i.at[0]..i.at[0] + i.at[2]).contains(&x) && (i.at[1]..i.at[1] + i.at[3]).contains(&y))
    }
    pub fn point(&mut self, n: Option<usize>) {
        if self.over == n { return; }
        self.over = n;
        // looking elsewhere takes the question back
        if self.sure != n { self.sure = None; }
        self.dirty = true;
    }
    /// The next one in reading order; tiles and round buttons also answer to left and right.
    pub fn arrow(&mut self, d: i32) {
        let n = self.items.len() as i32;
        let mut k = self.over.map_or(if d > 0 { -1 } else { n }, |o| o as i32);
        for _ in 0..n { k = (k + d).rem_euclid(n); if self.items[k as usize].id != 0 { break; } }
        self.point(Some(k as usize));
    }
    /// The number behind a line, unless it wants a second click first.
    pub fn take(&mut self, n: usize) -> Option<usize> {
        let id = self.items.get(n)?.id;
        if asks(id) && self.sure != Some(n) { (self.over, self.sure, self.dirty) = (Some(n), Some(n), true); return None; }
        Some(id)
    }
    pub fn chosen(&self) -> Option<usize> { self.over }

    pub fn step(&mut self, g: &Gfx, dt: f32) -> Option<bool> {
        let m = self.card.slide(dt)?;
        let to = if self.over.is_some() { 1.0 } else { 0.0 };
        let glide = self.light.0.step(to, dt);
        if self.dirty || glide { self.dirty = false; self.draw(g); }
        Some(m | glide)
    }

    fn draw(&self, g: &Gfx) {
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            for (n, i) in self.items.iter().enumerate() {
                let [x, y, w, h] = i.at;
                let on = self.over == Some(n);
                let sure = self.sure == Some(n);
                match i.look {
                    Look::Rule => c.fill(x, y, w, 0.8, 0.0, white(0.12)),
                    Look::Tile(k) => {
                        c.fill(x, y, w, h, 15.0, white(if on { 0.17 } else { 0.085 }));
                        c.fill(x + w / 2.0 - 18.0, y + 11.0, 36.0, 36.0, 18.0, k);
                        c.glyph(i.glyph, x + w / 2.0 - 18.0, y + 11.0, 36.0, 36.0, 16.0, WHITE);
                        c.text(&i.text, x, y + 52.0, w, 20.0, 12.0, 600, Align::Center, white(0.93));
                    }
                    Look::Line(k) => {
                        if on { c.fill(x, y, w, h, 11.0, white(0.13)); }
                        c.fill(x + 10.0, y + 6.0, 26.0, 26.0, 7.5, k);
                        c.glyph(i.glyph, x + 10.0, y + 6.0, 26.0, 26.0, 13.0, WHITE);
                        c.text(&i.text, x + 47.0, y, w - 80.0, h - 1.0, 13.0, 500, Align::Left, white(0.95));
                        c.glyph("\u{E76C}", x + w - 28.0, y, 18.0, h, 9.0, white(if on { 0.8 } else { 0.32 }));
                    }
                    Look::Mode(k, run) => {
                        let mid = x + w / 2.0;
                        // a ring around the one that runs
                        if run { c.fill(mid - 24.0, y + 1.0, 48.0, 48.0, 24.0, [k[0], k[1], k[2], 0.35]); }
                        c.fill(mid - 21.0, y + 4.0, 42.0, 42.0, 21.0, if run { k } else { white(if on { 0.24 } else { 0.11 }) });
                        c.glyph(i.glyph, mid - 21.0, y + 4.0, 42.0, 42.0, 17.0, if run || on { WHITE } else { [k[0] * 0.6 + 0.4, k[1] * 0.6 + 0.4, k[2] * 0.6 + 0.4, 1.0] });
                        c.text(&i.text, x - 2.0, y + 52.0, w + 4.0, 18.0, 11.0, if run { 700 } else { 500 }, Align::Center, white(if run || on { 1.0 } else { 0.78 }));
                    }
                    Look::Round => {
                        c.fill(x + w / 2.0 - 21.0, y + 4.0, 42.0, 42.0, 21.0, if sure { RED } else { white(if on { 0.24 } else { 0.11 }) });
                        c.glyph(i.glyph, x + w / 2.0 - 21.0, y + 4.0, 42.0, 42.0, 16.0, WHITE);
                        c.text(if sure { tr("Chắc chưa?", "Sure?") } else { &i.text }, x - 2.0, y + 50.0, w + 4.0, 18.0, 10.5, 500, Align::Center, if sure { [1.0, 0.62, 0.58, 1.0] } else { white(0.72) });
                    }
                    Look::Plain(tick) => {
                        let bad = matches!(i.id, 4 | 14);
                        if on { c.fill(x, y, w, h, 10.0, if bad { RED } else { [0.20, 0.52, 1.0, 1.0] }); }
                        let k = if bad && !on { [1.0, 0.52, 0.48, 1.0] } else { white(if on { 1.0 } else { 0.94 }) };
                        c.glyph(i.glyph, x + 9.0, y, 20.0, h, 13.5, if bad { k } else { white(if on { 1.0 } else { 0.66 }) });
                        c.text(&i.text, x + 39.0, y, self.w - 84.0 + 8.0, h - 1.0, 13.0, 500, Align::Left, k);
                        if tick { c.glyph("\u{E73E}", x + w - 28.0, y, 20.0, h, 11.0, white(if on { 1.0 } else { 0.75 })); }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_in_the_moon_menu_overlaps_or_sticks_out() {
        let (l, w, h) = home(Some((crate::focus::Mode::Study, "25:00".into())));
        for (n, a) in l.iter().enumerate() {
            assert!(a.at[0] >= 0.0 && a.at[0] + a.at[2] <= w && a.at[1] + a.at[3] <= h, "{a:?}");
            for b in &l[n + 1..] {
                let apart = |i: usize| a.at[i] + a.at[i + 2] <= b.at[i] + 0.01 || b.at[i] + b.at[i + 2] <= a.at[i] + 0.01;
                assert!(apart(0) || apart(1), "{a:?} {b:?}");
            }
        }
        // ending the session is the one thing that asks first
        assert!(l.iter().filter(|i| asks(i.id)).count() == 2);
    }
}
