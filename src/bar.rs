//! The thin menu bar on top.
use crate::lang::tr;
use crate::{config::Show, gfx::*, motion::Spring};
use windows::{core::*, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::Foundation::HWND};

pub const H: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit { Logo, Tray, Clip, Bell, Ram, Cpu, Quick, Volume, Clock }

#[derive(Clone, PartialEq, Default)]
pub struct Info { pub app: String, pub title: String, pub ram: u8, pub ram_gb: String, pub cpu: u8, pub net: u8, pub vol: Option<u8>, pub bat: Option<(u8, bool)>, pub clock: String, pub cleaning: bool, /// What rings next, or an empty text.
    pub bell: String, pub show: u8, /// Half of what the island takes in the middle.
    pub mid: u16 }

pub struct Bar { _t: DesktopWindowTarget, body: ContainerVisual, sf: CompositionDrawingSurface, w: f32, pub hits: Vec<(f32, f32, Hit)>, shown: Option<(Info, Option<Hit>)>, pub info: Info, pub over: Option<Hit>, y: f32, pub hidden: bool, dimmed: bool, mark: Mark }

fn battery_glyph(p: u8, charging: bool) -> &'static str {
    const N: [&str; 11] = ["\u{E850}", "\u{E851}", "\u{E852}", "\u{E853}", "\u{E854}", "\u{E855}", "\u{E856}", "\u{E857}", "\u{E858}", "\u{E859}", "\u{E83F}"];
    const C: [&str; 11] = ["\u{E85A}", "\u{E85B}", "\u{E85C}", "\u{E85D}", "\u{E85E}", "\u{E85F}", "\u{E860}", "\u{E861}", "\u{E862}", "\u{E83E}", "\u{EA93}"];
    let i = (p as usize + 5) / 10;
    if charging { C[i.min(10)] } else { N[i.min(10)] }
}

/// Lumen's own sign at the left end: a small lamp that lights up under the cursor.
struct Mark { all: ContainerVisual, glow: SpriteVisual, size: Spring, light: Spring, to: (f32, f32), wake: bool }
const SIDE: f32 = 26.0;

/// The sign in any size: an orb with a crescent of light.
pub fn sign(c: &Cv, x: f32, y: f32, d: f32) {
    c.grad(x, y, d, d, d / 2.0, &[[0.38, 0.75, 1.0, 1.0], [0.36, 0.45, 1.0, 1.0], [0.72, 0.36, 0.98, 1.0]]);
    c.stroke(x + d * 0.03, y + d * 0.03, d * 0.94, d * 0.94, d * 0.47, d * 0.05, white(0.35));
    c.fill(x + d * 0.20, y + d * 0.22, d * 0.58, d * 0.58, d * 0.29, white(0.98));
    c.grad(x + d * 0.34, y + d * 0.15, d * 0.52, d * 0.52, d * 0.26, &[[0.38, 0.55, 1.0, 1.0], [0.58, 0.40, 0.99, 1.0]]);
}

impl Mark {
    fn new(g: &Gfx) -> Result<Mark> {
        let all = g.comp.CreateContainerVisual()?;
        all.SetSize(v2(SIDE, SIDE))?;
        all.SetOffset(v3(10.0, (H - SIDE) / 2.0 - 0.5))?;
        all.SetCenterPoint(v3(SIDE / 2.0, SIDE / 2.0))?;
        // rings that fade outwards look like light without needing a blur
        let glow = g.sprite(SIDE, SIDE, |c| for i in 0..10 { let r = 13.0 - i as f32 * 0.55; c.fill(13.0 - r, 13.0 - r, r * 2.0, r * 2.0, r, [0.45, 0.55, 1.0, 0.055]); })?;
        glow.SetOpacity(0.0)?;
        let orb = g.comp.CreateSpriteVisual()?;
        g.paint(&orb, 18.0, 18.0, 1.5, |c| sign(c, 0.5, 0.5, 17.0))?;
        orb.SetOffset(v3(4.0, 4.0))?;
        all.Children()?.InsertAtTop(&glow)?;
        all.Children()?.InsertAtTop(&orb)?;
        Ok(Mark { all, glow, size: Spring::new(1.0, 20.0, 0.45), light: Spring::new(0.0, 16.0, 0.95), to: (1.0, 0.0), wake: true })
    }
    fn aim(&mut self, over: bool, down: bool) {
        let to = (if down { 0.80 } else if over { 1.14 } else { 1.0 }, (over || down) as u8 as f32);
        if to != self.to { (self.to, self.wake) = (to, true); }
    }
    fn step(&mut self, dt: f32) -> bool {
        if !(self.size.step(self.to.0, dt) | self.light.step(self.to.1, dt) | std::mem::take(&mut self.wake)) { return false; }
        let k = self.size.x;
        let _ = self.all.SetScale(windows_numerics::Vector3 { x: k, y: k, z: 1.0 });
        let _ = self.all.SetRotationAngleInDegrees(self.light.x * -28.0);
        let _ = self.glow.SetOpacity(self.light.x.clamp(0.0, 1.0));
        true
    }
}

impl Bar {
    pub fn new(g: &Gfx, h: HWND, w: f32) -> Result<Bar> {
        let (t, root) = g.target(h)?;
        let body = g.comp.CreateContainerVisual()?;
        let (glass, _) = g.glass(w, H, 0.0)?;
        let sf = g.surface(w, H, 1.0, |_| {})?;
        let v = g.comp.CreateSpriteVisual()?;
        v.SetSize(v2(w, H))?;
        v.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&sf)?)?;
        body.Children()?.InsertAtTop(&glass)?;
        body.Children()?.InsertAtTop(&v)?;
        let mark = Mark::new(g)?;
        body.Children()?.InsertAtTop(&mark.all)?;
        root.Children()?.InsertAtTop(&body)?;
        Ok(Bar { _t: t, body, sf, w, hits: vec![], shown: None, info: Info::default(), over: None, y: -H, hidden: false, dimmed: false, mark })
    }

    pub fn hit(&self, x: f32) -> Option<Hit> { self.hits.iter().find(|h| x >= h.0 && x < h.1).map(|h| h.2) }
    pub fn left_of(&self, h: Hit) -> f32 { self.hits.iter().find(|x| x.2 == h).map_or(self.w - 340.0, |x| x.0) }

    /// While a film or a game runs the bar is hardly there, until the mouse comes near.
    pub fn dim(&mut self, on: bool) {
        if self.dimmed == on { return; }
        self.dimmed = on;
        let (a, z) = if on { (1.0f32, 0.28f32) } else { (0.28, 1.0) };
        let mut t = 0.0;
        let [l] = crate::motion::ahead([a], |dt| { t += dt / 0.25; ([a + (z - a) * f32::min(t, 1.0)], t < 1.0) });
        let _ = self.body.cast().and_then(|v| Gfx::play(&v, "Opacity", &l));
    }

    /// Whether the button of the sign is held down.
    pub fn press(&mut self, down: bool) { self.mark.aim(self.over == Some(Hit::Logo), down && self.over == Some(Hit::Logo)); }

    pub fn step(&mut self, dt: f32) -> bool {
        let lit = self.mark.step(dt);
        let to = if self.hidden { -H - 2.0 } else { 0.0 };
        if self.y == to { return lit; }
        self.y = to + (self.y - to) * (-13.0 * dt).exp();
        if (self.y - to).abs() < 0.05 { self.y = to; }
        let _ = self.body.SetOffset(v3(0.0, self.y));
        lit || self.y != to
    }

    /// Redraws only when something on it changed.
    pub fn draw(&mut self, g: &Gfx) {
        let now = (self.info.clone(), self.over);
        if self.shown.as_ref() == Some(&now) { return; }
        let i = &self.info;
        let on = |s: Show| i.show & s as u8 != 0;
        let mut hits = vec![(0.0, 44.0, Hit::Logo)];
        // right side, from the edge inwards: (what, glyph, text)
        let net = ["\u{F384}", "\u{E839}", "\u{E701}"][i.net.min(2) as usize];
        let mut parts: Vec<(Hit, String, String)> = vec![(Hit::Clock, String::new(), i.clock.clone())];
        if let Some((p, c)) = i.bat { parts.push((Hit::Quick, battery_glyph(p, c).into(), if on(Show::Pct) { format!("{p}%") } else { String::new() })); }
        parts.push((Hit::Quick, net.into(), String::new()));
        if let Some(v) = i.vol { parts.push((Hit::Volume, match v { 0 => "\u{E74F}", 1..=33 => "\u{E993}", 34..=66 => "\u{E994}", _ => "\u{E995}" }.into(), String::new())); }
        if on(Show::Cpu) { parts.push((Hit::Cpu, "\u{EEA1}".into(), format!("{}%", i.cpu))); }
        if on(Show::Ram) { parts.push((Hit::Ram, "\u{E950}".into(), if i.cleaning { tr("Đang dọn…", "Cleaning…").into() } else if on(Show::Gb) { format!("{}%  {}", i.ram, i.ram_gb) } else { format!("{}%", i.ram) })); }
        if on(Show::Clip) { parts.push((Hit::Clip, "\u{F0E3}".into(), String::new())); }
        if on(Show::Bell) { parts.push((Hit::Bell, "\u{EA8F}".into(), i.bell.clone())); }
        parts.push((Hit::Tray, "\u{E70E}".into(), String::new()));
        let mut x = self.w - 6.0;
        let mut at = vec![];
        for (h, gl, t) in parts {
            let tw = if t.is_empty() { 0.0 } else { g.measure(&t, 12.5, 500) + 2.0 };
            let gw = if gl.is_empty() { 0.0 } else { 18.0 };
            let w = 16.0 + tw + gw + if tw > 0.0 && gw > 0.0 { 5.0 } else { 0.0 };
            x -= w;
            hits.push((x, x + w, h));
            at.push((h, gl, t, x, w, gw));
        }
        let end = x;
        let over = self.over;
        let _ = g.redraw(&self.sf, g.s, |c| {
            c.fill(0.0, 0.0, self.w, H, 0.0, [0.05, 0.05, 0.08, 0.5]);
            c.fill(0.0, H - 0.8, self.w, 0.8, 0.0, white(0.07));
            let aw = g.measure(&i.app, 13.0, 700).min(260.0);
            c.text(&i.app, 46.0, 0.0, aw + 2.0, H - 1.0, 13.0, 700, Align::Left, white(0.97));
            if on(Show::Title) { c.text(&i.title, 46.0 + aw + 12.0, 0.0, ((if i.mid > 0 { end.min(self.w / 2.0 - i.mid as f32 + 32.0) } else { end }) - aw - 90.0).clamp(0.0, 520.0), H - 1.0, 12.5, 400, Align::Left, white(0.62)); }
            for (h, gl, t, x, w, gw) in &at {
                if over == Some(*h) { c.fill(*x + 1.0, 3.0, w - 2.0, H - 6.0, 6.0, white(0.14)); }
                let hot = matches!(h, Hit::Ram) && i.ram >= 85 || matches!(h, Hit::Cpu) && i.cpu >= 90;
                let k = if hot { [1.0, 0.72, 0.35, 1.0] } else { white(0.93) };
                if !gl.is_empty() { c.glyph(gl, x + 8.0, 0.0, 18.0, H - 1.0, 14.0, k); }
                if !t.is_empty() { c.text(t, x + 8.0 + gw + if *gw > 0.0 { 5.0 } else { 0.0 }, 0.0, *w, H - 1.0, 12.5, 500, Align::Left, k); }
            }
        });
        self.hits = hits;
        self.shown = Some(now);
    }
}
