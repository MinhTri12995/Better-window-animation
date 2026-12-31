//! The card of the assistant above the apps in Launchpad: how it looks and what can be pressed. What it says comes from `ask`.
use crate::{ask::{Pic, Reply}, gfx::*, lang::tr, say};
use windows::{core::*, Foundation::TimeSpan, UI::Composition::*};

pub const W: f32 = 660.0;
const LINE: f32 = 21.0;
const PILL: f32 = 28.0;

pub enum State { Idle, Wait, Said(Reply), Bad(String, bool) }
/// `Keys` opens the settings, where the key of the service goes.
#[derive(Clone, PartialEq, Debug)]
pub enum Act { Ask, Google, Page(String), Paste, Snip, Drop, Copy, Keys }

pub struct Help {
    pub v: SpriteVisual, pub spark: SpriteVisual, pub state: State, pub pic: Option<Pic>, pub h: f32,
    /// A picture lies in the clipboard.
    pub paste: bool, pub copied: bool, acts: Vec<([f32; 4], Act)>, over: Option<usize>, no: u32, waits: bool,
}

impl Help {
    pub fn new(g: &Gfx, paste: bool) -> Result<Help> {
        let v = g.comp.CreateSpriteVisual()?;
        let spark = g.sprite(28.0, 28.0, |c| {
            c.grad(0.0, 0.0, 28.0, 28.0, 14.0, &[[0.42, 0.45, 1.0, 1.0], [0.75, 0.36, 0.95, 1.0]]);
            c.glyph("\u{E945}", 0.0, 0.0, 28.0, 28.0, 14.0, WHITE);
        })?;
        Ok(Help { v, spark, state: State::Idle, pic: None, h: 0.0, paste, copied: false, acts: vec![], over: None, no: 0, waits: false })
    }
    /// A new question: answers to older ones no longer count.
    pub fn begin(&mut self) -> u32 { self.no += 1; self.state = State::Wait; self.copied = false; self.no }
    /// The text changed, so what was said about the old one goes.
    pub fn reset(&mut self) { self.no += 1; self.state = State::Idle; self.copied = false; }
    pub fn take(&mut self, no: u32, r: std::result::Result<Reply, String>) -> bool {
        if no != self.no { return false; }
        self.state = match r { Ok(r) => State::Said(r), Err(e) => State::Bad(e, false) };
        true
    }
    pub fn apps(&self) -> &[String] { if let State::Said(r) = &self.state { &r.apps } else { &[] } }

    fn buttons(&self, q: &str) -> Vec<(&'static str, String, Act)> {
        let more = || ("\u{E721}", tr("Cần thêm thông tin", "Need more").to_string(), Act::Google);
        let some = !q.trim().is_empty();
        match &self.state {
            State::Wait => vec![],
            State::Idle => {
                let mut l = vec![];
                if self.pic.is_none() {
                    if self.paste { l.push(("\u{E77F}", tr("Dán ảnh", "Paste picture").into(), Act::Paste)); }
                    l.push(("\u{E7A8}", tr("Chụp", "Snip").into(), Act::Snip));
                }
                if some || self.pic.is_some() { l.push(("\u{E724}", tr("Hỏi  Tab", "Ask  Tab").into(), Act::Ask)); }
                l
            }
            State::Said(r) => {
                let mut l = vec![];
                if some { l.push(more()); }
                if !r.text.is_empty() { l.push(("\u{E8C8}", if self.copied { tr("Đã chép", "Copied") } else { tr("Chép", "Copy") }.into(), Act::Copy)); }
                l.extend(r.pages.iter().map(|p| ("\u{E774}", p.0.chars().take(24).collect(), Act::Page(p.1.clone()))));
                l
            }
            State::Bad(_, true) => vec![("\u{E713}", tr("Mở cài đặt", "Open settings").into(), Act::Keys)],
            State::Bad(..) => { let mut l = vec![]; if some || self.pic.is_some() { l.push(("\u{E72C}", tr("Thử lại", "Try again").into(), Act::Ask)); } if some { l.push(more()); } l }
        }
    }

    pub fn draw(&mut self, g: &Gfx, q: &str) {
        let left = 54.0 + if self.pic.is_some() { 62.0 } else { 0.0 };
        let b = self.buttons(q);
        let wide: Vec<f32> = b.iter().map(|b| g.measure(&b.1, 12.0, 600) + 38.0).collect();
        let idle = matches!(self.state, State::Idle | State::Wait);
        let row: f32 = wide.iter().map(|w| w + 6.0).sum();
        let (title, text) = match &self.state {
            State::Idle if self.pic.is_some() && q.trim().is_empty() => (tr("Hỏi về ảnh này", "Ask about this picture").to_string(), tr("Gõ câu hỏi, hoặc bấm Tab để xem ảnh có gì", "Type a question, or press Tab to learn what it shows").to_string()),
            State::Idle if q.trim().is_empty() => (tr("Trợ lý Lumen", "Lumen assistant").into(), tr("Tả app bạn cần hoặc hỏi bất cứ gì", "Describe an app or ask anything").into()),
            State::Idle => (tr("Hỏi Trợ lý Lumen", "Ask the Lumen assistant").into(), q.trim().into()),
            State::Wait => (tr("Đang tìm câu trả lời", "Looking for an answer").into(), if self.pic.is_some() && q.trim().is_empty() { tr("Đang xem ảnh", "Looking at the picture").into() } else { q.trim().into() }),
            State::Said(r) => (if r.live { tr("Trợ lý Lumen, vừa tra web", "Lumen assistant, from the web").into() } else { tr("Trợ lý Lumen", "Lumen assistant").into() }, r.text.clone()),
            State::Bad(e, _) => (tr("Chưa trả lời được", "No answer yet").into(), e.clone()),
        };
        let lines = if idle { vec![] } else { wrap(&text, W - left - 20.0, |t| g.measure(t, 13.5, 400)) };
        let note = matches!(&self.state, State::Said(r) if r.look);
        let foot = 34.0 + lines.len() as f32 * LINE + if note { 20.0 } else { 0.0 } + 8.0;
        self.h = if idle { 56.0 } else if b.is_empty() { foot + 6.0 } else { foot + PILL + 12.0 };
        self.acts.clear();
        let mut x = if idle { W - 12.0 - row + 6.0 } else { left };
        let y = if idle { 14.0 } else { foot };
        for (n, w) in b.iter().zip(&wide) {
            if x + w > W - 10.0 { break; }
            self.acts.push(([x, y, *w, PILL], n.2.clone()));
            x += w + 6.0;
        }
        if self.pic.is_some() { self.acts.push(([54.0, 8.0, 52.0, 40.0], Act::Drop)); }
        let (acts, over, pic, h) = (&self.acts, self.over, &self.pic, self.h);
        let _ = g.paint(&self.v, W, h, 1.0, |c| {
            c.fill(0.5, 0.5, W - 1.0, h - 1.0, 16.0, white(0.13));
            c.stroke(0.5, 0.5, W - 1.0, h - 1.0, 16.0, 1.0, white(0.17));
            if let Some(p) = pic {
                c.round_image(&p.thumb, 54.0, 8.0, 52.0, 40.0, 8.0);
                c.fill(92.0, 10.0, 13.0, 13.0, 6.5, black(0.65));
                c.glyph("\u{E711}", 92.0, 10.0, 13.0, 13.0, 7.0, WHITE);
            }
            if idle {
                let w = W - left - row - 20.0;
                c.text(&title, left, 8.0, w, 20.0, 13.0, 600, Align::Left, white(0.96));
                c.text(&text, left, 27.0, w, 19.0, 12.0, 400, Align::Left, white(0.62));
            } else {
                c.text(&title, left, 10.0, W - left - 20.0, 20.0, 12.0, 600, Align::Left, white(0.66));
                for (n, l) in lines.iter().enumerate() { c.text(l, left, 33.0 + n as f32 * LINE, W - left - 14.0, LINE, 13.5, 400, Align::Left, white(0.96)); }
                if note { c.text(tr("Có thể đã cũ, nên kiểm tra lại", "May be out of date, better check"), left, foot - 25.0, W - left - 20.0, 18.0, 11.5, 400, Align::Left, white(0.5)); }
            }
            for (n, ((r, a), b)) in acts.iter().zip(&b).enumerate() {
                let ask = *a == Act::Ask;
                c.fill(r[0], r[1], r[2], r[3], 9.0, if ask { [0.36, 0.42, 1.0, if over == Some(n) { 1.0 } else { 0.85 }] } else { white(if over == Some(n) { 0.24 } else { 0.12 }) });
                c.glyph(b.0, r[0] + 8.0, r[1], 16.0, r[3], 12.0, white(0.92));
                c.text(&b.1, r[0] + 28.0, r[1], r[2] - 32.0, r[3], 12.0, 600, Align::Left, white(0.96));
            }
        });
        self.beat(matches!(self.state, State::Wait));
    }
    /// The sign breathes while an answer is on its way; the desktop does that by itself.
    fn beat(&mut self, on: bool) {
        if on == self.waits { return; }
        self.waits = on;
        let go = || -> Result<()> {
            let k = self.spark.Compositor()?.CreateScalarKeyFrameAnimation()?;
            for (t, o) in [(0.0, 1.0), (0.5, 0.3), (1.0, 1.0)] { k.InsertKeyFrame(t, o)?; }
            k.SetDuration(TimeSpan { duration: 11_000_000 })?;
            k.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            self.spark.StartAnimation(h!("Opacity"), &k)
        };
        if on { let _ = go(); } else { let _ = self.spark.StopAnimation(h!("Opacity")); let _ = self.spark.SetOpacity(1.0); }
    }
    fn hit(&self, x: f32, y: f32) -> Option<usize> { self.acts.iter().position(|(r, _)| (r[0]..r[0] + r[2]).contains(&x) && (r[1]..r[1] + r[3]).contains(&y)) }
    /// True when it has to be drawn anew. The place is counted from the corner of the card.
    pub fn hover(&mut self, x: f32, y: f32) -> bool { let n = self.hit(x, y); let new = n != self.over; self.over = n; new }
    pub fn act(&self, x: f32, y: f32) -> Option<Act> { self.hit(x, y).map(|n| self.acts[n].1.clone()) }
    pub fn no_key(&mut self) { self.no += 1; self.state = State::Bad(say!("Cần key xKiro. Chép key rồi bấm Dán trong Cài đặt, mục Sắp xếp app.", "It needs an xKiro key. Copy yours, then press Paste under Settings, Sorting apps."), true); }
}

/// Breaks a text into lines that fit.
fn wrap(t: &str, most: f32, wide: impl Fn(&str) -> f32) -> Vec<String> {
    let mut l = vec![];
    for p in t.lines() {
        let mut line = String::new();
        for w in p.split_whitespace() {
            let longer = if line.is_empty() { w.to_string() } else { format!("{line} {w}") };
            if line.is_empty() || wide(&longer) <= most { line = longer; } else { l.push(std::mem::replace(&mut line, w.into())); }
            // an address without spaces
            while wide(&line) > most && line.chars().count() > 8 {
                let mut n = line.chars().count() * 9 / 10;
                while n > 4 && wide(&line.chars().take(n).collect::<String>()) > most { n = n * 9 / 10; }
                l.push(line.chars().take(n).collect());
                line = line.chars().skip(n).collect();
            }
        }
        if !line.is_empty() { l.push(line); }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_fit_and_nothing_is_lost() {
        let t = "one two three\n\nhttps://a.very/long/address/without/any/space end";
        let l = wrap(t, 12.0, |s| s.chars().count() as f32);
        assert!(l.iter().all(|x| x.chars().count() <= 12), "{l:?}");
        assert_eq!(l.concat().replace(' ', ""), t.replace([' ', '\n'], ""));
        assert_eq!(l[0], "one two");
    }
}
