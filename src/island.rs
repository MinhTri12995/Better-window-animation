//! The black island in the middle of the menu bar: music that plays, and the time left while it is quiet.
//! It swells for a moment when something new starts and opens on a click.
use crate::{bells, control::Song, gfx::*, lang::tr, motion::Spring};
use std::{rc::Rc, time::{Duration, Instant}};
use windows::{core::*, UI::{Color, Composition::{Desktop::DesktopWindowTarget, *}}, Win32::Foundation::HWND};
use windows_numerics::Vector3;

pub const VW: f32 = 400.0;
pub const VH: f32 = 226.0;
const TOP: f32 = 3.0;
const LOW: f32 = 22.0;
const PEEK: (f32, f32) = (304.0, 54.0);
const OPEN: f32 = 348.0;
/// How high the music part of the open island is, and the quiet part.
const TUNE: f32 = 130.0;
const HUSH: f32 = 66.0;
/// The picture is painted once at this size and shrinks with the island.
const ART: f32 = 56.0;
const VIOLET: Rgba = [0.50, 0.50, 1.0, 1.0];
const WAVE: [f32; 4] = [0.92, 0.70, 1.10, 0.82];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Prev, Play, Next, More, Stop }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode { Off, Small, Peek, Open }

struct Face { v: SpriteVisual, sf: CompositionDrawingSurface, a: f32 }
impl Face {
    fn new(g: &Gfx, w: f32, h: f32) -> Result<Face> {
        let sf = g.surface(w, h, 1.0, |_| {})?;
        let v = g.comp.CreateSpriteVisual()?;
        v.SetSize(v2(w, h))?;
        v.SetOffset(v3((VW - w) / 2.0, TOP))?;
        v.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&sf)?)?;
        v.SetOpacity(0.0)?;
        Ok(Face { v, sf, a: 0.0 })
    }
}
/// Fades in calmly and out quickly, so that two texts are never read on top of each other.
fn fade(a: &mut f32, on: bool, dt: f32) -> bool {
    let n = if on { (*a + dt / 0.18).min(1.0) } else { (*a - dt / 0.08).max(0.0) };
    if n == *a { return false; }
    *a = n;
    true
}

pub struct Island {
    _t: DesktopWindowTarget, all: ContainerVisual, clip: RectangleClip, faces: [Face; 3], cover: SpriteVisual, bars: ContainerVisual, bar: Vec<SpriteVisual>, colour: CompositionColorBrush,
    /// Width, height, then place and size of picture and bars; in hundreds, which suits the springs.
    geo: [Spring; 8], show: f32, art_a: f32,
    mode: Mode, song: Option<Song>, art: Option<Rc<Image>>, paused: Option<Instant>, quiet: Option<(i64, u64)>, mark: (&'static str, Rgba), note: Option<(String, String)>,
    /// Stays out of sight, but for what it has to say.
    pub away: bool,
    until: Option<Instant>, inside: bool, pub over: Option<Act>, dirty: bool, dance: bool, wide: f32, words: f32, moved: bool,
}

/// The strongest colour of a picture, light enough to stand on black.
pub fn tint(im: &Image) -> Rgba {
    let (mut c, mut n) = ([0.0f32; 3], 0.0);
    for p in im.px.as_chunks::<4>().0.iter().step_by(7) {
        let k = [p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0];
        let (hi, lo) = (k[0].max(k[1]).max(k[2]), k[0].min(k[1]).min(k[2]));
        let w = (hi - lo) * hi + 0.001;
        (0..3).for_each(|i| c[i] += k[i] * w);
        n += w;
    }
    let c = c.map(|x| x / n.max(1e-6));
    let hi = c[0].max(c[1]).max(c[2]).max(0.05);
    // a grey picture gives white
    let [r, g, b] = c.map(|x| (x / hi * 0.96).max(0.28));
    [r, g, b, 1.0]
}

impl Island {
    pub fn new(g: &Gfx, h: HWND) -> Result<Island> {
        let (t, root) = g.target(h)?;
        let c = &g.comp;
        let all = c.CreateContainerVisual()?;
        all.SetSize(v2(VW, VH))?;
        all.SetOpacity(0.0)?;
        let r = v2(11.0, 11.0);
        let clip = c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, 1.0, 1.0, r, r, r, r)?;
        all.SetClip(&clip)?;
        let black = c.CreateSpriteVisual()?;
        black.SetSize(v2(VW, VH))?;
        black.SetBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?)?;
        all.Children()?.InsertAtTop(&black)?;
        let faces = [Face::new(g, 280.0, LOW)?, Face::new(g, PEEK.0, PEEK.1)?, Face::new(g, OPEN, TUNE + HUSH)?];
        for f in &faces { all.Children()?.InsertAtTop(&f.v)?; }
        let cover = c.CreateSpriteVisual()?;
        cover.SetOpacity(0.0)?;
        let bars = c.CreateContainerVisual()?;
        bars.SetOpacity(0.0)?;
        let colour = c.CreateColorBrushWithColor(Color { A: 255, R: 255, G: 255, B: 255 })?;
        let mut bar = vec![];
        for i in 0..WAVE.len() {
            let b = c.CreateSpriteVisual()?;
            b.SetSize(v2(3.0, 16.0))?;
            b.SetOffset(v3(i as f32 * 5.0, 0.0))?;
            b.SetCenterPoint(v3(1.5, 8.0))?;
            b.SetBrush(&colour)?;
            b.SetScale(Vector3 { x: 1.0, y: 0.2, z: 1.0 })?;
            bars.Children()?.InsertAtTop(&b)?;
            bar.push(b);
        }
        all.Children()?.InsertAtTop(&cover)?;
        all.Children()?.InsertAtTop(&bars)?;
        root.Children()?.InsertAtTop(&all)?;
        let mut i = Island { _t: t, all, clip, faces, cover, bars, bar, colour, geo: [Spring::new(0.0, 17.0, 0.74); 8], show: 0.0, art_a: 0.0,
            mode: Mode::Off, song: None, art: None, paused: None, quiet: None, mark: ("\u{E708}", VIOLET), note: None, away: false, until: None, inside: false, over: None, dirty: true, dance: false, wide: 40.0, words: 0.0, moved: true };
        let at = i.places(Mode::Off);
        for (s, to) in i.geo.iter_mut().zip(at) { s.x = to; }
        i.paint_cover(g);
        Ok(i)
    }

    // ---- what it knows ----

    pub fn music(&mut self, g: &Gfx, s: Option<Song>, art: Option<Option<Rc<Image>>>) {
        let new = s.as_ref().is_some_and(|s| s.playing && (self.mode == Mode::Off || self.song.as_ref().is_none_or(|o| o.title != s.title || o.artist != s.artist)));
        if let Some(a) = art { self.art = a; self.paint_cover(g); }
        self.paused = match &s { Some(s) if !s.playing => self.paused.or(Some(Instant::now())), _ => None };
        // a song that was only waiting when Lumen started is no news
        if self.song.is_none() && self.paused.is_some() { self.paused = Instant::now().checked_sub(Duration::from_secs(60)); }
        self.song = s;
        if new && self.mode != Mode::Open { self.note = None; self.peek(); }
        self.dirty = true;
    }
    /// Seconds left and the whole length, while it is quiet.
    /// The sign of the mode and its colour.
    pub fn wear(&mut self, glyph: &'static str, k: Rgba) { if self.mark != (glyph, k) { (self.mark, self.dirty) = ((glyph, k), true); } }
    pub fn quiet(&mut self, q: Option<(i64, u64)>) { if self.quiet != q { (self.quiet, self.dirty) = (q, true); } }
    /// Says something in two lines, then shrinks again.
    pub fn say(&mut self, a: String, b: String) { self.note = Some((a, b)); if self.mode == Mode::Open { self.mode = Mode::Small; } self.peek(); }
    fn peek(&mut self) { self.mode = Mode::Peek; self.until = Some(Instant::now() + Duration::from_millis(2800)); self.dirty = true; }
    pub fn renew(&mut self) { self.dirty = true; }

    pub fn plays(&self) -> bool { self.song.as_ref().is_some_and(|s| s.playing) }
    fn tune(&self) -> bool { self.song.is_some() && (self.mode == Mode::Open || self.paused.is_none_or(|t| t.elapsed() < Duration::from_secs(8))) }
    /// Whether it wants to be looked at again soon although nothing moves.
    pub fn waits(&self) -> bool { self.until.is_some() }
    /// Half of the room it needs in the bar.
    pub fn room(&self) -> u16 { if self.mode == Mode::Off { 0 } else { (self.wide / 2.0 + 14.0) as u16 } }

    // ---- the mouse ----

    pub fn enter(&mut self, over: Option<Act>) {
        if !self.inside { self.inside = true; self.moved = true; }
        if self.mode == Mode::Open { self.until = None; }
        if self.over != over { (self.over, self.dirty) = (over, true); }
    }
    pub fn leave(&mut self) {
        (self.inside, self.moved) = (false, true);
        if self.over.take().is_some() { self.dirty = true; }
        if self.mode == Mode::Open { self.until = Some(Instant::now() + Duration::from_millis(900)); }
    }
    /// A click opens it; once open, a click beside the buttons closes it.
    pub fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        if self.mode != Mode::Open { (self.mode, self.until, self.note, self.dirty) = (Mode::Open, None, None, true); return None; }
        let a = self.hit(x, y);
        if a.is_none() { (self.mode, self.dirty) = (Mode::Small, true); }
        a
    }
    fn open_size(&self) -> f32 { (if self.song.is_some() { TUNE } else { 0.0 }) + if self.quiet.is_some() { HUSH } else { 0.0 } }
    fn size(&self, m: Mode) -> (f32, f32) { match m { Mode::Off => (44.0, LOW), Mode::Small => (self.wide, LOW), Mode::Peek => PEEK, Mode::Open => (OPEN, self.open_size()) } }
    /// Where the mouse finds it: left, top, width, height. None while it is away.
    pub fn area(&self) -> Option<[f32; 4]> { if self.mode == Mode::Off { return None; } let (w, h) = self.size(self.mode); Some([(VW - w) / 2.0, 0.0, w, h + TOP]) }

    fn buttons(&self) -> Vec<(Act, [f32; 4])> {
        let mut v = vec![];
        let mut y = 0.0;
        if self.song.is_some() {
            for (a, d) in [(Act::Prev, -62.0), (Act::Play, 0.0), (Act::Next, 62.0)] { v.push((a, [OPEN / 2.0 + d - 21.0, 82.0, 42.0, 40.0])); }
            y = TUNE;
        }
        if self.quiet.is_some() { v.push((Act::More, [OPEN - 16.0 - 62.0 - 8.0 - 78.0, y + 15.0, 78.0, 32.0])); v.push((Act::Stop, [OPEN - 16.0 - 62.0, y + 15.0, 62.0, 32.0])); }
        v
    }
    /// From the corner of `area`.
    pub fn hit(&self, x: f32, y: f32) -> Option<Act> {
        if self.mode != Mode::Open { return None; }
        let y = y - TOP;
        self.buttons().into_iter().find(|(_, b)| x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3]).map(|b| b.0)
    }

    // ---- how it looks ----

    fn paint_cover(&self, g: &Gfx) {
        let _ = g.paint(&self.cover, ART, ART, 1.0, |c| match &self.art {
            Some(im) => c.round_image(im, 0.0, 0.0, ART, ART, 13.0),
            None => { c.grad(0.0, 0.0, ART, ART, 13.0, &[[1.0, 0.45, 0.55, 1.0], [0.62, 0.30, 0.95, 1.0]]); c.glyph("\u{EC4F}", 0.0, 0.0, ART, ART, 26.0, WHITE); }
        });
        let k = self.art.as_ref().map_or([1.0, 0.55, 0.72, 1.0], |a| tint(a)).map(|x| (x * 255.0) as u8);
        let _ = self.colour.SetColor(Color { A: 255, R: k[0], G: k[1], B: k[2] });
    }

    fn places(&self, m: Mode) -> [f32; 8] {
        let (w, h) = self.size(m);
        let left = (VW - w) / 2.0;
        let (x, y, s, bx, by, bs) = match m {
            Mode::Off | Mode::Small => { let l = (VW - self.wide) / 2.0; (l + 4.0, 3.0, 16.0, l + 4.0 + 16.0 + 7.0 + self.words + 8.0, 5.0, 0.75) }
            Mode::Peek => (left + 9.0, 9.0, 36.0, left + w - 34.0, 19.0, 1.0),
            Mode::Open => (left + 16.0, 16.0, ART, left + w - 38.0, 34.0, 1.15),
        };
        [w, h, x, y + TOP, s, bx, by + TOP, bs * 100.0].map(|v| v / 100.0)
    }

    fn draw(&mut self, g: &Gfx) {
        let (sign, hue) = self.mark;
        let time = self.quiet.map(|q| bells::down(q.0));
        if self.mode == Mode::Small {
            let name = self.song.as_ref().filter(|_| self.tune()).map(|s| s.title.clone());
            // rounded up, so that it does not twitch with every new word
            self.words = name.as_ref().map_or(0.0, |n| g.measure(n, 11.5, 600).min(132.0));
            let tune = if name.is_some() { 4.0 + 16.0 + 7.0 + self.words + 8.0 + 14.0 + 10.0 } else { 0.0 };
            let tw = time.as_ref().map_or(0.0, |t| if t.len() > 5 { 52.0 } else { 36.0 });
            self.wide = (tune + if time.is_some() { 8.0 + 14.0 + 5.0 + tw + 8.0 } else { 0.0 }).max(44.0);
            let x0 = (280.0 - self.wide) / 2.0;
            let words = self.words;
            let _ = g.redraw(&self.faces[0].sf, g.s, |c| {
                if let Some(n) = &name { c.text(n, x0 + 27.0, 0.0, words + 1.0, LOW - 1.0, 11.5, 600, Align::Left, white(0.95)); }
                if let Some(t) = &time { c.glyph(sign, x0 + tune + 8.0, 0.0, 14.0, LOW, 11.5, hue); c.text(t, x0 + tune + 27.0, 0.0, tw, LOW - 1.0, 12.0, 600, Align::Left, hue); }
            });
        } else if self.mode == Mode::Peek {
            let (a, b) = match (&self.note, &self.song) { (Some(n), _) => n.clone(), (_, Some(s)) => (s.title.clone(), s.artist.clone()), _ => return };
            let hush = self.note.is_some();
            let _ = g.redraw(&self.faces[1].sf, g.s, |c| {
                if hush { c.fill(9.0, 9.0, 36.0, 36.0, 18.0, [hue[0] * 0.75, hue[1] * 0.75, hue[2] * 0.75, 1.0]); c.glyph(sign, 9.0, 9.0, 36.0, 36.0, 17.0, WHITE); }
                let w = PEEK.0 - 56.0 - if hush { 16.0 } else { 44.0 };
                let one = b.is_empty();
                c.text(&a, 56.0, if one { 16.0 } else { 8.0 }, w, 20.0, 13.0, 700, Align::Left, WHITE);
                c.text(&b, 56.0, 26.0, w, 18.0, 11.5, 400, Align::Left, white(0.62));
            });
        } else if self.mode == Mode::Open {
            let b = self.buttons();
            let _ = g.redraw(&self.faces[2].sf, g.s, |c| {
                let mut y = 0.0;
                if let Some(s) = &self.song {
                    c.text(&s.title, 86.0, 21.0, OPEN - 86.0 - 52.0, 24.0, 14.5, 700, Align::Left, WHITE);
                    c.text(if s.artist.is_empty() { tr("Đang phát trên máy", "Playing on this PC") } else { &s.artist }, 86.0, 44.0, OPEN - 86.0 - 52.0, 20.0, 12.5, 400, Align::Left, white(0.6));
                    y = TUNE;
                    if self.quiet.is_some() { c.fill(16.0, y - 1.0, OPEN - 32.0, 0.8, 0.0, white(0.13)); }
                }
                if let (Some((left, span)), Some(t)) = (self.quiet, &time) {
                    c.glyph(sign, 17.0, y + 12.0, 20.0, 26.0, 15.0, hue);
                    c.text(t, 42.0, y + 11.0, 110.0, 28.0, 20.0, 700, Align::Left, WHITE);
                    let p = (left as f32 / span as f32).clamp(0.0, 1.0);
                    c.fill(18.0, y + 45.0, 118.0, 4.0, 2.0, white(0.16));
                    c.fill(18.0, y + 45.0, (118.0 * p).max(4.0), 4.0, 2.0, hue);
                }
                for (a, [x, y, w, h]) in &b {
                    let on = self.over == Some(*a);
                    match a {
                        Act::More | Act::Stop => {
                            let stop = *a == Act::Stop;
                            c.fill(*x, *y, *w, *h, h / 2.0, if stop { [hue[0] * 0.85, hue[1] * 0.85, hue[2] * 0.85, if on { 1.0 } else { 0.82 }] } else { white(if on { 0.26 } else { 0.15 }) });
                            c.text(if stop { tr("Dừng", "Stop") } else { tr("+10 phút", "+10 min") }, *x, *y, *w, h - 1.0, 12.0, 600, Align::Center, WHITE);
                        }
                        _ => {
                            if on { c.fill(*x, *y, *w, *h, 13.0, white(0.16)); }
                            let (k, z) = match a { Act::Prev => ("\u{E892}", 17.0), Act::Next => ("\u{E893}", 17.0), _ => (if self.song.as_ref().is_some_and(|s| s.playing) { "\u{E769}" } else { "\u{E768}" }, 22.0) };
                            c.glyph(k, *x, *y, *w, *h, z, WHITE);
                        }
                    }
                }
            });
        }
    }

    /// The bars dance on their own: the desktop moves them, this program sleeps.
    fn beat(&mut self, g: &Gfx, on: bool) {
        if on == self.dance { return; }
        self.dance = on;
        for (b, t) in self.bar.iter().zip(WAVE) {
            let go = || -> Result<()> {
                let a = g.comp.CreateScalarKeyFrameAnimation()?;
                for (n, h) in [0.30, 0.95, 0.45, 0.80, 0.25, 1.0, 0.30].iter().enumerate() { a.InsertKeyFrame(n as f32 / 6.0, if n % 6 == 0 { 0.30 } else { *h * (1.35 - 0.35 * t) })?; }
                a.SetDuration(windows::Foundation::TimeSpan { duration: (t * 1.7e7) as i64 })?;
                a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                b.StartAnimation(h!("Scale.Y"), &a)
            };
            if on { let _ = go(); } else { let _ = b.StopAnimation(h!("Scale.Y")); let _ = b.SetScale(Vector3 { x: 1.0, y: 0.2, z: 1.0 }); }
        }
    }

    /// One frame; true while it moves. `seen` is false while something covers the whole screen.
    pub fn step(&mut self, g: &Gfx, dt: f32, seen: bool) -> bool {
        if self.until.is_some_and(|t| Instant::now() >= t) && !(self.inside && self.mode == Mode::Open) { (self.until, self.note, self.mode, self.dirty) = (None, None, Mode::Small, true); }
        if self.mode == Mode::Open && self.open_size() == 0.0 { self.mode = Mode::Small; self.dirty = true; }
        let some = !self.away && (self.tune() || self.quiet.is_some());
        if self.mode != Mode::Off && self.mode != Mode::Peek && !some { self.mode = Mode::Off; self.dirty = true; }
        if self.mode == Mode::Off && some { self.mode = Mode::Small; self.dirty = true; }
        self.beat(g, seen && self.mode != Mode::Off && self.song.as_ref().is_some_and(|s| s.playing));
        if !seen { return false; }
        if std::mem::take(&mut self.dirty) { self.draw(g); self.moved = true; }
        if !self.moved { return false; }
        let mut m = false;
        let mut to = self.places(self.mode);
        if self.inside && self.mode == Mode::Small { to[0] += 0.08; to[1] += 0.03; }
        for (s, t) in self.geo.iter_mut().zip(to) { m |= s.step(t, dt); }
        m |= fade(&mut self.show, self.mode != Mode::Off, dt);
        for (n, f) in self.faces.iter_mut().enumerate() {
            if fade(&mut f.a, self.mode as usize == n + 1, dt) { m = true; let _ = f.v.SetOpacity(f.a); }
        }
        let tune = self.tune() && (self.mode != Mode::Peek || self.note.is_none());
        m |= fade(&mut self.art_a, tune, dt);
        let g = self.geo.map(|s| s.x * 100.0);
        let _ = self.place(g);
        self.moved = m;
        m
    }

    fn place(&self, [w, h, x, y, s, bx, by, bs]: [f32; 8]) -> Result<()> {
        let left = (VW - w) / 2.0;
        self.clip.SetLeft(left)?;
        self.clip.SetRight(left + w)?;
        self.clip.SetTop(TOP)?;
        self.clip.SetBottom(TOP + h)?;
        let r = v2((h / 2.0).min(26.0), (h / 2.0).min(26.0));
        self.clip.SetTopLeftRadius(r)?;
        self.clip.SetTopRightRadius(r)?;
        self.clip.SetBottomLeftRadius(r)?;
        self.clip.SetBottomRightRadius(r)?;
        self.all.SetOpacity(self.show)?;
        self.cover.SetOffset(v3(x, y))?;
        self.cover.SetScale(Vector3 { x: s / ART, y: s / ART, z: 1.0 })?;
        self.cover.SetOpacity(self.art_a)?;
        self.bars.SetOffset(v3(bx, by))?;
        self.bars.SetScale(Vector3 { x: bs / 100.0, y: bs / 100.0, z: 1.0 })?;
        self.bars.SetOpacity(self.art_a)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_colour_comes_from_what_is_colourful() {
        let px: Vec<u8> = (0..400).flat_map(|i| if i % 3 == 0 { [20, 30, 200, 255] } else { [90, 90, 90, 255] }).collect();
        let k = tint(&Image { w: 20, h: 20, px });
        assert!(k[0] > 0.9 && k[1] < 0.5 && k[2] < 0.5, "{k:?}");
        let grey = tint(&Image { w: 1, h: 8, px: vec![128; 32] });
        assert!(grey[..3].iter().all(|c| *c > 0.9), "{grey:?}");
    }
}
