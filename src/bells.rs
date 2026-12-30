//! The card for alarms, reminders and timers, and the banner that comes down when one rings.
use crate::{lang::tr, say};
use crate::{alarm::{self, Item, Kind}, card::{Card, M, W}, gfx::*, motion::Spring, rows::Rows};
use windows::{core::*, Foundation::TimeSpan, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::Foundation::HWND};

pub const H: f32 = 506.0;
const X: f32 = 14.0;
const IN: f32 = W - 2.0 * X;
const LIST: f32 = 164.0;
const VIEW: f32 = 306.0;
const LOW: f32 = 62.0;
const HIGH: f32 = 108.0;
const BLUE: Rgba = [0.20, 0.52, 1.0, 1.0];
const SOFT: Rgba = [0.55, 0.77, 1.0, 1.0];
const GREEN: Rgba = [0.2, 0.78, 0.4, 1.0];
const QUICK: [i64; 5] = [300, 600, 1500, 2700, 3600];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Add, Quick(i64), Row(usize), Switch(usize), Drop(usize), Day(usize, u8), Move(usize, i64) }

#[derive(Clone, PartialEq)]
pub struct Line { kind: Kind, time: String, text: String, sub: String, on: bool, days: u8, open: bool, over: Option<Act>, part: u16 }

pub struct Bells { pub card: Card, pub input: String, over: Option<Act>, pub dirty: bool, open: Option<u64>, ids: Vec<u64>, rows: Rows<u64, Line>, shake: f32 }

/// What is left of a timer, as a clock shows it.
pub fn down(s: i64) -> String { let s = s.max(0); if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) } }

/// Running timers first, then what rings next, then what is switched off.
fn order(all: &[Item]) -> Vec<&Item> { let mut v: Vec<&Item> = all.iter().collect(); v.sort_by_key(|a| (!a.on, a.kind != Kind::Timer, a.next)); v }

impl Bells {
    pub fn new(g: &Gfx, h: HWND, x: f32) -> Result<Bells> {
        let card = Card::new(g, h, H, x)?;
        let rows = Rows::new(g, M + X, M + LIST, IN, VIEW)?;
        card.body.Children()?.InsertAtTop(&rows.area)?;
        Ok(Bells { card, input: String::new(), over: None, dirty: true, open: None, ids: vec![], rows, shake: 0.0 })
    }
    pub fn id(&self, n: usize) -> Option<u64> { self.ids.get(n).copied() }
    pub fn toggle(&mut self, n: usize) { let i = self.id(n); self.open = if self.open == i { None } else { i }; self.dirty = true; }
    pub fn refuse(&mut self) { self.shake = 1.0; }
    pub fn wheel(&mut self, d: f32) { self.rows.wheel(d); }
    pub fn point(&mut self, a: Option<Act>) { if self.over != a { (self.over, self.dirty) = (a, true); } }

    pub fn hit(&self, x: f32, y: f32) -> Option<Act> {
        let (x, y) = (x - M - X, y - M);
        if !(0.0..IN).contains(&x) { return None; }
        if (48.0..86.0).contains(&y) && x > IN - 40.0 { return Some(Act::Add); }
        if (118.0..148.0).contains(&y) { return QUICK.get((x / (IN / 5.0)) as usize).map(|q| Act::Quick(*q)); }
        let (n, r) = self.rows.at(y - LIST)?;
        if r < LOW { return Some(if x > IN - 52.0 { Act::Switch(n) } else { Act::Row(n) }); }
        if x < 7.0 * 28.0 + 8.0 { return Some(Act::Day(n, ((x - 8.0).max(0.0) / 28.0) as u8)); }
        Some(if x < 238.0 { Act::Move(n, -5) } else if x < 272.0 { Act::Move(n, 5) } else { Act::Drop(n) })
    }

    pub fn step(&mut self, g: &Gfx, dt: f32, all: &[Item]) -> Option<bool> {
        let mut moving = self.card.slide(dt)?;
        if self.shake > 0.0 {
            self.shake = (self.shake - dt / 0.4).max(0.0);
            let _ = self.card.face.SetOffset(v3(M + (self.shake * 22.0).sin() * 7.0 * self.shake, M));
            moving = true;
        }
        if std::mem::take(&mut self.dirty) {
            let now = alarm::now();
            self.draw(g, now);
            let mut v = order(all);
            // while one is being changed the rows stay where they are, or it would jump away from the hand
            if self.open.is_some() && v.len() == self.ids.len() && v.iter().all(|a| self.ids.contains(&a.id)) { v.sort_by_key(|a| self.ids.iter().position(|i| *i == a.id)); }
            self.ids = v.iter().map(|a| a.id).collect();
            let items = v.iter().enumerate().map(|(n, a)| {
                let open = self.open == Some(a.id) && a.kind != Kind::Timer;
                let timer = a.kind == Kind::Timer;
                let line = Line { kind: a.kind, time: if timer { down(a.next - now) } else { alarm::hm(a.next) }, on: a.on, days: a.days, open,
                    text: if !a.text.is_empty() { a.text.clone() } else { match a.kind { Kind::Alarm => tr("Báo thức", "Alarm"), Kind::Remind => tr("Nhắc hẹn", "Reminder"), Kind::Timer => tr("Đếm ngược", "Timer") }.into() },
                    sub: if timer { say!("Reo lúc {}", "Rings at {}", alarm::hm(a.next)) } else if !a.on { if a.days == 0 { tr("Đã tắt", "Off").into() } else { say!("{} · đang tắt", "{} · off", alarm::repeat(a.days)) } }
                        else if a.days != 0 { say!("{} · còn {}", "{} · in {}", alarm::repeat(a.days), alarm::left(a.next - now + 59)) } else { say!("{} · còn {}", "{} · in {}", alarm::day(a.next, now), alarm::left(a.next - now + 59)) },
                    over: self.over.filter(|o| matches!(o, Act::Row(i) | Act::Switch(i) | Act::Drop(i) | Act::Day(i, _) | Act::Move(i, _) if *i == n)).map(|o| if let Act::Row(_) = o { Act::Row(0) } else { o }),
                    part: if timer { ((a.next - now) * 280 / a.span.max(1)).clamp(0, 280) as u16 } else { 0 } };
                (a.id, if open { HIGH } else { LOW }, line)
            }).collect();
            self.rows.set(items);
        }
        moving |= self.rows.step(g, dt, line);
        Some(moving)
    }

    fn draw(&self, g: &Gfx, now: i64) {
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            c.text(tr("Báo thức & nhắc hẹn", "Alarms & reminders"), X + 4.0, 10.0, 240.0, 30.0, 17.0, 700, Align::Left, WHITE);
            c.text(&alarm::hm(now), W - X - 84.0, 10.0, 80.0, 30.0, 14.0, 600, Align::Right, white(0.6));
            c.fill(X, 48.0, IN, 38.0, 12.0, white(0.10));
            let got = alarm::parse(&self.input, now);
            c.stroke(X + 0.5, 48.5, IN - 1.0, 37.0, 11.5, 1.0, if got.is_some() { [0.45, 0.68, 1.0, 0.8] } else { white(0.10) });
            if self.input.is_empty() { c.text(tr("Gõ: 7h30 dậy, 20 phút nữa lấy đồ…", "Try: 7:30am wake up, in 20 min tea…"), X + 13.0, 48.0, IN - 60.0, 37.0, 13.0, 400, Align::Left, white(0.45)); }
            else {
                // the end of a long line matters more than its start
                let mut t = self.input.as_str();
                while g.measure(t, 13.5, 500) > IN - 66.0 { let mut c = t.chars(); c.next(); t = c.as_str(); }
                c.text(t, X + 13.0, 48.0, IN - 56.0, 37.0, 13.5, 500, Align::Left, WHITE);
                c.fill(X + 14.0 + g.measure(t, 13.5, 500), 58.0, 1.5, 18.0, 0.7, SOFT);
            }
            c.fill(W - X - 34.0, 52.0, 30.0, 30.0, 9.0, if got.is_some() { BLUE } else { white(0.08) });
            c.glyph("\u{E710}", W - X - 34.0, 52.0, 30.0, 30.0, 13.0, white(if got.is_some() { 1.0 } else { 0.35 }));
            let (t, k) = match &got {
                Some(a) => (say!("Enter để thêm: {} {}{}", "Enter to add: {} {}{}", if a.days != 0 { alarm::repeat(a.days) } else { alarm::day(a.next, now) }, alarm::hm(a.next), if a.days == 0 { say!(", còn {}", ", in {}", alarm::left(a.next - now)) } else { String::new() }), SOFT),
                None if self.input.is_empty() => (tr("Hoặc bấm để đếm ngược ngay", "Or start a timer right away").to_string(), white(0.5)),
                None => (tr("Thêm giờ vào nhé, ví dụ 15h hoặc 10 phút", "Add a time, such as 3pm or 10 min").to_string(), [1.0, 0.74, 0.35, 1.0]),
            };
            c.text(&t, X + 4.0, 90.0, IN - 8.0, 22.0, 11.5, 500, Align::Left, k);
            let w = IN / 5.0;
            for (n, s) in QUICK.iter().enumerate() {
                c.fill(X + n as f32 * w + 2.0, 118.0, w - 4.0, 30.0, 15.0, white(if self.over == Some(Act::Quick(*s)) { 0.2 } else { 0.09 }));
                c.text(&alarm::left(*s), X + n as f32 * w, 118.0, w, 29.0, 11.5, 600, Align::Center, white(0.88));
            }
            if self.ids.is_empty() {
                c.glyph("\u{EA8F}", 0.0, 250.0, W, 50.0, 34.0, white(0.22));
                c.text(tr("Chưa có gì để nhắc", "Nothing to remind you of"), 0.0, 304.0, W, 22.0, 13.5, 600, Align::Center, white(0.75));
                c.text(tr("Gõ một câu ở trên, Lumen tự hiểu giờ và ngày", "Type a line above, Lumen finds the time and day"), 0.0, 326.0, W, 20.0, 11.5, 400, Align::Center, white(0.48));
            }
            c.text(tr("Bấm vào một mục để chọn ngày lặp lại", "Click an item to pick the days it repeats"), 0.0, H - 30.0, W, 20.0, 10.5, 400, Align::Center, white(0.4));
        });
    }
}

fn line(c: &Cv, l: &Line, h: f32) {
    let a = if l.on { 1.0 } else { 0.5 };
    c.fill(0.0, 0.0, IN, h - 6.0, 14.0, white(if l.over == Some(Act::Row(0)) { 0.10 } else { 0.06 }));
    if l.kind == Kind::Timer { c.fill(16.0, LOW - 14.0, 280.0, 3.0, 1.5, white(0.10)); c.fill(16.0, LOW - 14.0, l.part as f32, 3.0, 1.5, [1.0, 0.68, 0.28, 1.0]); }
    c.text(&l.time, 14.0, 5.0, 88.0, 42.0, if l.time.len() > 5 { 17.0 } else { 24.0 }, 600, Align::Left, if l.kind == Kind::Timer { [1.0, 0.74, 0.38, 1.0] } else { white(a) });
    let x = 100.0;
    c.text(&l.text, x, 8.0, IN - x - 58.0, 20.0, 13.0, 600, Align::Left, white(0.95 * a));
    c.text(&l.sub, x, 26.0, IN - x - 58.0, 17.0, 11.0, 400, Align::Left, if l.on { SOFT } else { white(0.4) });
    if l.kind == Kind::Timer {
        c.fill(IN - 44.0, 12.0, 30.0, 30.0, 15.0, white(if matches!(l.over, Some(Act::Switch(_))) { 0.24 } else { 0.10 }));
        c.glyph("\u{E711}", IN - 44.0, 12.0, 30.0, 30.0, 10.0, white(0.9));
    } else {
        c.fill(IN - 50.0, 16.0, 38.0, 22.0, 11.0, if l.on { GREEN } else { white(0.2) });
        c.fill(IN - if l.on { 32.0 } else { 48.0 }, 18.0, 18.0, 18.0, 9.0, WHITE);
    }
    if !l.open { return; }
    for (n, t) in (0..7).map(alarm::short).enumerate() {
        let (x, on) = (8.0 + n as f32 * 28.0, l.days >> n & 1 == 1);
        c.fill(x + 1.0, LOW, 26.0, 26.0, 13.0, if on { BLUE } else { white(if matches!(l.over, Some(Act::Day(_, d)) if d as usize == n) { 0.2 } else { 0.09 }) });
        c.text(t, x, LOW, 28.0, 25.0, 10.0, 600, Align::Center, white(if on { 1.0 } else { 0.7 }));
    }
    for (x, t, on) in [(208.0, "−5", matches!(l.over, Some(Act::Move(_, -5)))), (241.0, "+5", matches!(l.over, Some(Act::Move(_, 5)))) ] {
        c.fill(x, LOW, 30.0, 26.0, 8.0, white(if on { 0.22 } else { 0.10 }));
        c.text(t, x, LOW, 30.0, 25.0, 11.0, 600, Align::Center, WHITE);
    }
    let on = matches!(l.over, Some(Act::Drop(_)));
    c.fill(274.0, LOW, 30.0, 26.0, 8.0, if on { [0.85, 0.27, 0.24, 1.0] } else { white(0.10) });
    c.glyph("\u{E74D}", 274.0, LOW, 30.0, 26.0, 12.0, if on { WHITE } else { [1.0, 0.6, 0.55, 1.0] });
}

pub const BW: f32 = 392.0;
pub const BH: f32 = 84.0;
/// Comes down from the bar when something is due and stays until it is answered.
pub struct Banner { pub h: HWND, _t: DesktopWindowTarget, body: ContainerVisual, sf: CompositionDrawingSurface, pub item: Item, late: i64, snooze: u32, pub over: Option<bool>, pub dirty: bool, t: Spring, a: f32, pub closing: bool, pub age: u32 }
impl Banner {
    pub fn new(g: &Gfx, h: HWND, item: Item, late: i64, snooze: u32) -> Result<Banner> {
        let (t, root) = g.target(h)?;
        let body = g.comp.CreateContainerVisual()?;
        let (glass, _) = g.glass(BW, BH, 22.0)?;
        glass.SetOffset(v3(M, M))?;
        let frame = g.frame(22.0, M, [0.07, 0.07, 0.10, 0.84])?;
        frame.SetSize(v2(BW + 2.0 * M, BH + 2.0 * M))?;
        let sf = g.surface(BW, BH, 1.0, |_| {})?;
        let v = g.comp.CreateSpriteVisual()?;
        v.SetSize(v2(BW, BH))?;
        v.SetOffset(v3(M, M))?;
        v.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&sf)?)?;
        let k: [Rgba; 2] = if item.kind == Kind::Remind { [[0.35, 0.68, 1.0, 1.0], [0.42, 0.42, 1.0, 1.0]] } else { [[1.0, 0.72, 0.28, 1.0], [1.0, 0.42, 0.35, 1.0]] };
        let disc = g.sprite(48.0, 48.0, |c| c.grad(0.0, 0.0, 48.0, 48.0, 24.0, &k))?;
        disc.SetOffset(v3(M + 16.0, M + 18.0))?;
        let bell = g.sprite(48.0, 48.0, |c| c.glyph("\u{EA8F}", 0.0, 0.0, 48.0, 48.0, 22.0, WHITE))?;
        bell.SetOffset(v3(M + 16.0, M + 18.0))?;
        bell.SetCenterPoint(v3(24.0, 13.0))?;
        for x in [&glass, &frame, &v, &disc, &bell] { body.Children()?.InsertAtTop(x)?; }
        // Windows itself swings the bell, so this costs the app nothing however long it rings
        let s = g.comp.CreateScalarKeyFrameAnimation()?;
        for (n, a) in [0.0, 20.0, -17.0, 13.0, -9.0, 5.0, -2.0, 0.0].into_iter().enumerate() { s.InsertKeyFrame(n as f32 * 0.09, a)?; }
        s.InsertKeyFrame(1.0, 0.0)?;
        s.SetDuration(TimeSpan { duration: 14_000_000 })?;
        s.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        bell.StartAnimation(h!("RotationAngleInDegrees"), &s)?;
        body.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&body)?;
        Ok(Banner { h, _t: t, body, sf, item, late, snooze, over: None, dirty: true, t: Spring::new(0.0, 17.0, 0.68), a: 0.0, closing: false, age: 0 })
    }
    /// True for "again later", false for "done".
    pub fn hit(x: f32, y: f32) -> Option<bool> {
        let (x, y) = (x - M, y - M);
        if !(BW - 112.0..BW - 12.0).contains(&x) { return None; }
        if (10.0..41.0).contains(&y) { Some(false) } else if (43.0..74.0).contains(&y) { Some(true) } else { None }
    }
    pub fn step(&mut self, g: &Gfx, dt: f32) -> Option<bool> {
        let to = if self.closing { 0.0 } else { 1.0 };
        if self.closing && self.a == 0.0 { return None; }
        if std::mem::take(&mut self.dirty) { self.draw(g); }
        if !(self.t.step(to, dt) | (self.a != to)) { return Some(false); }
        self.a = if self.closing { (self.a - dt / 0.16).max(0.0) } else { (self.a + dt / 0.12).min(1.0) };
        let _ = self.body.SetOffset(v3(0.0, -70.0 * (1.0 - self.t.x)));
        let _ = self.body.SetOpacity(self.a);
        Some(true)
    }
    fn draw(&self, g: &Gfx) {
        let i = &self.item;
        let what = match i.kind { Kind::Alarm => tr("Báo thức", "Alarm"), Kind::Remind => tr("Nhắc hẹn", "Reminder"), Kind::Timer => tr("Hết giờ", "Time is up") };
        let _ = g.redraw(&self.sf, g.s, |c| {
            c.text(if i.text.is_empty() { what } else { &i.text }, 78.0, 17.0, BW - 200.0, 26.0, 16.0, 700, Align::Left, WHITE);
            let t = if self.late > 120 { say!("Đã lỡ lúc {} vì máy ngủ hoặc tắt", "Missed at {}, the PC was asleep or off", alarm::hm(i.next)) } else if i.kind == Kind::Timer { say!("Đã đủ {}", "{} have passed", alarm::left(i.span)) } else { format!("{what} · {}", alarm::hm(i.next)) };
            c.text(&t, 78.0, 42.0, BW - 196.0, 20.0, 12.0, 400, Align::Left, white(0.65));
            for (y, t, k, on) in [(11.0, tr("Tắt", "Stop").to_string(), BLUE, self.over == Some(false)), (44.0, say!("Nhắc lại {}p", "Snooze {} min", self.snooze), white(0.13), self.over == Some(true))] {
                c.fill(BW - 112.0, y, 100.0, 29.0, 14.5, k);
                if on { c.fill(BW - 112.0, y, 100.0, 29.0, 14.5, white(0.14)); }
                c.text(&t, BW - 112.0, y, 100.0, 28.0, 12.0, 600, Align::Center, WHITE);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timers_read_like_a_clock() { assert_eq!([down(59), down(600), down(3725), down(-4)], ["00:59", "10:00", "1:02:05", "00:00"]); }
    #[test]
    fn banner_buttons_are_where_they_are_drawn() {
        assert_eq!(Banner::hit(M + 330.0, M + 25.0), Some(false));
        assert_eq!(Banner::hit(M + 330.0, M + 58.0), Some(true));
        assert_eq!(Banner::hit(M + 100.0, M + 40.0), None);
    }
}
