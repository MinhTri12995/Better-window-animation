//! The control center: network, look, music, brightness, sound and battery in one card.
use crate::{card::{Card, M, W}, gfx::*};
use std::rc::Rc;
use windows::{core::*, Win32::Foundation::HWND};

pub const H: f32 = 420.0;
const X: f32 = 16.0;
const IN: f32 = W - 2.0 * X;
const HALF: f32 = 150.0;
const RIGHT: f32 = W - X - HALF;
const BLUE: Rgba = [0.20, 0.52, 1.0, 1.0];
const TILE: f32 = 0.085;

/// What the worker found out. None: this PC has no such thing.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct State { pub wifi: Option<bool>, pub bt: Option<bool>, pub net: String, pub bright: Option<u8>, pub dark: bool, pub song: Option<Song> }
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Song { pub title: String, pub artist: String, pub playing: bool }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Wifi, Bt, WifiPage, BtPage, Dark, Night, Prev, Play, Next, Bright, Volume, Battery, Snip, Lock, Settings, Windows }

pub struct Control { pub card: Card, pub st: State, pub cover: Option<Rc<Image>>, pub over: Option<Act>, pub drag: Option<Act>, pub vol: Option<u8>, pub bat: Option<(u8, bool)>, pub left: Option<u32>, pub dirty: bool, since: f32 }

const BAR: f32 = 26.0;
const Y_MEDIA: f32 = 132.0;
const Y_BRIGHT: f32 = 218.0;
const Y_VOL: f32 = 288.0;
const Y_LAST: f32 = 358.0;

/// Where on a slider the cursor is, 0 to 100.
pub fn level(x: f32) -> u8 { (((x - M - X - 14.0 - BAR / 2.0) / (IN - 28.0 - BAR)).clamp(0.0, 1.0) * 100.0).round() as u8 }

pub fn hit(x: f32, y: f32) -> Option<Act> {
    let (x, y) = (x - M, y - M);
    let at = |x0: f32, y0: f32, w: f32, h: f32| (x0..x0 + w).contains(&x) && (y0..y0 + h).contains(&y);
    if at(X, 16.0, HALF, 54.0) { return Some(if x < X + 48.0 { Act::Wifi } else { Act::WifiPage }); }
    if at(X, 70.0, HALF, 54.0) { return Some(if x < X + 48.0 { Act::Bt } else { Act::BtPage }); }
    if at(RIGHT, 16.0, HALF, 50.0) { return Some(Act::Dark); }
    if at(RIGHT, 74.0, HALF, 50.0) { return Some(Act::Night); }
    for (n, a) in [Act::Prev, Act::Play, Act::Next].into_iter().enumerate() { if at(W - X - 112.0 + n as f32 * 34.0, Y_MEDIA + 20.0, 34.0, 38.0) { return Some(a); } }
    if at(X, Y_BRIGHT + 24.0, IN, 38.0) { return Some(Act::Bright); }
    if at(X, Y_VOL + 24.0, IN, 38.0) { return Some(Act::Volume); }
    if at(X, Y_LAST, HALF, 46.0) { return Some(Act::Battery); }
    for (n, a) in [Act::Snip, Act::Lock, Act::Settings, Act::Windows].into_iter().enumerate() { if at(RIGHT + n as f32 * 38.0, Y_LAST + 4.0, 36.0, 38.0) { return Some(a); } }
    None
}

impl Control {
    pub fn new(g: &Gfx, h: HWND, x: f32) -> Result<Control> {
        Ok(Control { card: Card::new(g, h, H, x)?, st: State::default(), cover: None, over: None, drag: None, vol: None, bat: None, left: None, dirty: true, since: 1.0 })
    }

    pub fn step(&mut self, g: &Gfx, dt: f32) -> Option<bool> {
        let moving = self.card.slide(dt)?;
        self.since += dt;
        // sliders follow the hand at 60 pictures a second; more would only heat the CPU
        if self.dirty && self.since > 0.016 { (self.dirty, self.since) = (false, 0.0); self.draw(g); }
        Some(moving || self.dirty)
    }

    fn draw(&self, g: &Gfx) {
        let s = &self.st;
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            let tile = |x: f32, y: f32, w: f32, h: f32, hot: bool| {
                c.fill(x, y, w, h, 14.0, white(if hot { TILE + 0.06 } else { TILE }));
                c.stroke(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 13.5, 1.0, white(0.06));
            };
            // a round button that lights up while its feature is on
            let knob = |x: f32, y: f32, gl: &str, on: bool, hot: bool, k: Rgba| {
                c.fill(x, y, 32.0, 32.0, 16.0, if on { k } else { white(if hot { 0.28 } else { 0.17 }) });
                if on && hot { c.fill(x, y, 32.0, 32.0, 16.0, white(0.14)); }
                c.glyph(gl, x, y, 32.0, 32.0, 15.0, WHITE);
            };
            let label = |x: f32, y: f32, w: f32, a: &str, b: &str| {
                c.text(a, x, y, w, 18.0, 12.5, 600, Align::Left, white(0.95));
                c.text(b, x, y + 16.0, w, 16.0, 11.0, 400, Align::Left, white(0.55));
            };
            let word = |s: Option<bool>| match s { Some(true) => "Đang bật", Some(false) => "Đang tắt", None => "Không có" };

            tile(X, 16.0, HALF, 108.0, false);
            for (y, a, page, name, gl, on, sub) in [
                (16.0, Act::Wifi, Act::WifiPage, "Wi-Fi", "\u{E701}", s.wifi, if s.wifi == Some(true) && !s.net.is_empty() { s.net.as_str() } else { word(s.wifi) }),
                (70.0, Act::Bt, Act::BtPage, "Bluetooth", "\u{E702}", s.bt, word(s.bt))] {
                if self.over == Some(page) { c.fill(X + 46.0, y + 6.0, HALF - 52.0, 42.0, 9.0, white(0.07)); }
                knob(X + 10.0, y + 11.0, gl, on == Some(true), self.over == Some(a), BLUE);
                label(X + 52.0, y + 10.0, HALF - 60.0, name, sub);
            }
            tile(RIGHT, 16.0, HALF, 50.0, self.over == Some(Act::Dark));
            knob(RIGHT + 9.0, 25.0, "\u{E708}", s.dark, false, [0.48, 0.38, 0.95, 1.0]);
            label(RIGHT + 50.0, 24.0, HALF - 56.0, "Nền tối", word(Some(s.dark)));
            tile(RIGHT, 74.0, HALF, 50.0, self.over == Some(Act::Night));
            knob(RIGHT + 9.0, 83.0, "\u{E793}", false, false, BLUE);
            label(RIGHT + 50.0, 82.0, HALF - 56.0, "Ánh sáng đêm", "Mở cài đặt");

            tile(X, Y_MEDIA, IN, 78.0, false);
            match (&self.cover, &s.song) {
                (Some(im), Some(_)) => c.round_image(im, X + 11.0, Y_MEDIA + 11.0, 56.0, 56.0, 9.0),
                _ => { c.fill(X + 11.0, Y_MEDIA + 11.0, 56.0, 56.0, 9.0, [0.98, 0.30, 0.42, if s.song.is_some() { 0.9 } else { 0.35 }]); c.glyph("\u{E8D6}", X + 11.0, Y_MEDIA + 11.0, 56.0, 56.0, 22.0, white(0.9)); }
            }
            if let Some(m) = &s.song {
                label(X + 78.0, Y_MEDIA + 22.0, IN - 78.0 - 118.0, &m.title, &m.artist);
                for (n, (a, gl)) in [(Act::Prev, "\u{E892}"), (Act::Play, if m.playing { "\u{E769}" } else { "\u{E768}" }), (Act::Next, "\u{E893}")].into_iter().enumerate() {
                    let x = W - X - 112.0 + n as f32 * 34.0;
                    if self.over == Some(a) { c.fill(x, Y_MEDIA + 22.0, 34.0, 34.0, 17.0, white(0.14)); }
                    c.glyph(gl, x, Y_MEDIA + 22.0, 34.0, 34.0, if a == Act::Play { 18.0 } else { 14.0 }, WHITE);
                }
            } else { label(X + 78.0, Y_MEDIA + 22.0, IN - 90.0, "Không có gì đang phát", "Mở nhạc hoặc video để điều khiển ở đây"); }

            for (y, a, name, gl, v) in [(Y_BRIGHT, Act::Bright, "Độ sáng", "\u{E706}", s.bright), (Y_VOL, Act::Volume, "Âm lượng", match self.vol { None | Some(0) => "\u{E74F}", Some(1..=50) => "\u{E993}", _ => "\u{E995}" }, self.vol)] {
                tile(X, y, IN, 62.0, false);
                c.text(name, X + 14.0, y + 6.0, 150.0, 18.0, 12.0, 600, Align::Left, white(0.9));
                c.text(&v.map_or("Không chỉnh được".into(), |v| format!("{v}%")), W - X - 134.0, y + 6.0, 120.0, 18.0, 12.0, 500, Align::Right, white(0.6));
                let (x, w) = (X + 14.0, IN - 28.0);
                c.fill(x, y + 28.0, w, BAR, BAR / 2.0, white(if self.over == Some(a) || self.drag == Some(a) { 0.2 } else { 0.14 }));
                let f = v.unwrap_or(0) as f32 / 100.0;
                c.fill(x, y + 28.0, BAR + (w - BAR) * f, BAR, BAR / 2.0, white(if v.is_some() { 0.95 } else { 0.2 }));
                c.fill(x + (w - BAR) * f + 0.5, y + 28.5, BAR - 1.0, BAR - 1.0, BAR / 2.0 - 0.5, WHITE);
                c.stroke(x + (w - BAR) * f + 0.5, y + 28.5, BAR - 1.0, BAR - 1.0, BAR / 2.0 - 0.5, 1.0, black(0.14));
                // the knob covers the symbol when the bar is nearly empty, so there it moves with it
                c.glyph(gl, x + 1.0, y + 28.0, BAR, BAR, 13.0, [0.25, 0.25, 0.3, 1.0]);
            }

            tile(X, Y_LAST, HALF, 46.0, self.over == Some(Act::Battery));
            match self.bat {
                Some((p, on)) => {
                    let k = if on { [0.2, 0.78, 0.4, 1.0] } else if p <= 20 { [1.0, 0.42, 0.36, 1.0] } else { white(0.92) };
                    c.stroke(X + 13.5, Y_LAST + 16.5, 27.0, 13.0, 4.0, 1.3, white(0.55));
                    c.fill(X + 42.0, Y_LAST + 20.5, 2.0, 5.0, 1.0, white(0.55));
                    c.fill(X + 15.5, Y_LAST + 18.5, 23.0 * p as f32 / 100.0, 9.0, 2.2, k);
                    let sub = match (on, self.left) { (true, _) => "Đang cắm sạc".to_string(), (_, Some(m)) => format!("Còn {} giờ {:02}", m / 60, m % 60), _ => "Đang dùng pin".into() };
                    label(X + 54.0, Y_LAST + 6.0, HALF - 58.0, &format!("{p}%"), &sub);
                }
                None => label(X + 14.0, Y_LAST + 6.0, HALF - 20.0, "Nguồn điện", "Máy không có pin"),
            }
            for (n, (a, gl)) in [(Act::Snip, "\u{E722}"), (Act::Lock, "\u{E72E}"), (Act::Settings, "\u{E713}"), (Act::Windows, "\u{E712}")].into_iter().enumerate() {
                let x = RIGHT + n as f32 * 38.0;
                c.fill(x, Y_LAST + 5.0, 36.0, 36.0, 18.0, white(if self.over == Some(a) { 0.24 } else { 0.11 }));
                c.glyph(gl, x, Y_LAST + 5.0, 36.0, 36.0, 15.0, white(0.93));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn buttons_are_where_they_are_drawn() {
        let at = |x: f32, y: f32| hit(x + M, y + M);
        assert_eq!((at(40.0, 40.0), at(120.0, 40.0)), (Some(Act::Wifi), Some(Act::WifiPage)));
        assert_eq!((at(40.0, 95.0), at(200.0, 40.0), at(200.0, 100.0)), (Some(Act::Bt), Some(Act::Dark), Some(Act::Night)));
        assert_eq!((at(228.0, 170.0), at(262.0, 170.0), at(296.0, 170.0)), (Some(Act::Prev), Some(Act::Play), Some(Act::Next)));
        assert_eq!((at(100.0, 258.0), at(100.0, 328.0)), (Some(Act::Bright), Some(Act::Volume)));
        assert_eq!((at(190.0, 380.0), at(310.0, 380.0)), (Some(Act::Snip), Some(Act::Windows)));
        assert_eq!(at(5.0, 5.0), None);
    }
    #[test]
    fn slider_reaches_both_ends() {
        assert_eq!((level(0.0), level(W + M), level(M + W / 2.0)), (0, 100, 50));
    }
}
