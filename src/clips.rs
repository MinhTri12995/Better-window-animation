//! The clipboard card: recent copies, search, pins. A click pastes into the window you came from.
use crate::{lang::tr, say};
use crate::{card::{Card, M, W}, clip::{self, Body, Clip, Kind}, gfx::*};
use std::collections::HashMap;
use windows::{core::*, UI::Composition::*, Win32::Foundation::HWND};

pub const H: f32 = 474.0;
const X: f32 = 14.0;
const IN: f32 = W - 2.0 * X;
const LIST: f32 = 126.0;
const VIEW: f32 = 312.0;
const LINE: f32 = 62.0;
const BLUE: Rgba = [0.20, 0.52, 1.0, 1.0];
fn tabs() -> [(&'static str, f32); 4] { [(tr("Tất cả", "All"), 62.0), (tr("Đã ghim", "Pinned"), 72.0), (tr("Ảnh", "Images"), 62.0), (tr("Liên kết", "Links"), 70.0)] }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Tab(usize), Clear, Row(usize), Pin(usize), Drop(usize) }

pub struct Clips {
    pub card: Card, pub query: String, tab: usize, pub over: Option<Act>, pub sel: usize, pub dirty: bool,
    /// Asked once before everything without a pin goes.
    pub sure: bool,
    ids: Vec<u64>, rows: HashMap<u64, (u64, bool, SpriteVisual)>, moved: bool,
    list: ContainerVisual, light: SpriteVisual, tools: SpriteVisual, tool: Option<(usize, bool, Option<Act>)>, scroll: f32, to: f32, fresh: f32,
}

/// The first two lines worth showing; one long line is broken where it fits.
fn two(t: &str, fits: impl Fn(&str) -> bool) -> (String, String) {
    let mut l = t.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| l.chars().take(400).collect::<String>().replace('\t', " "));
    let a = l.next().unwrap_or_default();
    if let Some(b) = l.next() { return (a, b); }
    if fits(&a) { return (a, String::new()); }
    let c: Vec<char> = a.chars().collect();
    let (mut lo, mut hi) = (1, c.len());
    while lo < hi { let m = (lo + hi).div_ceil(2); if fits(&c[..m].iter().collect::<String>()) { lo = m; } else { hi = m - 1; } }
    let cut = c[..lo].iter().rposition(|x| *x == ' ').filter(|p| *p > lo / 2).map_or(lo, |p| p + 1);
    (c[..cut].iter().collect::<String>().trim_end().into(), c[cut..].iter().collect())
}

impl Clips {
    pub fn new(g: &Gfx, h: HWND, x: f32, all: &[Clip]) -> Result<Clips> {
        let card = Card::new(g, h, H, x)?;
        let c = &g.comp;
        let list = c.CreateContainerVisual()?;
        list.SetSize(v2(W, VIEW))?;
        list.SetOffset(v3(M, M + LIST))?;
        list.SetClip(&c.CreateInsetClip()?)?;
        let light = g.sprite(IN, LINE - 6.0, |c| { c.fill(0.0, 0.0, IN, LINE - 6.0, 13.0, [0.20, 0.52, 1.0, 0.26]); c.stroke(0.5, 0.5, IN - 1.0, LINE - 7.0, 12.5, 1.0, [0.45, 0.68, 1.0, 0.55]); })?;
        light.SetOpacity(0.0)?;
        let tools = c.CreateSpriteVisual()?;
        tools.SetSize(v2(66.0, 32.0))?;
        tools.SetOpacity(0.0)?;
        list.Children()?.InsertAtTop(&tools)?;
        card.body.Children()?.InsertAtTop(&list)?;
        let mut s = Clips { card, query: String::new(), tab: 0, over: None, sel: 0, dirty: true, sure: false, ids: vec![], rows: HashMap::new(), moved: true, list, light, tools, tool: None, scroll: 0.0, to: 0.0, fresh: 0.0 };
        s.list.Children()?.InsertAtBottom(&s.light)?;
        s.refresh(all, true);
        Ok(s)
    }

    pub fn refresh(&mut self, all: &[Clip], first: bool) {
        self.ids = clip::find(all, self.tab, &self.query);
        if first { (self.sel, self.to, self.scroll, self.fresh) = (0, 0.0, 0.0, 0.0); }
        self.sel = self.sel.min(self.ids.len().saturating_sub(1));
        self.to = self.to.min(self.max());
        self.sure = false;
        self.over = None;
        (self.dirty, self.moved) = (true, true);
    }
    pub fn id(&self, n: usize) -> Option<u64> { self.ids.get(n).copied() }
    fn max(&self) -> f32 { (self.ids.len() as f32 * LINE - VIEW).max(0.0) }
    pub fn tab(&mut self, n: usize, all: &[Clip]) { self.tab = n; self.refresh(all, true); }
    pub fn turn(&mut self, all: &[Clip]) { self.tab((self.tab + 1) % 4, all); }
    pub fn wheel(&mut self, d: f32) { self.to = (self.to - d * LINE * 1.5).clamp(0.0, self.max()); self.moved = true; }
    pub fn arrow(&mut self, d: i32) {
        self.sel = (self.sel as i32 + d).clamp(0, self.ids.len() as i32 - 1).max(0) as usize;
        let y = self.sel as f32 * LINE;
        self.to = self.to.clamp(y + LINE - VIEW, y).clamp(0.0, self.max());
        self.moved = true;
    }
    pub fn point(&mut self, a: Option<Act>) {
        if self.over == a { return; }
        let bar = |a: Option<Act>| matches!(a, Some(Act::Tab(_) | Act::Clear));
        if bar(a) || bar(self.over) { self.dirty = true; }
        if let Some(Act::Row(n) | Act::Pin(n) | Act::Drop(n)) = a { self.sel = n; }
        self.over = a;
        self.moved = true;
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Act> {
        let (x, y) = (x - M, y - M);
        if !(X..W - X).contains(&x) { return None; }
        if (10.0..42.0).contains(&y) && x > W - X - 96.0 { return Some(Act::Clear); }
        if (90.0..118.0).contains(&y) {
            let mut at = X;
            for (n, (_, w)) in tabs().iter().enumerate() { if (at..at + w).contains(&x) { return Some(Act::Tab(n)); } at += w + 6.0; }
        }
        if (LIST..LIST + VIEW).contains(&y) {
            let p = y - LIST + self.scroll;
            let (n, r) = ((p / LINE) as usize, p % LINE);
            if n >= self.ids.len() { return None; }
            if (8.0..48.0).contains(&r) { if x > W - X - 40.0 { return Some(Act::Drop(n)); } if x > W - X - 74.0 { return Some(Act::Pin(n)); } }
            return Some(Act::Row(n));
        }
        None
    }

    pub fn step(&mut self, g: &Gfx, dt: f32, all: &[Clip]) -> Option<bool> {
        let mut moving = self.card.slide(dt)?;
        if std::mem::take(&mut self.dirty) { self.draw(g, all); }
        if self.fresh < 1.0 { self.fresh = (self.fresh + dt / 0.38).min(1.0); self.moved = true; }
        if self.scroll != self.to { self.scroll = self.to + (self.scroll - self.to) * (-18.0 * dt).exp(); if (self.scroll - self.to).abs() < 0.2 { self.scroll = self.to; } self.moved = true; }
        // the visuals are only touched when something changed, or the message loop would never sleep
        if std::mem::take(&mut self.moved) { moving = true; if self.place(g, all).unwrap_or(false) { self.moved = true; } }
        Some(moving)
    }

    /// Puts the rows where they belong and draws two new ones at most. True while some are still missing.
    fn place(&mut self, g: &Gfx, all: &[Clip]) -> Result<bool> {
        let kids = self.list.Children()?;
        let (a, b) = ((self.scroll / LINE) as usize, ((self.scroll + VIEW) / LINE).ceil() as usize);
        let near = a.saturating_sub(3)..(b + 3).min(self.ids.len());
        let keep = &self.ids[near.clone()];
        self.rows.retain(|id, r| { let k = keep.contains(id); if !k { let _ = kids.Remove(&r.2); } k });
        let (mut left, mut more) = (2, false);
        for n in near {
            let id = self.ids[n];
            let Some(c) = all.iter().find(|c| c.id == id) else { continue };
            if self.rows.get(&id).is_none_or(|r| r.0 != c.at || r.1 != c.pinned) {
                if left == 0 { more = true; continue; }
                left -= 1;
                let v = row(g, c)?;
                kids.InsertBelow(&v, &self.tools)?;
                if let Some(o) = self.rows.insert(id, (c.at, c.pinned, v)) { let _ = kids.Remove(&o.2); }
            }
            let q = ((self.fresh * 1.6 - n.saturating_sub(a).min(6) as f32 * 0.1).clamp(0.0, 1.0) - 1.0).powi(3) + 1.0;
            let v = &self.rows[&id].2;
            v.SetOffset(v3(X, n as f32 * LINE - self.scroll + 3.0 + 22.0 * (1.0 - q)))?;
            v.SetOpacity(q)?;
        }
        let y = self.sel as f32 * LINE - self.scroll + 3.0;
        self.light.SetOffset(v3(X, y))?;
        self.light.SetOpacity(if self.ids.is_empty() { 0.0 } else { self.fresh })?;
        let tool = match self.over { Some(Act::Row(n) | Act::Pin(n) | Act::Drop(n)) => self.id(n).and_then(|i| all.iter().find(|c| c.id == i)).map(|c| (n, c.pinned, self.over.filter(|a| !matches!(a, Act::Row(_))))), _ => None };
        if let Some((n, pinned, hot)) = tool {
            if self.tool != tool {
                g.paint(&self.tools, 66.0, 32.0, 1.0, |c| {
                    c.fill(0.0, 0.0, 66.0, 32.0, 10.0, [0.17, 0.18, 0.23, 0.97]);
                    for (x, gl, on, k) in [(1.0, if pinned { "\u{E77A}" } else { "\u{E718}" }, matches!(hot, Some(Act::Pin(_))), WHITE), (33.0, "\u{E74D}", matches!(hot, Some(Act::Drop(_))), [1.0, 0.55, 0.5, 1.0])] {
                        if on { c.fill(x + 1.0, 2.0, 30.0, 28.0, 8.0, white(0.16)); }
                        c.glyph(gl, x, 0.0, 32.0, 32.0, 13.0, k);
                    }
                })?;
            }
            self.tools.SetOffset(v3(W - X - 72.0, n as f32 * LINE - self.scroll + 15.0))?;
        }
        self.tools.SetOpacity(tool.is_some() as u8 as f32)?;
        self.tool = tool;
        Ok(more)
    }

    fn draw(&self, g: &Gfx, all: &[Clip]) {
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            c.text("Clipboard", X + 4.0, 10.0, 160.0, 30.0, 17.0, 700, Align::Left, WHITE);
            let any = all.iter().any(|c| !c.pinned);
            if any {
                if self.over == Some(Act::Clear) || self.sure { c.fill(W - X - 96.0, 12.0, 96.0, 27.0, 9.0, if self.sure { [0.85, 0.27, 0.24, 1.0] } else { white(0.12) }); }
                c.text(if self.sure { tr("Xoá thật?", "Really?") } else { tr("Xoá tất cả", "Clear all") }, W - X - 96.0, 12.0, 96.0, 26.0, 11.5, 600, Align::Center, white(if self.sure { 1.0 } else { 0.7 }));
            }
            c.fill(X, 48.0, IN, 34.0, 11.0, white(0.10));
            c.stroke(X + 0.5, 48.5, IN - 1.0, 33.0, 10.5, 1.0, white(if self.query.is_empty() { 0.07 } else { 0.25 }));
            c.glyph("\u{E721}", X + 6.0, 48.0, 28.0, 34.0, 13.0, white(0.6));
            if self.query.is_empty() { c.text(tr("Gõ để tìm", "Type to search"), X + 38.0, 48.0, IN - 50.0, 33.0, 13.0, 400, Align::Left, white(0.45)); }
            else {
                c.text(&self.query, X + 38.0, 48.0, IN - 54.0, 33.0, 13.0, 500, Align::Left, WHITE);
                c.fill(X + 39.0 + g.measure(&self.query, 13.0, 500).min(IN - 56.0), 57.0, 1.5, 16.0, 0.7, [0.45, 0.68, 1.0, 1.0]);
            }
            let mut x = X;
            for (n, (t, w)) in tabs().iter().enumerate() {
                let on = self.tab == n;
                c.fill(x, 91.0, *w, 26.0, 13.0, if on { BLUE } else { white(if self.over == Some(Act::Tab(n)) { 0.17 } else { 0.08 }) });
                c.text(t, x, 91.0, *w, 25.0, 11.5, 600, Align::Center, white(if on { 1.0 } else { 0.75 }));
                x += w + 6.0;
            }
            if self.ids.is_empty() {
                let (a, b) = if !self.query.is_empty() { (tr("Không tìm thấy", "Nothing found"), tr("Thử từ khác, không cần gõ dấu", "Try another word")) } else { match self.tab {
                    1 => (tr("Chưa ghim gì", "Nothing pinned"), tr("Rê chuột vào một mục rồi bấm ghim", "Point at an item, then click the pin")), 2 => (tr("Chưa có ảnh", "No images yet"), tr("Ảnh chụp màn hình và ảnh đã chép nằm ở đây", "Screenshots and copied images show up here")),
                    3 => (tr("Chưa có liên kết", "No links yet"), tr("Link bạn chép sẽ nằm ở đây", "Links you copy show up here")), _ => (tr("Chưa có gì", "Nothing here yet"), tr("Chép chữ, ảnh hoặc tệp, nó sẽ hiện ở đây", "Copy text, an image or a file and it shows up here")) } };
                c.glyph("\u{F0E3}", 0.0, 210.0, W, 50.0, 34.0, white(0.25));
                c.text(a, 0.0, 264.0, W, 22.0, 13.5, 600, Align::Center, white(0.8));
                c.text(b, 0.0, 286.0, W, 20.0, 11.5, 400, Align::Center, white(0.5));
            }
            c.text(tr("Enter dán  ·  Tab đổi nhóm  ·  Del xoá  ·  Esc đóng", "Enter paste  ·  Tab switch  ·  Del remove  ·  Esc close"), 0.0, H - 32.0, W, 22.0, 10.5, 400, Align::Center, white(0.42));
        });
    }
}

fn row(g: &Gfx, k: &Clip) -> Result<SpriteVisual> {
    let h = LINE - 6.0;
    let kind = k.body.kind();
    let room = IN - 62.0;
    let (a, b) = match &*k.body {
        Body::Image { w, h, .. } => (tr("Ảnh", "Image").to_string(), format!("{w} × {h}")),
        Body::Files(f) => (k.body.words(), if f.len() > 1 { say!("{} tệp", "{} files", f.len()) } else { String::new() }),
        Body::Text(t) => two(t, |t| g.measure(t, 12.5, 500) <= room),
    };
    let what = match kind { Kind::Text => tr("Chữ", "Text"), Kind::Link => tr("Liên kết", "Link"), Kind::Color(_) => tr("Màu", "Colour"), Kind::Files => tr("Tệp", "Files"), Kind::Image => tr("Ảnh", "Image") };
    let sub = format!("{}{what} · {}", if k.pinned { tr("Đã ghim · ", "Pinned · ") } else { "" }, clip::ago(clip::now().saturating_sub(k.at)));
    g.sprite(IN, h, |c| {
        c.fill(0.0, 0.0, IN, h, 13.0, white(0.055));
        match (&*k.body, kind) {
            (Body::Image { thumb, .. }, _) => cover(c, thumb, 7.0, 7.0, 42.0, 42.0),
            (_, Kind::Color(v)) => { let p = v.map(|x| x as f32 / 255.0); c.fill(10.0, 10.0, 36.0, 36.0, 11.0, [p[0], p[1], p[2], 1.0]); c.stroke(10.5, 10.5, 35.0, 35.0, 10.5, 1.0, white(0.25)); }
            _ => {
                c.fill(10.0, 10.0, 36.0, 36.0, 11.0, match kind { Kind::Link => [0.20, 0.52, 1.0, 0.9], Kind::Files => [0.95, 0.68, 0.22, 0.9], _ => white(0.13) });
                c.glyph(match kind { Kind::Link => "\u{E71B}", Kind::Files => "\u{E8B7}", _ => "\u{E8D2}" }, 10.0, 10.0, 36.0, 36.0, 15.0, WHITE);
            }
        }
        let lift = if b.is_empty() { 7.0 } else { 0.0 };
        c.text(&a, 56.0, 4.0 + lift, room, 17.0, 12.5, 500, Align::Left, white(0.96));
        if !b.is_empty() { c.text(&b, 56.0, 20.0, room, 16.0, 12.0, 400, Align::Left, white(0.72)); }
        c.text(&sub, 56.0, 36.0 - lift, room, 15.0, 10.5, 400, Align::Left, if k.pinned { [0.55, 0.77, 1.0, 1.0] } else { white(0.45) });
    })
}

/// Fills the square with the middle of the picture.
fn cover(c: &Cv, im: &Image, x: f32, y: f32, w: f32, h: f32) {
    let k = (w / im.w as f32).max(h / im.h as f32);
    let (sw, sh) = (((w / k) as usize).clamp(1, im.w as usize), ((h / k) as usize).clamp(1, im.h as usize));
    let (dx, dy) = ((im.w as usize - sw) / 2, (im.h as usize - sh) / 2);
    let mut px = Vec::with_capacity(sw * sh * 4);
    for r in 0..sh { let a = ((r + dy) * im.w as usize + dx) * 4; px.extend_from_slice(&im.px[a..a + sw * 4]); }
    c.round_image(&Image { w: sw as u32, h: sh as u32, px }, x, y, w, h, 10.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_take_two_lines() {
        let fits = |t: &str| t.chars().count() <= 10;
        assert_eq!(two("\n  một\n\n hai \nba", fits), ("một".into(), "hai".into()));
        assert_eq!(two("ngắn", fits), ("ngắn".into(), String::new()));
        assert_eq!(two("xin chào các bạn", fits), ("xin chào".into(), "các bạn".into()));
        assert_eq!(two("abcdefghijklmn", fits), ("abcdefghij".into(), "klmn".into()));
        assert_eq!(two("", fits), (String::new(), String::new()));
    }
}
