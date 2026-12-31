//! All open windows at a glance: they fly out of their places into a grid, alive, and the chosen one flies back to the front.
//! Each is one live DWM thumbnail, which costs this program nothing while it lies still. Hidden windows stand in the grid with their last picture.
use crate::{gfx::*, lang::tr, motion, say, sys};
use std::{collections::HashMap, rc::Rc, sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Condvar, Mutex}, time::{Duration, Instant}};
use windows::{core::*, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::{Foundation::*, Graphics::Dwm::*, System::Threading::*}};

const FLY: f32 = 0.34;
const GAP: f32 = 30.0;
/// Room for the name below each window.
const FOOT: f32 = 40.0;
type Box4 = [f32; 4];

pub struct Entry { pub h: isize, pub title: String, pub launch: String, pub hidden: bool, pub win: RECT }
struct Item { e: Entry, cell: Box4, label: ContainerVisual, parts: Vec<Visual>, face: Option<SpriteVisual>, icon: Option<Rc<Image>>, x: SpriteVisual }

struct Slot { h: isize, thumb: isize, from: Box4, to: Box4, at: Box4, t: f32 }
struct Air { slots: Mutex<Vec<Slot>>, go: Condvar, end: AtomicBool }

pub struct View {
    pub h: HWND, _t: DesktopWindowTarget, back: Vec<Visual>, names: ContainerVisual, ring: SpriteVisual, items: Vec<Item>, air: Arc<Air>,
    pub sel: usize, over_x: bool, size: (f32, f32), clock: f32, pub closing: bool, pub picked: Option<isize>, pub asked: Option<(isize, Instant)>,
}

/// Places for windows of these sizes, in rows as high as the space allows, in the order given. `[x, y, w, h]`.
pub fn arrange(sizes: &[(f32, f32)], area: Box4, gap: f32, foot: f32) -> Vec<Box4> {
    let wide: Vec<f32> = sizes.iter().map(|s| (s.0 / s.1.max(1.0)).clamp(0.55, 2.6)).collect();
    let mut best: (f32, Vec<std::ops::Range<usize>>) = (0.0, vec![]);
    for r in 1..=sizes.len().min(8) {
        let share = wide.iter().sum::<f32>() / r as f32;
        let (mut rows, mut from, mut sum) = (vec![], 0, 0.0);
        for (n, w) in wide.iter().enumerate() {
            // a window belongs to the row where most of it falls
            if n > from && rows.len() + 1 < r && sum + w / 2.0 > share * (rows.len() + 1) as f32 { rows.push(from..n); from = n; }
            sum += w;
        }
        rows.push(from..wide.len());
        let k = rows.len() as f32;
        let mut h = (area[3] - k * foot - (k - 1.0) * gap) / k;
        for q in &rows { h = h.min((area[2] - (q.len() - 1) as f32 * gap) / wide[q.clone()].iter().sum::<f32>()); }
        if h > best.0 { best = (h, rows); }
    }
    let (h, rows) = best;
    // nothing gets larger than it is
    let own = |n: usize| { let (w, hh) = sizes[n]; let k = (h * wide[n] / w).min(h / hh).min(0.92); (w * k, hh * k) };
    let high: Vec<f32> = rows.iter().map(|q| q.clone().map(|n| own(n).1).fold(0.0, f32::max)).collect();
    let mut y = area[1] + (area[3] - high.iter().sum::<f32>() - rows.len() as f32 * foot - (rows.len().max(1) - 1) as f32 * gap) / 2.0;
    let mut out = vec![];
    for (q, hh) in rows.iter().zip(&high) {
        let mut x = area[0] + (area[2] - q.clone().map(|n| own(n).0).sum::<f32>() - (q.len() - 1) as f32 * gap) / 2.0;
        for n in q.clone() { let (w, h) = own(n); out.push([x, y + (hh - h) / 2.0, w, h]); x += w + gap; }
        y += hh + foot + gap;
    }
    out
}

fn four(r: &RECT) -> Box4 { [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32] }
fn between(a: &Box4, b: &Box4, t: f32) -> Box4 { let e = 1.0 - (1.0 - t).powi(4); std::array::from_fn(|i| a[i] + (b[i] - a[i]) * e) }
fn put(thumb: isize, r: &Box4) {
    let (l, t) = (r[0].round() as i32, r[1].round() as i32);
    let d = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE, rcDestination: RECT { left: l, top: t, right: l + r[2].round() as i32, bottom: t + r[3].round() as i32 }, fVisible: true.into(), ..Default::default() };
    unsafe { let _ = DwmUpdateThumbnailProperties(thumb, &d); }
}

/// Moves the windows on a thread of its own and sleeps while they lie still.
fn fly(air: Arc<Air>, pace: f32) {
    unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST); }
    let period = sys::screen_period();
    let mut last = Instant::now();
    loop {
        {
            let mut l = air.slots.lock().unwrap();
            while !air.end.load(SeqCst) && l.iter().all(|s| s.t >= 1.0) { l = air.go.wait(l).unwrap(); last = Instant::now(); }
        }
        if air.end.load(SeqCst) { break; }
        if unsafe { DwmFlush() }.is_err() { std::thread::sleep(Duration::from_millis(7)); }
        let dt = motion::frame_time(last.elapsed().as_secs_f32(), period).min(0.03f32.max(period));
        last = Instant::now();
        for s in air.slots.lock().unwrap().iter_mut().filter(|s| s.t < 1.0) {
            s.t = (s.t + dt / FLY * pace).min(1.0);
            s.at = between(&s.from, &s.to, s.t);
            put(s.thumb, &s.at);
        }
    }
    for s in air.slots.lock().unwrap().drain(..) { unsafe { let _ = DwmUnregisterThumbnail(s.thumb); } }
}

impl View {
    /// `w` and `hgt` in pixels. `list` has the front window first.
    pub fn new(g: &Gfx, h: HWND, w: f32, hgt: f32, list: Vec<Entry>, imgs: &HashMap<String, Rc<Image>>) -> Result<View> {
        let (t, root) = g.target(h)?;
        let c = &g.comp;
        let (dw, dh) = (w / g.s, hgt / g.s);
        let (glass, _) = g.glass(dw, dh, 0.0)?;
        glass.SetClip(None)?;
        let tint = c.CreateSpriteVisual()?;
        tint.SetSize(v2(dw, dh))?;
        tint.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 120, R: 8, G: 8, B: 16 })?)?;
        let hint = if list.is_empty() { tr("Không có cửa sổ nào đang mở", "No window is open") } else { tr("Bấm để chuyển tới, Delete để đóng, Esc để thoát", "Click to switch, Delete to close, Esc to leave") };
        let foot = g.sprite(500.0, 22.0, |c| c.text(hint, 0.0, 0.0, 500.0, 21.0, 12.0, 500, Align::Center, white(0.55)))?;
        foot.SetOffset(v3(((dw - 500.0) / 2.0).round(), if list.is_empty() { dh / 2.0 } else { dh - 34.0 }))?;
        let names = c.CreateContainerVisual()?;
        let ring = c.CreateSpriteVisual()?;
        for v in [&glass.cast::<Visual>()?, &tint.cast()?, &foot.cast()?, &ring.cast()?, &names.cast()?] { root.Children()?.InsertAtTop(v)?; }
        let air = Arc::new(Air { slots: Mutex::new(vec![]), go: Condvar::new(), end: AtomicBool::new(false) });
        let mut v = View { h, _t: t, back: vec![glass.cast()?, tint.cast()?, foot.cast()?, ring.cast()?], names, ring, items: vec![], air, sel: 0, over_x: false, size: (w, hgt), clock: 0.0, closing: false, picked: None, asked: None };
        {
            let mut l = v.air.slots.lock().unwrap();
            // the last one registered lies on top
            for e in list.iter().rev().filter(|e| !e.hidden) {
                let Ok(thumb) = (unsafe { DwmRegisterThumbnail(h, HWND(e.h as _)) }) else { continue };
                let at = four(&e.win);
                put(thumb, &at);
                l.push(Slot { h: e.h, thumb, from: at, to: at, at, t: 1.0 });
            }
        }
        for e in list { let i = v.item(g, e, imgs)?; v.items.push(i); }
        v.lay(g)?;
        // the window that was in front is where one comes from; the one before it is where one wants to go
        v.select(g, if v.items.len() > 1 && !v.items[1].e.hidden { 1 } else { 0 });
        for x in v.fades() { Gfx::play(&x, "Opacity", &Self::ramp(0.0, 1.0))?; }
        let (air, pace) = (v.air.clone(), motion::pace());
        sys::spawn("view", move || fly(air, pace));
        Ok(v)
    }

    fn ramp(a: f32, b: f32) -> Vec<f32> { (0..=24).map(|n| { let t = n as f32 / 24.0; a + (b - a) * t * t * (3.0 - 2.0 * t) }).collect() }
    fn fades(&self) -> Vec<Visual> { self.back.iter().cloned().chain(self.items.iter().flat_map(|i| i.parts.iter().cloned())).collect() }

    fn item(&self, g: &Gfx, e: Entry, imgs: &HashMap<String, Rc<Image>>) -> Result<Item> {
        let label = g.comp.CreateContainerVisual()?;
        let im = imgs.get(&e.launch).cloned();
        let title = if e.hidden { say!("{}, đang ẩn", "{}, hidden", e.title) } else { e.title.clone() };
        let t = g.measure(&title, 13.0, 600).min(250.0);
        let w = t + 28.0;
        let name = g.sprite(w, 24.0, |c| {
            if let Some(i) = &im { c.image(i, 0.0, 2.0, 20.0, 20.0); }
            c.text(&title, 27.0, 0.0, t + 1.0, 23.0, 13.0, 600, Align::Left, white(0.95));
        })?;
        name.SetOffset(v3(-w / 2.0, 9.0))?;
        let x = g.sprite(22.0, 22.0, |c| { c.fill(0.0, 0.0, 22.0, 22.0, 11.0, [0.92, 0.30, 0.28, 1.0]); c.glyph("\u{E711}", 0.0, 0.0, 22.0, 22.0, 9.0, WHITE); })?;
        x.SetOffset(v3(w / 2.0 + 8.0, 10.0))?;
        x.SetIsVisible(false)?;
        label.Children()?.InsertAtTop(&name)?;
        label.Children()?.InsertAtTop(&x)?;
        self.names.Children()?.InsertAtTop(&label)?;
        let mut parts = vec![name.cast()?, x.cast()?];
        let mut face = None;
        if e.hidden {
            let f = g.comp.CreateSpriteVisual()?;
            self.names.Children()?.InsertAtBottom(&f)?;
            parts.push(f.cast()?);
            face = Some(f);
        }
        Ok(Item { e, cell: [0.0; 4], label, parts, face, icon: im, x })
    }

    /// Works out the grid and sends everything on its way there.
    fn lay(&mut self, g: &Gfx) -> Result<()> {
        let s = g.s;
        let sizes: Vec<(f32, f32)> = self.items.iter().map(|i| { let r = four(&i.e.win); (r[2].max(80.0), r[3].max(60.0)) }).collect();
        let (w, h) = self.size;
        let cells = arrange(&sizes, [56.0 * s, 44.0 * s, w - 112.0 * s, h - 92.0 * s], GAP * s, FOOT * s);
        for (i, c) in self.items.iter_mut().zip(&cells) {
            i.cell = *c;
            i.label.SetOffset(v3(((c[0] + c[2] / 2.0) / s).round(), ((c[1] + c[3]) / s).round()))?;
            if let Some(f) = &i.face {
                let (w, h) = (c[2] / s, c[3] / s);
                f.SetOffset(v3(c[0] / s, c[1] / s))?;
                f.SetSize(v2(w, h))?;
                if f.Brush().is_err() { g.paint(f, w, h, 1.0, |c| { c.fill(0.0, 0.0, w, h, 9.0, white(0.10)); c.stroke(0.5, 0.5, w - 1.0, h - 1.0, 9.0, 1.0, white(0.16)); if let Some(m) = &i.icon { let k = (h * 0.4).min(72.0); c.image(m, (w - k) / 2.0, (h - k) / 2.0, k, k); } })?; }
            }
        }
        let mut l = self.air.slots.lock().unwrap();
        for i in &self.items { if let Some(q) = l.iter_mut().find(|q| q.h == i.e.h) { (q.from, q.to, q.t) = (q.at, i.cell, 0.0); } }
        self.air.go.notify_all();
        Ok(())
    }

    /// The last picture of a hidden window has been found.
    pub fn picture(&mut self, g: &Gfx, h: isize, im: &Image) {
        let s = g.s;
        let Some(i) = self.items.iter().find(|i| i.e.h == h) else { return };
        let (Some(f), c) = (&i.face, i.cell) else { return };
        let (w, hh) = (c[2] / s, c[3] / s);
        let _ = g.paint(f, w, hh, 1.0, |k| { k.round_image(im, 0.0, 0.0, w, hh, 8.0); k.fill(0.0, 0.0, w, hh, 8.0, black(0.30)); });
    }

    fn select(&mut self, g: &Gfx, n: usize) {
        for (k, i) in self.items.iter().enumerate() { let _ = i.x.SetIsVisible(k == n); }
        self.sel = n;
        let Some(i) = self.items.get(n) else { let _ = self.ring.SetIsVisible(false); return };
        let s = g.s;
        let (c, m) = (i.cell, 7.0);
        let (w, h) = (c[2] / s + 2.0 * m, c[3] / s + 2.0 * m);
        let _ = self.ring.SetIsVisible(true);
        let _ = g.paint(&self.ring, w, h, 1.0, |k| { k.fill(0.0, 0.0, w, h, 14.0, white(0.20)); k.stroke(1.5, 1.5, w - 3.0, h - 3.0, 13.0, 3.0, [0.45, 0.62, 1.0, 1.0]); });
        let _ = self.ring.SetOffset(v3(c[0] / s - m, c[1] / s - m));
    }
    fn at(&self, x: f32, y: f32) -> Option<usize> { self.items.iter().position(|i| { let c = i.cell; (c[0] - 6.0..c[0] + c[2] + 6.0).contains(&x) && (c[1] - 6.0..c[1] + c[3] + FOOT).contains(&y) }) }
    /// Whether the cross of the marked window lies here; `x` and `y` in pixels.
    fn on_x(&self, s: f32, x: f32, y: f32) -> bool {
        let Some(i) = self.items.get(self.sel) else { return false };
        let (Ok(a), Ok(b)) = (i.label.Offset(), i.x.Offset()) else { return false };
        let (x, y) = (x / s - a.x - b.x, y / s - a.y - b.y);
        (-4.0..26.0).contains(&x) && (-4.0..26.0).contains(&y)
    }
    pub fn hover(&mut self, g: &Gfx, x: f32, y: f32) {
        if self.on_x(g.s, x, y) { self.over_x = true; return; }
        self.over_x = false;
        if let Some(n) = self.at(x, y) { if n != self.sel { self.select(g, n); } }
    }
    /// What a click means: `Some(Ok)` a window to go to, `Some(Err)` one to close, `None` empty space.
    pub fn click(&self, g: &Gfx, x: f32, y: f32) -> Option<std::result::Result<isize, isize>> {
        if self.on_x(g.s, x, y) { return self.items.get(self.sel).map(|i| Err(i.e.h)); }
        self.at(x, y).map(|n| Ok(self.items[n].e.h))
    }
    pub fn chosen(&self) -> Option<isize> { self.items.get(self.sel).map(|i| i.e.h) }
    pub fn hidden(&self, h: isize) -> bool { self.items.iter().any(|i| i.e.h == h && i.e.hidden) }
    pub fn arrow(&mut self, g: &Gfx, dx: i32, dy: i32) {
        if self.items.is_empty() { return; }
        let n = self.items.len() as i32;
        if dy == 0 { return self.select(g, (self.sel as i32 + dx).rem_euclid(n) as usize); }
        let mid = |i: &Item| (i.cell[0] + i.cell[2] / 2.0, i.cell[1] + i.cell[3] / 2.0);
        let me = mid(&self.items[self.sel]);
        let to = self.items.iter().enumerate().filter(|(_, i)| (mid(i).1 - me.1) * dy as f32 > i.cell[3].min(self.items[self.sel].cell[3]) / 2.0)
            .min_by(|a, b| { let f = |i: &Item| (mid(i).1 - me.1).abs() * 2.0 + (mid(i).0 - me.0).abs(); f(a.1).total_cmp(&f(b.1)) }).map(|x| x.0);
        if let Some(k) = to { self.select(g, k); }
    }

    /// Windows that are gone leave the grid and the others close up.
    pub fn sync(&mut self, g: &Gfx, there: impl Fn(isize) -> bool) {
        if self.closing || self.items.iter().all(|i| there(i.e.h)) { return; }
        let (keep, gone): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items).into_iter().partition(|i| there(i.e.h));
        self.items = keep;
        for i in &gone {
            if let Ok(c) = self.names.Children() { let _ = c.Remove(&i.label); if let Some(f) = &i.face { let _ = c.Remove(f); } }
        }
        self.air.slots.lock().unwrap().retain(|q| { let stay = !gone.iter().any(|i| i.e.h == q.h); if !stay { unsafe { let _ = DwmUnregisterThumbnail(q.thumb); } } stay });
        let _ = self.lay(g);
        self.select(g, self.sel.min(self.items.len().saturating_sub(1)));
        self.clock = 0.0;
    }

    /// Everything flies back; `to` ends up in front.
    pub fn leave(&mut self, to: Option<isize>) {
        if self.closing { return; }
        (self.closing, self.picked, self.clock) = (true, to, 0.0);
        let mut l = self.air.slots.lock().unwrap();
        if let Some(n) = to.and_then(|h| l.iter().position(|q| q.h == h)) {
            // registered anew it lies on top
            if let Ok(t) = unsafe { DwmRegisterThumbnail(self.h, HWND(l[n].h as _)) } {
                put(t, &l[n].at);
                unsafe { let _ = DwmUnregisterThumbnail(l[n].thumb); }
                l[n].thumb = t;
            }
        }
        for q in l.iter_mut() { (q.from, q.to, q.t) = (q.at, four(&sys::frame_rect(HWND(q.h as _))), 0.0); }
        self.air.go.notify_all();
        drop(l);
        for x in self.fades() { let _ = Gfx::play(&x, "Opacity", &Self::ramp(1.0, 0.0)); }
    }

    /// None once it has closed.
    pub fn step(&mut self, dt: f32) -> Option<bool> {
        let still = self.clock < FLY + 0.03 || self.air.slots.lock().unwrap().iter().any(|q| q.t < 1.0);
        self.clock += dt;
        if self.closing && !still { return None; }
        Some(still)
    }
}
impl Drop for View { fn drop(&mut self) { self.air.end.store(true, SeqCst); let _l = self.air.slots.lock(); self.air.go.notify_all(); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_never_overlap_and_keep_their_shape() {
        let area = [50.0, 40.0, 1800.0, 950.0];
        let some = [(1920.0, 1040.0), (900.0, 1000.0), (1100.0, 700.0), (300.0, 80.0), (400.0, 1040.0), (1920.0, 1040.0), (640.0, 480.0)];
        for n in 0..=21 {
            let sizes: Vec<(f32, f32)> = (0..n).map(|i| some[i * 5 % 7]).collect();
            let l = arrange(&sizes, area, 30.0, 40.0);
            assert_eq!(l.len(), n);
            for (i, a) in l.iter().enumerate() {
                assert!(a[0] >= area[0] - 0.5 && a[0] + a[2] <= area[0] + area[2] + 0.5 && a[1] >= area[1] - 0.5 && a[1] + a[3] + 40.0 <= area[1] + area[3] + 0.5, "{n} {i} {a:?}");
                assert!((a[2] / a[3] - sizes[i].0 / sizes[i].1).abs() < 0.01 && a[2] <= sizes[i].0 && a[2] > 20.0);
                for b in &l[i + 1..] { assert!(a[0] + a[2] <= b[0] + 0.5 || b[0] + b[2] <= a[0] + 0.5 || a[1] + a[3] + 40.0 <= b[1] + 0.5 || b[1] + b[3] + 40.0 <= a[1] + 0.5, "{n} {i}"); }
            }
        }
        // two wide ones stand side by side, large
        assert!(arrange(&[(1920.0, 1040.0); 2], area, 30.0, 40.0)[0][2] > 850.0);
    }
}
