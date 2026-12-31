//! The card for the modes: starts them, sets the colours of a film and when it ends, and shows how long one studied and played.
use crate::{alarm, card::{Card, M, W}, config::Config, focus::Mode, gfx::*, lang::tr, say, times::Times};
use windows::{core::*, Win32::Foundation::HWND};

pub const H: f32 = 530.0;
const X: f32 = 14.0;
const IN: f32 = W - 2.0 * X;
const TILES: f32 = 46.0;
const FILM: f32 = 128.0;
const SLIDES: f32 = 156.0;
const PILLS: f32 = 262.0;
const STUDY: f32 = 304.0;
const GAMES: f32 = 434.0;
const TRACK: (f32, f32) = (118.0, IN - 48.0);
const BLUE: Rgba = [0.20, 0.52, 1.0, 1.0];
/// Minutes until the film ends.
pub const ENDS: [u32; 5] = [0, 30, 60, 90, 120];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Mode(usize), Slide(usize, f32), Auto, End(usize), Goal(i32) }

/// What the card shows besides the settings.
pub struct Now<'a> { pub mode: Option<Mode>, pub left: Option<i64>, pub ends: Option<i64>, pub pick: usize, pub times: &'a Times, pub day: i64 }

pub struct Modes { pub card: Card, over: Option<Act>, pub drag: Option<usize>, pub dirty: bool }

impl Modes {
    pub fn new(g: &Gfx, h: HWND, x: f32) -> Result<Modes> { Ok(Modes { card: Card::new(g, h, H, x)?, over: None, drag: None, dirty: true }) }
    fn value(x: f32) -> f32 { ((x - TRACK.0) / (TRACK.1 - TRACK.0)).clamp(0.0, 1.0) }
    /// Where a drag has come to.
    pub fn pulled(x: f32) -> f32 { Self::value(x - M - X) }
    pub fn hit(x: f32, y: f32) -> Option<Act> {
        let (x, y) = (x - M - X, y - M);
        if !(0.0..IN).contains(&x) { return None; }
        if (TILES..TILES + 72.0).contains(&y) { return Some(Act::Mode((x / (IN / 4.0)) as usize)); }
        if (FILM - 2.0..FILM + 24.0).contains(&y) && x > IN - 92.0 { return Some(Act::Auto); }
        if (SLIDES..SLIDES + 84.0).contains(&y) && x > TRACK.0 - 10.0 && x < TRACK.1 + 10.0 { return Some(Act::Slide(((y - SLIDES) / 28.0) as usize, Self::value(x))); }
        if (PILLS..PILLS + 28.0).contains(&y) { return Some(Act::End((x / (IN / 5.0)) as usize)); }
        if (STUDY..STUDY + 28.0).contains(&y) && x > IN - 68.0 { return Some(Act::Goal(if x < IN - 34.0 { -15 } else { 15 })); }
        None
    }
    pub fn point(&mut self, a: Option<Act>) {
        let a = a.map(|a| if let Act::Slide(n, _) = a { Act::Slide(n, 0.0) } else { a });
        if self.over != a { (self.over, self.dirty) = (a, true); }
    }
    /// None once it has closed; `dirty` tells whether it wants to be drawn.
    pub fn step(&mut self, dt: f32) -> Option<bool> { self.card.slide(dt) }

    pub fn draw(&self, g: &Gfx, f: &Config, now: Now) {
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            let small = |t: &str, x: f32, y: f32, w: f32, al: Align, k: f32| c.text(t, x, y, w, 20.0, 11.5, 500, al, white(k));
            c.text(tr("Chế độ", "Modes"), X + 4.0, 10.0, 200.0, 30.0, 17.0, 700, Align::Left, WHITE);
            let w = IN / 4.0;
            for (n, m) in Mode::ALL.into_iter().enumerate() {
                let (x, k, run) = (X + n as f32 * w, m.color(), now.mode == Some(m));
                let on = self.over == Some(Act::Mode(n));
                c.fill(x + 3.0, TILES, w - 6.0, 72.0, 15.0, if run { k } else { white(if on { 0.16 } else { 0.08 }) });
                c.glyph(m.glyph(), x, TILES + 8.0, w, 32.0, 19.0, if run { WHITE } else { [k[0] * 0.6 + 0.4, k[1] * 0.6 + 0.4, k[2] * 0.6 + 0.4, 1.0] });
                let t = match now.left { Some(s) if run && m.timed() => crate::bells::down(s), _ => m.name().into() };
                c.text(&t, x, TILES + 43.0, w, 20.0, 11.5, 600, Align::Center, white(0.95));
            }
            let head = |t: &str, y: f32| c.text(t, X + 4.0, y, 180.0, 24.0, 14.0, 700, Align::Left, WHITE);

            head(tr("Màu phim", "Film colours"), FILM);
            let own = f.film_own;
            c.fill(W - X - 88.0, FILM, 88.0, 24.0, 12.0, if own { white(if self.over == Some(Act::Auto) { 0.2 } else { 0.10 }) } else { BLUE });
            c.text(tr("Tự động", "Automatic"), W - X - 88.0, FILM, 88.0, 23.0, 11.5, 600, Align::Center, white(if own { 0.75 } else { 1.0 }));
            for (n, (t, v)) in [(tr("Ấm", "Warmth"), f.film_warm), (tr("Đậm", "Depth"), f.film_deep), (tr("Sáng cảnh tối", "Lift shadows"), f.film_lift)].into_iter().enumerate() {
                let y = SLIDES + n as f32 * 28.0;
                let (a, z, p) = (X + TRACK.0, TRACK.1 - TRACK.0, v as f32 / 100.0);
                let k = if own { 1.0 } else { 0.45 };
                c.text(t, X + 4.0, y, 112.0, 27.0, 12.5, 500, Align::Left, white(0.9));
                c.fill(a, y + 12.0, z, 4.0, 2.0, white(0.18));
                c.fill(a, y + 12.0, z * p, 4.0, 2.0, [BLUE[0], BLUE[1], BLUE[2], k]);
                let d = if self.drag == Some(n) || self.over == Some(Act::Slide(n, 0.0)) { 18.0 } else { 15.0 };
                c.fill(a + z * p - d / 2.0, y + 14.0 - d / 2.0, d, d, d / 2.0, [0.4 + 0.6 * k, 0.4 + 0.6 * k, 0.4 + 0.6 * k, 1.0]);
                small(&if own { format!("{v}%") } else { "–".into() }, W - X - 40.0, y + 4.0, 38.0, Align::Right, 0.75);
            }
            let t = match now.ends { Some(s) => say!("Tắt phim sau {}", "Film ends in {}", crate::bells::down(s)), None => tr("Hẹn giờ tắt phim rồi tắt màn hình", "Pause the film and turn the screen off after").into() };
            small(&t, X + 4.0, PILLS - 22.0, IN - 8.0, Align::Left, if now.ends.is_some() { 0.95 } else { 0.55 });
            let w = IN / 5.0;
            for (n, m) in ENDS.into_iter().enumerate() {
                let sel = n == now.pick;
                c.fill(X + n as f32 * w + 2.0, PILLS, w - 4.0, 28.0, 14.0, if sel { BLUE } else { white(if self.over == Some(Act::End(n)) { 0.2 } else { 0.09 }) });
                let t = if m == 0 { tr("Không", "Never").into() } else { say!("{m} phút", "{m} min") };
                c.text(&t, X + n as f32 * w, PILLS, w, 27.0, 11.5, 600, Align::Center, white(0.92));
            }

            head(tr("Học bài", "Study"), STUDY);
            for (x, t, g) in [(W - X - 66.0, "\u{E738}", -15), (W - X - 32.0, "\u{E710}", 15)] {
                c.fill(x, STUDY, 30.0, 26.0, 9.0, white(if self.over == Some(Act::Goal(g)) { 0.22 } else { 0.10 }));
                c.glyph(t, x, STUDY, 30.0, 26.0, 10.0, white(0.9));
            }
            let done = now.times.study(now.day);
            small(&say!("Hôm nay {}, mục tiêu {}", "{} today, goal {}", span(done), span(f.goal * 60)), X + 4.0, STUDY + 24.0, IN - 90.0, Align::Left, 0.6);
            let days: Vec<u32> = (0..7).map(|n| now.times.study(now.day - 6 + n)).collect();
            let most = days.iter().copied().max().unwrap_or(0).max(f.goal * 60).max(1) as f32;
            let (base, high, w) = (STUDY + 104.0, 52.0, IN / 7.0);
            let line = base - high * (f.goal * 60) as f32 / most;
            for (n, s) in days.iter().enumerate() {
                let (x, h) = (X + n as f32 * w + w / 2.0 - 9.0, (high * *s as f32 / most).max(3.0));
                let k = Mode::Study.color();
                c.fill(x, base - high, 18.0, high, 5.0, white(0.05));
                c.fill(x, base - h, 18.0, h, 5.0f32.min(h / 2.0), if *s == 0 { white(0.14) } else if *s >= f.goal * 60 { [0.30, 0.80, 0.48, 1.0] } else { k });
                small(alarm::short(((now.day - 6 + n as i64) % 7) as usize), X + n as f32 * w, base + 3.0, w, Align::Center, if n == 6 { 1.0 } else { 0.5 });
            }
            c.fill(X + 6.0, line, IN - 12.0, 1.0, 0.0, white(0.28));

            head(tr("Chơi game", "Games"), GAMES);
            small(tr("7 ngày qua", "Last 7 days"), W - X - 100.0, GAMES + 2.0, 96.0, Align::Right, 0.5);
            let l = now.times.games(now.day);
            if l.is_empty() { small(tr("Chưa chơi game nào trong tuần này", "No games this week"), X + 4.0, GAMES + 34.0, IN - 8.0, Align::Left, 0.5); }
            for (n, (t, s)) in l.iter().take(3).enumerate() {
                let y = GAMES + 26.0 + n as f32 * 21.0;
                c.text(t, X + 4.0, y, IN - 120.0, 20.0, 12.5, 500, Align::Left, white(0.9));
                c.text(&span(*s), W - X - 114.0, y, 110.0, 20.0, 12.0, 600, Align::Right, white(0.75));
            }
        });
    }
}

/// "1 giờ 5 phút"; less than a minute is none yet.
fn span(s: u32) -> String { if s < 60 { tr("0 phút", "0 min").into() } else { alarm::left(s as i64 / 60 * 60) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_on_the_card_can_be_reached() {
        let at = |x: f32, y: f32| Modes::hit(x + M + X, y + M);
        for n in 0..4 { assert_eq!(at(n as f32 * IN / 4.0 + 20.0, TILES + 30.0), Some(Act::Mode(n))); }
        for n in 0..5 { assert_eq!(at(n as f32 * IN / 5.0 + 20.0, PILLS + 10.0), Some(Act::End(n))); }
        for n in 0..3 { assert_eq!(at(TRACK.1, SLIDES + 14.0 + 28.0 * n as f32), Some(Act::Slide(n, 1.0))); }
        assert_eq!(at(TRACK.0, SLIDES + 5.0), Some(Act::Slide(0, 0.0)));
        assert_eq!((at(IN - 60.0, STUDY + 9.0), at(IN - 10.0, STUDY + 9.0)), (Some(Act::Goal(-15)), Some(Act::Goal(15))));
        assert_eq!((at(IN - 10.0, FILM + 5.0), at(-5.0, 60.0), at(50.0, 5.0)), (Some(Act::Auto), None, None));
    }
}
