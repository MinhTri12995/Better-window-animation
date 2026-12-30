//! The calendar card, with the Vietnamese lunar date under every day.
use crate::{lang::tr, say};
use crate::{card::{Card, M, W}, gfx::*};
use windows::{core::*, Win32::Foundation::HWND};

pub const H: f32 = 446.0;
const X: f32 = 18.0;
const IN: f32 = W - 2.0 * X;
const CELL: f32 = IN / 7.0;
const GRID: f32 = 150.0;
const ROW: f32 = 39.0;

// ---- dates ----

/// Julian day number of a date.
pub fn jd(d: i64, m: i64, y: i64) -> i64 {
    let a = (14 - m) / 12;
    let (y, m) = (y + 4800 - a, m + 12 * a - 3);
    d + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045
}
fn days_in(m: i64, y: i64) -> i64 { let (a, b) = if m == 12 { (1, y + 1) } else { (m + 1, y) }; jd(1, a, b) - jd(1, m, y) }

// Hồ Ngọc Đức's method: new moons and the sun's position, both for UTC+7.
const TZ: f64 = 7.0 / 24.0;
fn new_moon(k: i64) -> i64 {
    let k = k as f64;
    let t = k / 1236.85;
    let r = std::f64::consts::PI / 180.0;
    let j = 2415020.75933 + 29.53058868 * k + 0.0001178 * t * t - 0.000000155 * t * t * t + 0.00033 * ((166.56 + 132.87 * t - 0.009173 * t * t) * r).sin();
    let m = (359.2242 + 29.10535608 * k - 0.0000333 * t * t - 0.00000347 * t * t * t) * r;
    let p = (306.0253 + 385.81691806 * k + 0.0107306 * t * t + 0.00001236 * t * t * t) * r;
    let f = (21.2964 + 390.67050646 * k - 0.0016528 * t * t - 0.00000239 * t * t * t) * r;
    let c = (0.1734 - 0.000393 * t) * m.sin() + 0.0021 * (2.0 * m).sin() - 0.4068 * p.sin() + 0.0161 * (2.0 * p).sin() - 0.0004 * (3.0 * p).sin()
        + 0.0104 * (2.0 * f).sin() - 0.0051 * (m + p).sin() - 0.0074 * (m - p).sin() + 0.0004 * (2.0 * f + m).sin() - 0.0004 * (2.0 * f - m).sin()
        - 0.0006 * (2.0 * f + p).sin() + 0.0010 * (2.0 * f - p).sin() + 0.0005 * (2.0 * p + m).sin();
    let dt = if t < -11.0 { 0.001 + 0.000839 * t + 0.0002261 * t * t } else { -0.000278 + 0.000265 * t + 0.000262 * t * t };
    (j + c - dt + 0.5 + TZ).floor() as i64
}
/// Which twelfth of its yearly path the sun is in at the start of a day.
fn sun(day: i64) -> i64 {
    let t = (day as f64 - 2451545.5 - TZ) / 36525.0;
    let r = std::f64::consts::PI / 180.0;
    let m = (357.52910 + 35999.05030 * t - 0.0001559 * t * t - 0.00000048 * t * t * t) * r;
    let l0 = 280.46645 + 36000.76983 * t + 0.0003032 * t * t;
    let dl = (1.914600 - 0.004817 * t - 0.000014 * t * t) * m.sin() + (0.019993 - 0.000101 * t) * (2.0 * m).sin() + 0.000290 * (3.0 * m).sin();
    ((l0 + dl).rem_euclid(360.0) / 30.0) as i64
}
fn month11(y: i64) -> i64 {
    let k = ((jd(31, 12, y) - 2415021) as f64 / 29.530588853) as i64;
    let n = new_moon(k);
    if sun(n) >= 9 { new_moon(k - 1) } else { n }
}
fn leap_offset(a11: i64) -> i64 {
    let k = ((a11 as f64 - 2415021.076998695) / 29.530588853 + 0.5).floor() as i64;
    let mut last = sun(new_moon(k + 1));
    for i in 2..15 { let s = sun(new_moon(k + i)); if s == last { return i - 1; } last = s; }
    14
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lunar { pub d: i64, pub m: i64, pub y: i64, pub leap: bool }

pub fn lunar(d: i64, m: i64, y: i64) -> Lunar {
    let n = jd(d, m, y);
    let k = ((n as f64 - 2415021.076998695) / 29.530588853) as i64;
    let mut start = new_moon(k + 1);
    if start > n { start = new_moon(k); }
    let (mut a, mut b) = (month11(y), month11(y));
    let mut ly;
    if a >= start { ly = y; a = month11(y - 1); } else { ly = y + 1; b = month11(y + 1); }
    let diff = (start - a) / 29;
    let (mut lm, mut leap) = (diff + 11, false);
    if b - a > 365 { let l = leap_offset(a); if diff >= l { lm = diff + 10; leap = diff == l; } }
    if lm > 12 { lm -= 12; }
    if lm >= 11 && diff < 4 { ly -= 1; }
    Lunar { d: n - start + 1, m: lm, y: ly, leap }
}

pub fn year_name(y: i64) -> String {
    const A: [&str; 10] = ["Canh", "Tân", "Nhâm", "Quý", "Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ"]; // vi
    const B: [&str; 12] = ["Thân", "Dậu", "Tuất", "Hợi", "Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi"]; // vi
    format!("{} {}", A[(y % 10) as usize], B[(y % 12) as usize])
}

/// Vietnam's public holidays and the days families keep.
fn holiday(d: i64, m: i64, l: Lunar) -> Option<&'static str> {
    Some(match (d, m) { (1, 1) => tr("Tết Dương lịch", "New Year's Day"), (30, 4) => tr("Ngày Thống nhất", "Reunification Day"), (1, 5) => tr("Quốc tế Lao động", "Labour Day"), (2, 9) => tr("Quốc khánh", "National Day"), (25, 12) => tr("Giáng sinh", "Christmas"), _ => {
        if l.leap { return None; }
        match (l.d, l.m) { (1, 1) => tr("Mùng 1 Tết", "Lunar New Year"), (2, 1) => tr("Mùng 2 Tết", "Lunar New Year, day 2"), (3, 1) => tr("Mùng 3 Tết", "Lunar New Year, day 3"), (10, 3) => tr("Giỗ Tổ Hùng Vương", "Hung Kings' Day"), (15, 8) => tr("Trung thu", "Mid-Autumn Festival"), (23, 12) => tr("Ông Công Ông Táo", "Kitchen Gods' Day"), _ => return None }
    } })
}

// ---- the card ----

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Back, Forward, Today, Day(i64), Notices }

pub struct Cal { pub card: Card, today: (i64, i64, i64), page: (i64, i64), pick: i64, pub over: Option<Act>, pub dirty: bool, time: String }

/// The first cell's day; weeks begin on Monday, so it may be zero or below.
fn first(m: i64, y: i64) -> i64 { 1 - jd(1, m, y).rem_euclid(7) }

impl Cal {
    pub fn new(g: &Gfx, h: HWND, x: f32, today: (i64, i64, i64)) -> Result<Cal> {
        Ok(Cal { card: Card::new(g, h, H, x)?, today, page: (today.1, today.2), pick: today.0, over: None, dirty: true, time: String::new() })
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Act> {
        let (x, y) = (x - M, y - M);
        if (92.0..122.0).contains(&y) {
            if (W - X - 30.0..W - X).contains(&x) { return Some(Act::Forward); }
            if (W - X - 62.0..W - X - 30.0).contains(&x) { return Some(Act::Back); }
            if (X..200.0).contains(&x) { return Some(Act::Today); }
        }
        if (GRID..GRID + 6.0 * ROW).contains(&y) && (X..W - X).contains(&x) {
            let d = first(self.page.0, self.page.1) + ((y - GRID) / ROW) as i64 * 7 + ((x - X) / CELL) as i64;
            return (1..=days_in(self.page.0, self.page.1)).contains(&d).then_some(Act::Day(d));
        }
        ((394.0..430.0).contains(&y) && (X..W - X).contains(&x)).then_some(Act::Notices)
    }

    pub fn act(&mut self, a: Act) {
        match a {
            Act::Back | Act::Forward => {
                let n = self.page.1 * 12 + self.page.0 - 1 + if a == Act::Back { -1 } else { 1 };
                // the lunar formulas are checked for this range
                if !(1900 * 12..2200 * 12).contains(&n) { return; }
                self.page = (n % 12 + 1, n / 12);
                self.pick = if self.page == (self.today.1, self.today.2) { self.today.0 } else { 1 };
            }
            Act::Today => { self.page = (self.today.1, self.today.2); self.pick = self.today.0; }
            Act::Day(d) => self.pick = d,
            Act::Notices => {}
        }
        self.dirty = true;
    }

    pub fn tick(&mut self, time: String, today: (i64, i64, i64)) { if self.time != time || self.today != today { (self.time, self.today, self.dirty) = (time, today, true); } }

    pub fn step(&mut self, g: &Gfx, dt: f32) -> Option<bool> {
        let m = self.card.slide(dt)?;
        if self.dirty { self.dirty = false; self.draw(g); }
        Some(m)
    }

    fn draw(&self, g: &Gfx) {
        let (m, y) = self.page;
        let l = lunar(self.pick, m, y);
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            c.text(&self.time, X, 10.0, 150.0, 48.0, 38.0, 600, Align::Left, WHITE);
            let day = crate::alarm::name(jd(self.pick, m, y).rem_euclid(7) as usize);
            c.text(&format!("{day}, {:02}/{m:02}/{y}", self.pick), 130.0, 15.0, W - X - 130.0, 20.0, 13.0, 600, Align::Right, white(0.95));
            c.text(&say!("Âm lịch {}/{}{} {}", "Lunar {}/{}{} {}", l.d, l.m, if l.leap { tr(" nhuận", " (leap)") } else { "" }, year_name(l.y)), 130.0, 34.0, W - X - 130.0, 18.0, 12.0, 400, Align::Right, white(0.6));
            if let Some(h) = holiday(self.pick, m, l) { c.text(h, X, 60.0, IN, 20.0, 12.5, 600, Align::Right, [1.0, 0.55, 0.45, 1.0]); }
            c.fill(X, 84.0, IN, 1.0, 0.0, white(0.1));
            c.text(&say!("Tháng {m}, {y}", "{m:02} / {y}"), X, 92.0, 180.0, 30.0, 14.5, 700, Align::Left, white(if self.over == Some(Act::Today) { 1.0 } else { 0.92 }));
            for (a, gl, x) in [(Act::Back, "\u{E76B}", W - X - 62.0), (Act::Forward, "\u{E76C}", W - X - 30.0)] {
                c.fill(x + 1.0, 93.0, 28.0, 28.0, 14.0, white(if self.over == Some(a) { 0.22 } else { 0.09 }));
                c.glyph(gl, x + 1.0, 93.0, 28.0, 28.0, 11.0, WHITE);
            }
            for (n, t) in (0..7).map(crate::alarm::short).enumerate() { c.text(t, X + n as f32 * CELL, 127.0, CELL, 18.0, 11.0, 600, Align::Center, white(0.45)); }
            let (f, last) = (first(m, y), days_in(m, y));
            for n in 0..42 {
                let d = f + n;
                if d < 1 || d > last { continue; }
                let (x, y0) = (X + (n % 7) as f32 * CELL, GRID + (n / 7) as f32 * ROW);
                let l = lunar(d, m, y);
                let now = (d, m, y) == self.today;
                let (bx, bw) = (x + 3.0, CELL - 6.0);
                if now { c.fill(bx, y0 + 1.0, bw, ROW - 3.0, 10.0, [0.20, 0.52, 1.0, 1.0]); }
                else if self.over == Some(Act::Day(d)) { c.fill(bx, y0 + 1.0, bw, ROW - 3.0, 10.0, white(0.12)); }
                if d == self.pick && !now { c.stroke(bx + 0.5, y0 + 1.5, bw - 1.0, ROW - 4.0, 9.5, 1.2, white(0.6)); }
                let red = holiday(d, m, l).is_some() || n % 7 == 6;
                c.text(&d.to_string(), x, y0 + 3.0, CELL, 19.0, 13.5, 600, Align::Center, if now { WHITE } else if red { [1.0, 0.55, 0.47, 1.0] } else { white(0.93) });
                let t = if l.d == 1 || d == 1 { format!("{}/{}", l.d, l.m) } else { l.d.to_string() };
                c.text(&t, x, y0 + 20.0, CELL, 13.0, 9.5, 500, Align::Center, if now { white(0.85) } else if l.d == 1 || l.d == 15 { [1.0, 0.78, 0.4, 0.95] } else { white(0.42) });
            }
            c.fill(X, 394.0, IN, 36.0, 11.0, white(if self.over == Some(Act::Notices) { 0.2 } else { 0.1 }));
            c.text(tr("Mở thông báo", "Open notifications"), X, 393.0, IN, 36.0, 13.0, 600, Align::Center, white(0.95));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lunar_dates_match_the_published_calendar() {
        let l = |d, m, y| { let l = lunar(d, m, y); (l.d, l.m, l.y, l.leap) };
        assert_eq!(l(10, 2, 2024), (1, 1, 2024, false));
        assert_eq!(l(29, 1, 2025), (1, 1, 2025, false));
        assert_eq!(l(28, 1, 2025), (29, 12, 2024, false));
        assert_eq!(l(25, 7, 2025), (1, 6, 2025, true));
        assert_eq!(l(17, 2, 2026), (1, 1, 2026, false));
        assert_eq!(l(25, 9, 2026), (15, 8, 2026, false));
        assert_eq!(l(22, 1, 2023), (1, 1, 2023, false));
        assert_eq!(l(22, 3, 2023), (1, 2, 2023, true));
        // Vietnam and China differ here: Tết 2007 fell on 17 February in Vietnam
        assert_eq!(l(17, 2, 2007), (1, 1, 2007, false));
    }
    #[test]
    fn year_names() { assert_eq!((year_name(2024), year_name(2025), year_name(2026)), ("Giáp Thìn".into(), "Ất Tỵ".into(), "Bính Ngọ".into())); }
    #[test]
    fn months_begin_on_the_right_weekday() {
        // 1 December 2026 is a Tuesday, 1 February 2027 a Monday
        assert_eq!((first(12, 2026), first(2, 2027)), (0, 1));
        assert_eq!((days_in(2, 2024), days_in(2, 2026), days_in(12, 2026)), (29, 28, 31));
    }
}
