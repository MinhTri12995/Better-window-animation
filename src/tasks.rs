//! The task manager: what runs, what it costs, and ways to close it.
use crate::{lang::tr, say};
use crate::{card::{Card, M}, gfx::*, ram::{size, Task}, rows::Rows, sys::fold};
use std::{collections::HashMap, rc::Rc};
use windows::{core::*, Win32::Foundation::HWND};

pub const W: f32 = 420.0;
pub const H: f32 = 560.0;
const X: f32 = 16.0;
const IN: f32 = W - 2.0 * X;
const LIST: f32 = 186.0;
const VIEW: f32 = 312.0;
const LINE: f32 = 39.0;
const FOOT: f32 = 508.0;
const BLUE: Rgba = [0.24, 0.55, 1.0, 1.0];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Tab(bool), Sort(bool), Row(usize), Quit, End, Trim, Folder, Windows }

#[derive(Clone, PartialEq)]
pub struct Line { title: String, path: String, sub: String, cpu: u16, ram: String, share: u8, over: bool, sel: bool, icon: bool }

pub struct Tasks {
    pub card: Card, pub query: String, pub over: Option<Act>, pub dirty: bool, all: Vec<Task>, order: Vec<String>, pub sel: Option<String>,
    background: bool, by_ram: bool, rows: Rows<String, Line>, hist: Vec<(f32, f32)>, pub sure: bool, pub note: String, air: crate::fan::Air,
}

/// The programs to list, in order. The usual list holds what has a window and what works or weighs in the background.
pub fn pick(all: &[Task], every: bool, by_ram: bool, query: &str) -> Vec<String> {
    let q = fold(query);
    let mut v: Vec<&Task> = all.iter().filter(|t| if q.is_empty() { every || t.open || t.may_end && (t.bytes > 80 << 20 || t.cpu >= 1.0) } else { fold(&t.title).contains(&q) || t.exe.contains(&q) }).collect();
    // small shares of the processor dance around; below one percent memory decides
    let c = |t: &Task| if t.cpu < 1.0 { 0 } else { (t.cpu * 10.0) as u64 };
    v.sort_by(|a, b| if by_ram { b.bytes.cmp(&a.bytes) } else { (c(b), b.bytes).cmp(&(c(a), a.bytes)) });
    v.into_iter().map(|t| t.exe.clone()).collect()
}

impl Tasks {
    pub fn new(g: &Gfx, h: HWND, x: f32) -> Result<Tasks> {
        let card = Card::sized(g, h, W, H, x)?;
        let rows = Rows::new(g, M + X - 6.0, M + LIST, IN + 12.0, VIEW)?;
        card.body.Children()?.InsertAtTop(&rows.area)?;
        Ok(Tasks { card, query: String::new(), over: None, dirty: true, all: vec![], order: vec![], sel: None, background: false, by_ram: true, rows, hist: vec![], sure: false, note: String::new(), air: Default::default() })
    }
    pub fn feed(&mut self, all: Vec<Task>, cpu: f32, ram: f32) {
        self.all = all;
        self.hist.push((cpu, ram));
        if self.hist.len() > 60 { self.hist.remove(0); }
        self.sort(false);
    }
    pub fn air(&mut self, a: crate::fan::Air) { if self.air != a { (self.air, self.dirty) = (a, true); } }
    /// While the cursor is over the list nothing changes places, so a click lands on the row it was meant for.
    fn sort(&mut self, now: bool) {
        let new = pick(&self.all, self.background, self.by_ram, &self.query);
        if now || !matches!(self.over, Some(Act::Row(_))) || self.order.is_empty() { self.order = new; }
        else { self.order.retain(|k| new.contains(k)); for k in new { if !self.order.contains(&k) { self.order.push(k); } } }
        if self.sel.as_ref().is_some_and(|s| !self.order.contains(s)) { (self.sel, self.sure) = (None, false); }
        self.dirty = true;
    }
    pub fn typed(&mut self) { self.rows.top(); self.sort(true); }
    pub fn chosen(&self) -> Option<&Task> { let s = self.sel.as_ref()?; self.all.iter().find(|t| t.exe == *s) }
    pub fn icons(&self) -> Vec<String> { self.order.iter().take(40).filter_map(|k| self.all.iter().find(|t| t.exe == *k)).map(|t| t.path.clone()).filter(|p| !p.is_empty()).collect() }
    pub fn wheel(&mut self, d: f32) { self.rows.wheel(d); }
    pub fn arrow(&mut self, d: i32) {
        let n = self.sel.as_ref().and_then(|s| self.order.iter().position(|k| k == s)).map_or(0, |n| (n as i32 + d).clamp(0, self.order.len() as i32 - 1) as usize);
        self.sel = self.order.get(n).cloned();
        self.sure = false;
        self.rows.show(n);
        self.dirty = true;
    }
    pub fn point(&mut self, a: Option<Act>) { if self.over != a { (self.over, self.dirty) = (a, true); } }
    /// What the card settles by itself; the rest comes back.
    pub fn act(&mut self, a: Act) -> Option<Act> {
        match a {
            Act::Tab(b) => { self.background = b; self.rows.top(); self.sort(true); }
            Act::Sort(ram) => { self.by_ram = ram; self.rows.top(); self.sort(true); }
            Act::Row(n) => { let k = self.order.get(n).cloned(); self.sel = if self.sel == k { None } else { k }; self.sure = false; self.note.clear(); }
            Act::End if !self.sure => self.sure = self.chosen().is_some_and(|t| t.may_end),
            a => { self.sure = false; self.dirty = true; return Some(a); }
        }
        self.dirty = true;
        None
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Act> {
        let (x, y) = (x - M, y - M);
        if !(X - 6.0..W - X + 6.0).contains(&x) { return None; }
        if (10.0..40.0).contains(&y) && x > W - X - 104.0 { return Some(Act::Windows); }
        if (116.0..150.0).contains(&y) && x > W - X - 150.0 { return Some(Act::Tab(x > W - X - 75.0)); }
        if (158.0..182.0).contains(&y) { return if x > W - X - 78.0 { Some(Act::Sort(true)) } else if x > W - X - 146.0 { Some(Act::Sort(false)) } else { None }; }
        if (FOOT..FOOT + 36.0).contains(&y) && self.sel.is_some() { return [Act::Quit, Act::End, Act::Trim, Act::Folder].get(((x - X) / (IN / 4.0)).max(0.0) as usize).copied(); }
        self.rows.at(y - LIST).map(|(n, _)| Act::Row(n))
    }

    pub fn step(&mut self, g: &Gfx, dt: f32, imgs: &HashMap<String, Rc<Image>>) -> Option<bool> {
        let mut moving = self.card.slide(dt)?;
        if std::mem::take(&mut self.dirty) {
            self.draw(g);
            let max = self.order.iter().filter_map(|k| self.all.iter().find(|t| t.exe == *k)).map(|t| t.bytes).max().unwrap_or(1).max(1);
            let items = self.order.iter().enumerate().filter_map(|(n, k)| {
                let t = self.all.iter().find(|t| t.exe == *k)?;
                let kind = if t.open { tr("Đang mở", "Open") } else if t.may_end { tr("Chạy ngầm", "Background") } else { tr("Của Windows", "Part of Windows") };
                Some((k.clone(), LINE, Line { title: t.title.clone(), path: t.path.clone(), sub: if t.count > 1 { say!("{kind} · {} tiến trình", "{kind} · {} processes", t.count) } else { kind.into() },
                    cpu: (t.cpu * 10.0).round() as u16, ram: size(t.bytes), share: (t.bytes * 60 / max) as u8, over: self.over == Some(Act::Row(n)), sel: self.sel.as_ref() == Some(k), icon: imgs.contains_key(&t.path) }))
            }).collect();
            self.rows.set(items);
        }
        moving |= self.rows.step(g, dt, |c, l, h| line(c, l, h, imgs));
        Some(moving)
    }

    fn draw(&self, g: &Gfx) {
        let now = self.hist.last().copied().unwrap_or_default();
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            c.text(tr("Tác vụ", "Tasks"), X + 2.0, 9.0, 160.0, 32.0, 18.0, 700, Align::Left, WHITE);
            if self.over == Some(Act::Windows) { c.fill(W - X - 104.0, 12.0, 104.0, 27.0, 9.0, white(0.12)); }
            c.text(tr("Bản của Windows", "Windows version"), W - X - 104.0, 12.0, 104.0, 26.0, 11.5, 500, Align::Center, white(0.6));
            // a third tile only where the machine tells how its fans turn
            let (fans, gpu) = (&self.air.fans, self.air.gpu);
            let tiles = if fans.is_empty() && gpu.is_none() { 2.0 } else { 3.0 };
            // calm, then amber, then red
            let warm = |t: u32| if t >= 92 { [1.0, 0.45, 0.4, 1.0] } else if t >= 80 { [1.0, 0.75, 0.35, 1.0] } else { white(0.85) };
            let wide = (IN - 10.0 * (tiles - 1.0)) / tiles;
            for (n, (t, v, k)) in [("CPU", now.0, BLUE), ("RAM", now.1, [0.66, 0.52, 1.0, 1.0])].into_iter().enumerate() {
                let (x, w) = (X + n as f32 * (wide + 10.0), wide);
                c.fill(x, 48.0, w, 58.0, 13.0, white(0.07));
                c.text(t, x + 13.0, 53.0, 60.0, 18.0, 11.5, 600, Align::Left, white(0.6));
                c.text(&format!("{:.0}%", v * 100.0), x + 13.0, 69.0, 70.0, 30.0, 21.0, 700, Align::Left, WHITE);
                if let (0, Some(d)) = (n, self.air.cpu) { c.text(&format!("{d}°C"), x + 41.0, 53.0, 36.0, 18.0, 11.5, 600, Align::Left, warm(d)); }
                let bars = if tiles == 2.0 { 40 } else { 16 };
                let step = (w - if tiles == 2.0 { 88.0 } else { 86.0 }) / bars as f32;
                for (i, h) in self.hist.iter().rev().take(bars).enumerate() {
                    let v = if n == 0 { h.0 } else { h.1 };
                    let t = (v * 40.0).clamp(2.0, 40.0);
                    c.fill(x + w - 12.0 - (i + 1) as f32 * step, 98.0 - t, step - 0.9, t, 1.0, [k[0], k[1], k[2], 0.9 - i as f32 * 0.016]);
                }
            }
            if tiles == 3.0 {
                let (x, one) = (X + 2.0 * (wide + 10.0), fans.len() == 1);
                c.fill(x, 48.0, wide, 58.0, 13.0, white(0.07));
                c.text(if fans.is_empty() { "GPU" } else { tr("Quạt", "Fans") }, x + 13.0, 53.0, 50.0, 18.0, 11.5, 600, Align::Left, white(0.6));
                if fans.is_empty() { if let Some(d) = gpu { c.text(&format!("{d}°C"), x + 13.0, 69.0, wide - 20.0, 30.0, 21.0, 700, Align::Left, warm(d)); } }
                else { c.text(if fans.iter().all(|f| f.1 == 0) { tr("đứng yên", "standing still") } else { tr("vòng/phút", "rpm") }, x + 50.0, 53.0, wide - 61.0, 18.0, 9.5, 500, Align::Right, white(0.42)); }
                for (n, (name, v)) in fans.iter().enumerate() {
                    let t = if *v < 1000 { v.to_string() } else { say!("{}.{:03}", "{},{:03}", v / 1000, v % 1000) };
                    if one { c.text(&t, x + 13.0, 69.0, wide - 20.0, 30.0, 21.0, 700, Align::Left, WHITE); continue; }
                    let x = x + 13.0 + n as f32 * (wide / 2.0 - 4.0);
                    c.text(&t, x, 69.0, 52.0, 19.0, 14.0, 700, Align::Left, WHITE);
                    c.text(&match gpu { Some(d) if name == "GPU" => format!("GPU {d}°"), _ => name.clone() }, x, 86.0, 52.0, 14.0, 9.5, 600, Align::Left, white(0.48));
                }
            }
            c.fill(X, 116.0, IN - 160.0, 34.0, 11.0, white(0.09));
            c.glyph("\u{E721}", X + 5.0, 116.0, 28.0, 34.0, 12.5, white(0.6));
            if self.query.is_empty() { c.text(tr("Gõ để tìm app", "Type to find an app"), X + 35.0, 116.0, 160.0, 33.0, 12.5, 400, Align::Left, white(0.45)); }
            else { c.text(&self.query, X + 35.0, 116.0, IN - 206.0, 33.0, 12.5, 500, Align::Left, WHITE); }
            c.fill(W - X - 150.0, 116.0, 150.0, 34.0, 11.0, white(0.09));
            c.fill(W - X - if self.background { 75.0 } else { 150.0 } + 3.0, 119.0, 69.0, 28.0, 8.5, white(0.22));
            for (n, t) in [tr("App", "Apps"), tr("Tất cả", "All")].iter().enumerate() { c.text(t, W - X - 150.0 + n as f32 * 75.0, 116.0, 75.0, 33.0, 12.0, 600, Align::Center, white(if self.background == (n == 1) { 1.0 } else { 0.6 })); }
            c.text(&say!("{} chương trình", "{} programs", self.order.len()), X + 2.0, 158.0, 200.0, 24.0, 11.0, 500, Align::Left, white(0.5));
            for (x, t, on, a) in [(W - X - 146.0, "CPU", !self.by_ram, Act::Sort(false)), (W - X - 74.0, "RAM", self.by_ram, Act::Sort(true))] {
                c.text(&if on { format!("{t} ▾") } else { t.to_string() }, x, 158.0, 68.0, 24.0, 11.0, 600, Align::Right, if on { [0.55, 0.77, 1.0, 1.0] } else { white(if self.over == Some(a) { 0.9 } else { 0.5 }) });
            }
            if self.order.is_empty() { c.text(if self.all.is_empty() { tr("Đang đọc…", "Reading…") } else { tr("Không tìm thấy", "Nothing found") }, X, LIST + 100.0, IN, 24.0, 13.0, 500, Align::Center, white(0.5)); }
            c.fill(X, FOOT - 7.0, IN, 0.8, 0.0, white(0.09));
            let Some(t) = self.chosen() else {
                let n = if self.note.is_empty() { tr("Bấm vào một app để đóng, tắt hẳn hoặc dọn RAM", "Click an app to close, end or clean it") } else { &self.note };
                return c.text(n, X, FOOT, IN, 36.0, 12.0, 500, Align::Center, white(if self.note.is_empty() { 0.5 } else { 0.85 }));
            };
            let w = IN / 4.0;
            for (n, (a, gl, t, ok)) in [(Act::Quit, "\u{E711}", tr("Đóng", "Close"), t.open), (Act::End, "\u{E74D}", if self.sure { tr("Tắt thật?", "Really?") } else { tr("Tắt hẳn", "End") }, t.may_end), (Act::Trim, "\u{EA99}", tr("Dọn RAM", "Clean"), t.may_end), (Act::Folder, "\u{E8B7}", tr("Thư mục", "Folder"), !t.path.is_empty())].into_iter().enumerate() {
                let x = X + n as f32 * w;
                let sure = a == Act::End && self.sure;
                c.fill(x + 2.0, FOOT, w - 4.0, 36.0, 11.0, if sure { [0.85, 0.27, 0.24, 1.0] } else { white(if self.over == Some(a) && ok { 0.2 } else { 0.09 }) });
                let k = if a == Act::End && !sure { [1.0, 0.6, 0.55, 1.0] } else { WHITE };
                let k = [k[0], k[1], k[2], if ok { 1.0 } else { 0.3 }];
                c.glyph(gl, x + 9.0, FOOT, 18.0, 36.0, 12.0, k);
                c.text(t, x + 30.0, FOOT, w - 32.0, 35.0, 11.5, 600, Align::Left, k);
            }
        });
    }
}

fn line(c: &Cv, l: &Line, h: f32, imgs: &HashMap<String, Rc<Image>>) {
    let w = IN + 12.0;
    if l.sel { c.fill(0.0, 1.0, w, h - 2.0, 10.0, [0.20, 0.52, 1.0, 0.30]); c.stroke(0.5, 1.5, w - 1.0, h - 3.0, 9.5, 1.0, [0.45, 0.68, 1.0, 0.6]); }
    else if l.over { c.fill(0.0, 1.0, w, h - 2.0, 10.0, white(0.08)); }
    if let Some(im) = imgs.get(&l.path) { c.image(im, 7.0, 7.5, 24.0, 24.0); } else { c.fill(7.0, 7.5, 24.0, 24.0, 7.0, white(0.10)); c.glyph("\u{E756}", 7.0, 7.5, 24.0, 24.0, 11.0, white(0.6)); }
    c.text(&l.title, 40.0, 2.0, 210.0, 19.0, 12.5, 500, Align::Left, white(0.95));
    c.text(&l.sub, 40.0, 19.0, 210.0, 16.0, 10.5, 400, Align::Left, white(0.48));
    // the busier, the warmer
    let f = (l.cpu as f32 / 300.0).clamp(0.0, 1.0);
    if l.cpu >= 10 { c.fill(w - 136.0, 8.0, 54.0, 23.0, 7.0, [1.0, 0.62 - 0.3 * f, 0.25, 0.22 + 0.5 * f]); }
    c.text(&if l.cpu == 0 { "0%".into() } else { format!("{:.1}%", l.cpu as f32 / 10.0) }, w - 142.0, 7.0, 54.0, 24.0, 12.0, 500, Align::Right, white(if l.cpu >= 10 { 1.0 } else { 0.55 }));
    c.text(&l.ram, w - 82.0, 5.0, 74.0, 20.0, 12.0, 500, Align::Right, white(0.9));
    c.fill(w - 68.0, 28.0, 60.0, 2.5, 1.2, white(0.10));
    c.fill(w - 68.0, 28.0, l.share as f32, 2.5, 1.2, [0.66, 0.52, 1.0, 0.95]);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(exe: &str, cpu: f32, mb: u64, open: bool, may_end: bool) -> Task { Task { exe: exe.into(), title: exe.into(), path: String::new(), bytes: mb << 20, cpu, count: 1, open, may_end } }
    #[test]
    fn lists_what_matters_in_order() {
        let all = [t("a", 0.2, 50, true, true), t("svchost", 3.0, 900, false, false), t("big", 0.0, 500, false, true), t("tiny", 0.0, 5, false, true), t("busy", 9.0, 10, false, true)];
        assert_eq!(pick(&all, false, true, ""), ["big", "a", "busy"]);
        assert_eq!(pick(&all, false, false, ""), ["busy", "big", "a"]);
        assert_eq!(pick(&all, true, true, "").len(), 5);
        assert_eq!(pick(&all, false, true, "TIN"), ["tiny"]);
    }
}
