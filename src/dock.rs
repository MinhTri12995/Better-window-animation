//! The dock: icons, magnification, running dots, bounce, name label. Positions are in dips.
use crate::lang::tr;
use crate::{config::{Config, Pin}, gfx::*, motion::Spring, sys::{self, App}};
use std::rc::Rc;
use windows::{core::*, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::Foundation::*};

const GAP: f32 = 10.0;
const PAD: f32 = 12.0;
const LIFT: f32 = 12.0; // icon bottom above the bar's bottom
const MARGIN: f32 = 6.0;
const SEP_W: f32 = 13.0;
const SHADOW: f32 = 14.0;
const RADIUS: f32 = 18.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Pad, App, Sep, Trash }

pub struct Item {
    pub kind: Kind, pub app: App, pub pinned: bool, pub wins: Vec<HWND>,
    v: ContainerVisual, icon: SpriteVisual, dot: SpriteVisual,
    pres: f32, gone: bool, shift: f32, bounce: Option<f32>, dot_state: u8, has_icon: bool,
    x: f32, size: f32,
    /// Gives way under the mouse button and swings back.
    give: Spring, down: bool,
}

pub struct Dock {
    pub items: Vec<Item>,
    _t: DesktopWindowTarget, body: ContainerVisual, strip: ContainerVisual,
    glass: SpriteVisual, clip: RectangleClip, frame: SpriteVisual,
    label: ContainerVisual, label_for: Option<usize>, label_a: f32, label_w: f32,
    pub icon: f32, zoom: f32, w: f32, vh: f32,
    pub cursor: Option<f32>, cx: f32, hover: f32, off: f32, rise: Spring, pub hidden: bool,
    left: f32, width: f32, pub drag: Option<usize>, busy: bool,
}

pub fn reserve(icon: f32) -> f32 { icon + 20.0 + MARGIN * 2.0 }
pub fn view_height(icon: f32, zoom: f32) -> f32 { (icon * zoom + LIFT + MARGIN + 60.0).ceil() }

/// Icon size factor at distance `d` from the cursor.
pub fn swell(d: f32, reach: f32, zoom: f32, amount: f32) -> f32 {
    let q = (d.abs() / reach).min(1.0);
    1.0 + (zoom - 1.0) * amount * (q * std::f32::consts::FRAC_PI_2).cos().powi(2)
}

/// Lays slots out around `mid`. `rest` holds (width at rest, grows). With a cursor, the point under it stays under it.
pub fn layout(rest: &[(f32, bool)], mid: f32, cx: f32, zoom: f32, amount: f32, reach: f32) -> (f32, Vec<f32>) {
    let total: f32 = rest.iter().map(|r| r.0).sum();
    let left = mid - total / 2.0;
    let c = cx.clamp(left, left + total);
    let (mut x, mut wide, mut before) = (left, Vec::with_capacity(rest.len()), 0.0);
    for &(w, grows) in rest {
        let f = if grows { swell(x + w / 2.0 - c, reach, zoom, amount) } else { 1.0 };
        let part = if w > 0.0 { ((c - x) / w).clamp(0.0, 1.0) } else { 0.0 };
        before += w * f * part;
        wide.push(w * f);
        x += w;
    }
    (c - before, wide)
}

fn toward(v: f32, to: f32, rate: f32, dt: f32) -> f32 { let n = to + (v - to) * (-rate * dt).exp(); if (n - to).abs() < 0.002 { to } else { n } }

impl Dock {
    pub fn new(g: &Gfx, h: HWND, sw_dip: f32, cfg: &Config) -> Result<Dock> {
        let (t, root) = g.target(h)?;
        let (body, strip, label) = (g.comp.CreateContainerVisual()?, g.comp.CreateContainerVisual()?, g.comp.CreateContainerVisual()?);
        let bh = cfg.icon + 20.0;
        let (glass, clip) = g.glass(100.0, bh, RADIUS)?;
        let frame = g.frame(RADIUS, SHADOW, [0.09, 0.09, 0.12, 0.42])?;
        for v in [&glass, &frame] { body.Children()?.InsertAtTop(v)?; }
        body.Children()?.InsertAtTop(&strip)?;
        body.Children()?.InsertAtTop(&label)?;
        root.Children()?.InsertAtTop(&body)?;
        let mut d = Dock {
            items: vec![], _t: t, body, strip, glass, clip, frame, label, label_for: None, label_a: 0.0, label_w: 0.0,
            icon: cfg.icon, zoom: cfg.zoom, w: sw_dip, vh: view_height(cfg.icon, cfg.zoom),
            cursor: None, cx: sw_dip / 2.0, hover: 0.0, off: bh + MARGIN * 2.0 + SHADOW, rise: Spring::new(0.0, 19.0, 0.72), hidden: false, left: 0.0, width: 0.0, drag: None, busy: true,
        };
        let sys_app = |n: &str, l: &str, k: &str| App { name: n.into(), launch: l.into(), key: k.into() };
        d.add(g, Kind::Pad, sys_app("Launchpad", "", "lumen:pad"), true, 0)?;
        for p in cfg.pins.iter().flatten() {
            let n = d.items.len();
            d.add(g, Kind::App, App { name: p.name.clone(), launch: p.launch.clone(), key: p.key.clone() }, true, n)?;
        }
        let n = d.items.len();
        d.add(g, Kind::Sep, sys_app("", "", "lumen:sep"), true, n)?;
        d.add(g, Kind::Trash, sys_app(tr("Thùng rác", "Recycle Bin"), "shell:RecycleBinFolder", "lumen:trash"), true, n + 1)?;
        Ok(d)
    }

    fn add(&mut self, g: &Gfx, kind: Kind, app: App, pinned: bool, at: usize) -> Result<()> {
        let (v, icon, dot) = (g.comp.CreateContainerVisual()?, g.comp.CreateSpriteVisual()?, g.comp.CreateSpriteVisual()?);
        let i = self.icon;
        match kind {
            Kind::Pad => g.paint(&icon, i, i, self.zoom, |c| {
                let u = i / 40.0;
                c.fill(2.0 * u, 2.0 * u, 36.0 * u, 36.0 * u, 9.0 * u, [0.86, 0.88, 0.93, 1.0]);
                let cols: [Rgba; 9] = [[1.0, 0.36, 0.34, 1.0], [1.0, 0.62, 0.2, 1.0], [0.98, 0.8, 0.2, 1.0], [0.3, 0.8, 0.45, 1.0], [0.25, 0.75, 0.85, 1.0],
                    [0.25, 0.52, 1.0, 1.0], [0.45, 0.4, 0.95, 1.0], [0.75, 0.4, 0.9, 1.0], [0.98, 0.42, 0.65, 1.0]];
                for (n, k) in cols.iter().enumerate() { c.fill((8.5 + (n % 3) as f32 * 8.3) * u, (8.5 + (n / 3) as f32 * 8.3) * u, 6.4 * u, 6.4 * u, 1.9 * u, *k); }
            })?,
            Kind::Sep => g.paint(&icon, 1.0, i, 1.0, |c| c.fill(0.0, 2.0, 1.0, i - 4.0, 0.0, white(0.25)))?,
            _ => {}
        }
        v.Children()?.InsertAtTop(&icon)?;
        v.Children()?.InsertAtTop(&dot)?;
        self.strip.Children()?.InsertAtTop(&v)?;
        self.items.insert(at, Item { kind, app, pinned, wins: vec![], v, icon, dot, pres: 0.0, gone: false, shift: 0.0, bounce: None, dot_state: 0, has_icon: kind == Kind::Pad || kind == Kind::Sep, x: 0.0, size: i, give: Spring::new(1.0, 24.0, 0.42), down: false });
        self.busy = true;
        Ok(())
    }

    pub fn icon_px(&self, g: &Gfx) -> i32 { (self.icon * self.zoom * g.s).ceil() as i32 }
    pub fn missing_icons(&self) -> Vec<String> { self.items.iter().filter(|i| !i.has_icon).map(|i| i.app.launch.clone()).collect() }
    pub fn set_icon(&mut self, g: &Gfx, launch: &str, im: Option<&Rc<Image>>) {
        let s = self.icon;
        for it in self.items.iter_mut().filter(|i| i.app.launch == launch && !i.has_icon) {
            it.has_icon = true;
            let _ = g.paint(&it.icon, s, s, self.zoom, |c| match im {
                Some(im) => c.image(im, 0.0, 0.0, s, s),
                None => {
                    c.fill(2.0, 2.0, s - 4.0, s - 4.0, s * 0.23, [0.35, 0.4, 0.55, 1.0]);
                    c.text(&it.app.name.chars().take(1).collect::<String>().to_uppercase(), 0.0, 0.0, s, s, s * 0.5, 600, Align::Center, WHITE);
                }
            });
        }
        self.busy = true;
    }

    /// Takes the open windows (front to back) with their apps.
    pub fn sync(&mut self, g: &Gfx, open: &[(HWND, App)], front: HWND) -> Result<()> {
        for it in self.items.iter_mut() { it.wins.clear(); }
        for (h, a) in open {
            let at = match self.items.iter().position(|i| i.kind == Kind::App && i.app.key == a.key) {
                Some(p) => p,
                None => {
                    let p = self.items.iter().position(|i| i.kind == Kind::Sep).unwrap_or(self.items.len());
                    self.add(g, Kind::App, a.clone(), false, p)?;
                    p
                }
            };
            let it = &mut self.items[at];
            it.gone = false;
            it.wins.push(*h);
        }
        for it in self.items.iter_mut().filter(|i| i.kind == Kind::App) {
            if it.wins.is_empty() && !it.pinned { it.gone = true; }
            if !it.wins.is_empty() && it.bounce.is_some_and(|b| b > 0.9) { it.bounce = Some(100.0); }
            let st = if it.wins.is_empty() { 0 } else if it.wins.contains(&front) { 2 } else { 1 };
            if st != it.dot_state {
                it.dot_state = st;
                match st {
                    0 => it.dot.SetBrush(None::<&CompositionBrush>)?,
                    1 => g.paint(&it.dot, 4.0, 4.0, 1.0, |c| c.fill(0.0, 0.0, 4.0, 4.0, 2.0, white(0.75)))?,
                    _ => g.paint(&it.dot, 14.0, 4.0, 1.0, |c| c.fill(0.0, 0.0, 14.0, 4.0, 2.0, ACCENT))?,
                }
            }
        }
        self.busy = true;
        Ok(())
    }

    pub fn pins(&self) -> Vec<Pin> {
        self.items.iter().filter(|i| i.kind == Kind::App && i.pinned && !i.gone).map(|i| Pin { name: i.app.name.clone(), launch: i.app.launch.clone(), key: i.app.key.clone() }).collect()
    }
    pub fn pin(&mut self, i: usize, on: bool) {
        self.items[i].pinned = on;
        if !on && self.items[i].wins.is_empty() { self.items[i].gone = true; }
        self.busy = true;
    }
    pub fn bounce(&mut self, i: usize) { self.items[i].bounce = Some(0.0); self.busy = true; }

    /// The icon under the held button, if any, gives way.
    pub fn press(&mut self, i: Option<usize>) { for (n, it) in self.items.iter_mut().enumerate() { let d = Some(n) == i; if it.down != d { it.down = d; self.busy = true; } } }
    /// A window just fell into its icon, which swallows it.
    pub fn gulp(&mut self, h: HWND) { if let Some(i) = self.items.iter_mut().find(|i| i.wins.contains(&h)) { i.give.kick(5.0); self.busy = true; } }

    pub fn hit(&self, x: f32) -> Option<usize> {
        self.items.iter().position(|i| !i.gone && i.kind != Kind::Sep && x >= i.x - GAP / 2.0 && x < i.x + i.size + GAP / 2.0)
    }

    pub fn drag_to(&mut self, x: f32) {
        let Some(from) = self.drag else { return };
        let Some(to) = self.items.iter().position(|i| i.kind == Kind::App && !i.gone && x >= i.x && x < i.x + i.size) else { return };
        if to == from { return; }
        let old: Vec<(String, f32)> = self.items.iter().map(|i| (i.app.key.clone(), i.x)).collect();
        let it = self.items.remove(from);
        self.items.insert(to, it);
        self.drag = Some(to);
        let slots = self.place();
        for (it, (_, x)) in self.items.iter_mut().zip(&slots.1) {
            if let Some(o) = old.iter().find(|o| o.0 == it.app.key) { it.shift = o.1 - x; }
        }
        self.busy = true;
    }

    fn place(&self) -> (f32, Vec<(f32, f32)>, f32) {
        let rest: Vec<(f32, bool)> = self.items.iter().map(|i| ((if i.kind == Kind::Sep { SEP_W } else { self.icon + GAP }) * i.pres, i.kind != Kind::Sep)).collect();
        let (left, wide) = layout(&rest, self.w / 2.0, self.cx, self.zoom, self.hover, (self.icon + GAP) * 2.7);
        let mut x = left;
        let mut out = Vec::new();
        for (w, r) in wide.iter().zip(&rest) {
            let f = if r.0 > 0.0 { w / r.0 } else { 1.0 };
            let size = if r.1 { w - GAP * f * (r.0 / (self.icon + GAP)).min(1.0) } else { 1.0 };
            out.push((x + (w - size) / 2.0, size));
            x += w;
        }
        (left, out, x - left)
    }

    /// Advances all movement; true while something still moves.
    pub fn step(&mut self, g: &Gfx, dt: f32, magnify: bool) -> Result<bool> {
        if !self.busy && self.cursor.is_none() { return Ok(false); }
        let mut moving = false;
        let go = |v: &mut f32, to: f32, rate: f32, m: &mut bool| { *v = toward(*v, to, rate, dt); if *v != to { *m = true; } };
        let over = self.cursor.is_some() && self.drag.is_none();
        go(&mut self.hover, (over && magnify) as u8 as f32, 14.0, &mut moving);
        if let Some(c) = self.cursor { if self.hover < 0.05 { self.cx = c; } go(&mut self.cx, c, 45.0, &mut moving); }
        let bh = self.icon + 20.0;
        moving |= self.rise.step(!self.hidden as u8 as f32, dt);
        self.off = (bh + MARGIN * 2.0 + SHADOW) * (1.0 - self.rise.x);
        for it in self.items.iter_mut() {
            go(&mut it.pres, !it.gone as u8 as f32, 12.0, &mut moving);
            go(&mut it.shift, 0.0, 14.0, &mut moving);
            moving |= it.give.step(if it.down { 0.84 } else { 1.0 }, dt);
            if let Some(b) = &mut it.bounce {
                *b += dt;
                moving = true;
                // 100+ means "the window is there": finish the current hop and stop.
                let hop = (*b % 100.0 % 0.62) / 0.62;
                if *b > 6.0 && *b < 99.0 || *b >= 100.62 || (*b >= 100.0 && hop > 0.95) { it.bounce = None; }
            }
        }
        let strip = &self.strip;
        self.items.retain(|i| { let keep = !(i.gone && i.pres <= 0.0); if !keep { if let Ok(c) = strip.Children() { let _ = c.Remove(&i.v); } } keep });

        let (left, slots, total) = self.place();
        let base = self.vh - MARGIN;
        let (l, w) = (left - PAD + GAP / 2.0, total + 2.0 * PAD - GAP);
        (self.left, self.width) = (l, w);
        self.body.SetOffset(v3(0.0, self.off))?;
        self.glass.SetOffset(v3(l, base - bh))?;
        self.glass.SetSize(v2(w, bh))?;
        self.clip.SetRight(w)?;
        self.frame.SetOffset(v3(l - SHADOW, base - bh - SHADOW))?;
        self.frame.SetSize(v2(w + 2.0 * SHADOW, bh + 2.0 * SHADOW))?;
        for (n, (it, (x, size))) in self.items.iter_mut().zip(slots).enumerate() {
            (it.x, it.size) = (x + it.shift, size);
            let up = it.bounce.map_or(0.0, |b| ((b % 100.0 % 0.62) / 0.62 * std::f32::consts::PI).sin());
            let hop = up * self.icon * 0.55;
            // flat on the ground, slender in the air
            let tall = it.give.x * if it.bounce.is_some() { 0.90 + 0.16 * up.min(0.7) / 0.7 } else { 1.0 };
            let wide = it.give.x * if it.bounce.is_some() { 1.06 - 0.09 * up.min(0.7) / 0.7 } else { 1.0 };
            let lift = if self.drag == Some(n) { 8.0 } else { 0.0 };
            let k = if it.kind == Kind::Sep { 1.0 } else { size / self.icon };
            it.v.SetOffset(v3(it.x, base - LIFT - hop - lift))?;
            it.v.SetOpacity(it.pres)?;
            it.icon.SetScale(windows_numerics::Vector3 { x: k * wide, y: k * tall, z: 1.0 })?;
            it.icon.SetOffset(v3(size * (1.0 - wide) / 2.0, -self.icon * k * tall))?;
            let dw = if it.dot_state == 2 { 14.0 } else { 4.0 };
            it.dot.SetOffset(v3((size - dw) / 2.0, 4.0 + hop + lift))?;
        }
        // name label
        let want = if self.off.abs() < 1.0 && over { self.cursor.and_then(|c| self.hit(c)) } else { None };
        if let Some(n) = want.filter(|_| want != self.label_for) { self.draw_label(g, n)?; }
        if let Some(n) = want { let it = &self.items[n]; self.label.SetOffset(v3((it.x + it.size / 2.0 - self.label_w / 2.0).round(), base - LIFT - it.size - 38.0))?; }
        self.label_for = want;
        go(&mut self.label_a, want.is_some() as u8 as f32, 20.0, &mut moving);
        self.label.SetOpacity(self.label_a)?;
        self.busy = moving;
        Ok(moving)
    }

    fn draw_label(&mut self, g: &Gfx, n: usize) -> Result<()> {
        let t = self.items[n].app.name.clone();
        let w = (g.measure(&t, 12.5, 500) + 22.0).min(320.0);
        let v = g.sprite(w, 28.0, |c| {
            c.fill(0.5, 0.5, w - 1.0, 27.0, 9.0, [0.12, 0.12, 0.15, 0.94]);
            c.stroke(0.5, 0.5, w - 1.0, 27.0, 9.0, 1.0, white(0.14));
            c.text(&t, 10.0, 0.0, w - 20.0, 27.0, 12.5, 500, Align::Center, white(0.95));
        })?;
        self.label.Children()?.RemoveAll()?;
        self.label.Children()?.InsertAtTop(&v)?;
        self.label_w = w;
        Ok(())
    }

    /// Area that takes the mouse, in dips on the screen of height `sh`.
    pub fn area(&self, sh: f32) -> (f32, f32, f32, f32) {
        // hidden: only the last pixels of the screen, as wide as the dock, so other corners stay free
        if self.hidden { return (self.left, sh - 2.0, self.width, 2.0); }
        let h = if self.hover > 0.3 { self.icon * (1.0 + (self.zoom - 1.0) * 0.9) + LIFT } else { self.icon + 20.0 } + MARGIN;
        (self.left, sh - h, self.width, h)
    }

    /// Icon of a window in dips from the top of the dock's view.
    pub fn target(&self, h: HWND) -> Option<(f32, f32, f32)> {
        let it = self.items.iter().find(|i| i.wins.contains(&h))?;
        Some((it.x, self.vh - MARGIN - LIFT - self.icon, it.size))
    }
    /// What the icon of this window is painted with, to show it elsewhere too.
    pub fn face(&self, h: HWND) -> Option<CompositionBrush> { self.items.iter().find(|i| i.has_icon && i.wins.contains(&h))?.icon.Brush().ok() }
    pub fn wake(&mut self) { self.busy = true; }
    pub fn launch(&mut self, i: usize) { let l = self.items[i].app.launch.clone(); self.bounce(i); sys::open(&l, ""); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn slots() -> Vec<(f32, bool)> { vec![(50.0, true); 9] }
    #[test]
    fn at_rest_it_is_centred() {
        let (l, w) = layout(&slots(), 500.0, 600.0, 1.6, 0.0, 130.0);
        assert_eq!((l, w.iter().sum::<f32>()), (275.0, 450.0));
    }
    #[test]
    fn icon_under_the_cursor_stays_there() {
        for cx in [280.0, 410.0, 500.0, 655.0, 720.0] {
            let rest_slot = ((cx - 275.0) / 50.0) as usize;
            let (l, w) = layout(&slots(), 500.0, cx, 1.6, 1.0, 130.0);
            let start: f32 = l + w[..rest_slot].iter().sum::<f32>();
            assert!(cx >= start - 0.01 && cx <= start + w[rest_slot] + 0.01, "cursor {cx}");
        }
    }
    #[test]
    fn swell_has_its_top_at_the_cursor() {
        assert!((swell(0.0, 100.0, 1.6, 1.0) - 1.6).abs() < 1e-5);
        assert!((swell(100.0, 100.0, 1.6, 1.0) - 1.0).abs() < 1e-5);
        assert!(swell(30.0, 100.0, 1.6, 1.0) > swell(60.0, 100.0, 1.6, 1.0));
    }
}
