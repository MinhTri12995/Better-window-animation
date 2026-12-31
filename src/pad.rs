//! Launchpad: every app on a frosted full screen, with search as you type. In order of use, in groups, or by name.
use crate::{ai::Groups, ask::{Pic, Reply}, help::{self, Act, Help, State}, lang::tr};
use crate::{gfx::*, sys::{fold, App}};
use std::{collections::HashMap, rc::Rc};
use windows::{core::*, Foundation::TimeSpan, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::Foundation::HWND};

const CELL_W: f32 = 132.0;
const CELL_H: f32 = 122.0;
const ICON: f32 = 64.0;
const TOP: f32 = 124.0;
const HEAD: f32 = 46.0;
const TAB: f32 = 82.0;
const GAP: f32 = 4.0;

/// How the apps are laid out: the order chosen, how much each one is used, and the groups.
#[derive(Clone, Default)]
pub struct Plan { pub order: u8, pub ranks: Vec<f32>, pub groups: Groups }

type Section = (String, Vec<usize>);

struct Cell { app: App, key: String, v: ContainerVisual, label: SpriteVisual, icon: SpriteVisual, loaded: bool }

pub struct Pad {
    pub h: HWND, _t: DesktopWindowTarget, root: ContainerVisual, fades: Vec<Visual>, body: ContainerVisual, grid: ContainerVisual, mark: SpriteVisual, field: CompositionDrawingSurface,
    cells: Vec<Cell>, pub query: String, found: Vec<usize>, at: Vec<(f32, f32)>, high: f32, heads: ContainerVisual, tabs: CompositionDrawingSurface, remark: SpriteVisual, plan: Plan, over: Option<usize>, plays: Option<bool>, glide: ImplicitAnimationCollection, sel: usize, cols: usize, w: f32, hgt: f32,
    t: f32, pub closing: bool, scroll: f32, to: f32, pub help: Option<Help>,
}

pub fn icon_px(s: f32) -> i32 { (ICON * s).ceil() as i32 }

/// Matches at the start of a word come first; among equals the one used more.
pub fn search(names: &[String], q: &str, ranks: &[f32]) -> Vec<usize> {
    let q = fold(q.trim());
    if q.is_empty() { return (0..names.len()).collect(); }
    let mut v: Vec<(u8, usize)> = names.iter().enumerate().filter_map(|(i, n)| {
        let r = if n.starts_with(&q) { 0 } else if n.contains(&format!(" {q}")) { 1 } else if n.contains(&q) { 2 } else { return None };
        Some((r, i))
    }).collect();
    let rank = |i: usize| ranks.get(i).copied().unwrap_or(0.0);
    v.sort_by(|a, b| a.0.cmp(&b.0).then(rank(b.1).total_cmp(&rank(a.1))).then(a.1.cmp(&b.1)));
    v.into_iter().map(|x| x.1).collect()
}

/// The apps in sections, each with its title. `keys` come sorted by name; `row` is how many fit side by side.
pub fn sections(keys: &[String], p: &Plan, row: usize) -> Vec<Section> {
    let rank = |i: &usize| p.ranks.get(*i).copied().unwrap_or(0.0);
    let sorted = |mut v: Vec<usize>| { v.sort_by(|a, b| rank(b).total_cmp(&rank(a)).then(a.cmp(b))); v };
    let all: Vec<usize> = (0..keys.len()).collect();
    if p.order == 1 && !p.groups.names.is_empty() {
        let mut v: Vec<Section> = p.groups.names.iter().map(|n| (n.clone(), vec![])).collect();
        let mut rest = vec![];
        for i in all { match p.groups.of.get(&keys[i]).and_then(|g| v.get_mut(*g)) { Some(s) => s.1.push(i), None => rest.push(i) } }
        if !rest.is_empty() { v.push((tr("Chưa chia nhóm", "Not sorted yet").into(), rest)); }
        return v.into_iter().filter(|s| !s.1.is_empty()).map(|s| (s.0, sorted(s.1))).collect();
    }
    let often = sorted(all.iter().copied().filter(|i| rank(i) > 0.0).collect());
    if p.order == 2 || often.len() < 3 { return vec![(String::new(), if p.order == 2 { all } else { sorted(all) })]; }
    let often: Vec<usize> = often.into_iter().take(row * 2).collect();
    let rest = sorted(all.into_iter().filter(|i| !often.contains(i)).collect());
    let mut v = vec![(tr("Hay dùng lúc này", "Used most around now").into(), often)];
    if !rest.is_empty() { v.push((tr("Các app khác", "Other apps").into(), rest)); }
    v
}

/// The end of a text that is too long: that is where one types.
fn tail(t: &str, most: f32, wide: impl Fn(&str) -> f32) -> String {
    let mut r = t;
    while wide(r) > most { let mut c = r.chars(); c.next(); r = c.as_str(); }
    r.into()
}

fn tab_names() -> [&'static str; 3] { [tr("Hay dùng", "Most used"), tr("Nhóm AI", "AI groups"), tr("A đến Z", "A to Z")] }

impl Pad {
    pub fn new(g: &Gfx, h: HWND, w: f32, hgt: f32, apps: &[App], imgs: &HashMap<String, Rc<Image>>, plan: Plan, help: Option<bool>) -> Result<Pad> {
        let (t, root) = g.target(h)?;
        let c = &g.comp;
        let body = c.CreateContainerVisual()?;
        let (glass, _) = g.glass(w, hgt, 0.0)?;
        // it fills the screen, there is nothing to cut off
        glass.SetClip(None)?;
        let tint = c.CreateSpriteVisual()?;
        tint.SetSize(v2(w, hgt))?;
        tint.SetBrush(&c.CreateColorBrushWithColor(windows::UI::Color { A: 105, R: 10, G: 10, B: 18 })?)?;
        root.Children()?.InsertAtTop(&glass)?;
        root.Children()?.InsertAtTop(&tint)?;
        root.Children()?.InsertAtTop(&body)?;
        root.SetOpacity(0.0)?;
        let view = c.CreateContainerVisual()?;
        view.SetSize(v2(w, hgt - TOP))?;
        view.SetOffset(v3(0.0, TOP))?;
        view.SetClip(&c.CreateRectangleClipWithSides(0.0, 0.0, w, hgt - TOP)?)?;
        let grid = c.CreateContainerVisual()?;
        view.Children()?.InsertAtTop(&grid)?;
        let mark = g.sprite(CELL_W - 8.0, CELL_H - 6.0, |c| c.fill(0.0, 0.0, CELL_W - 8.0, CELL_H - 6.0, 16.0, white(0.13)))?;
        grid.Children()?.InsertAtTop(&mark)?;
        let heads = c.CreateContainerVisual()?;
        grid.Children()?.InsertAtTop(&heads)?;
        let help = match help { Some(paste) => Some(Help::new(g, paste)?), None => None };
        if let Some(a) = &help {
            let x = ((w - help::W) / 2.0).round();
            a.v.SetOffset(v3(x, GAP))?;
            a.spark.SetOffset(v3(x + 14.0, GAP + 14.0))?;
            grid.Children()?.InsertAtTop(&a.v)?;
            grid.Children()?.InsertAtTop(&a.spark)?;
        }
        // whatever gets a new place glides there; the compositor does it by itself
        let k = c.CreateVector3KeyFrameAnimation()?;
        k.InsertExpressionKeyFrameWithEasingFunction(1.0, h!("this.FinalValue"), &c.CreateCubicBezierEasingFunction(v2(0.2, 0.9), v2(0.25, 1.0))?)?;
        k.SetDuration(TimeSpan { duration: 3_400_000 })?;
        k.SetTarget(h!("Offset"))?;
        let glide = c.CreateImplicitAnimationCollection()?;
        glide.Insert(h!("Offset"), &k)?;
        let tabs = g.surface(3.0 * TAB, 38.0, 1.0, |_| {})?;
        let tv = c.CreateSpriteVisual()?;
        tv.SetSize(v2(3.0 * TAB, 38.0))?;
        tv.SetOffset(v3((w / 2.0).round() + 44.0, 52.0))?;
        tv.SetBrush(&c.CreateSurfaceBrushWithSurface(&tabs)?)?;
        body.Children()?.InsertAtTop(&tv)?;
        let remark = c.CreateSpriteVisual()?;
        remark.SetOffset(v3(((w - 900.0) / 2.0).round(), 96.0))?;
        body.Children()?.InsertAtTop(&remark)?;
        let field = g.surface(320.0, 38.0, 1.0, |_| {})?;
        let fv = c.CreateSpriteVisual()?;
        fv.SetSize(v2(320.0, 38.0))?;
        fv.SetOffset(v3((w / 2.0).round() - 290.0, 52.0))?;
        fv.SetBrush(&c.CreateSurfaceBrushWithSurface(&field)?)?;
        body.Children()?.InsertAtTop(&view)?;
        body.Children()?.InsertAtTop(&fv)?;
        body.SetCenterPoint(v3(w / 2.0, hgt / 2.0))?;
 let mut fades: Vec<Visual> = vec![glass.cast()?, tint.cast()?, tv.cast()?, fv.cast()?, remark.cast()?, mark.cast()?];
        if let Some(a) = &help { fades.push(a.v.cast()?); fades.push(a.spark.cast()?); }
        let mut p = Pad { h, _t: t, root, fades, body, grid, mark, field, cells: vec![], query: String::new(), found: vec![], at: vec![], high: 0.0, heads, tabs, remark, plan, over: None, plays: None, glide, sel: 0, cols: ((w * 0.86 / CELL_W) as usize).clamp(3, 9), w, hgt, t: 0.0, closing: false, scroll: 0.0, to: 0.0, help };
        for a in apps {
            let v = c.CreateContainerVisual()?;
            let label = g.sprite(CELL_W - 12.0, 20.0, |c| c.text(&a.name, 0.0, 0.0, CELL_W - 12.0, 19.0, 12.5, 500, Align::Center, white(0.96)))?;
            label.SetOffset(v3(6.0, 14.0 + ICON + 10.0))?;
            let icon = c.CreateSpriteVisual()?;
            icon.SetOffset(v3((CELL_W - ICON) / 2.0, 14.0))?;
            v.Children()?.InsertAtTop(&label)?;
            v.Children()?.InsertAtTop(&icon)?;
            p.grid.Children()?.InsertAtTop(&v)?;
            p.cells.push(Cell { app: a.clone(), key: fold(&a.name), v, label, icon, loaded: false });
        }
        for (l, im) in imgs { p.set_icon(g, l, im); }
        p.filter(g);
        // from now on, not while everything finds its first place
        for c in &p.cells { c.v.SetImplicitAnimations(&p.glide)?; }
        p.mark.SetImplicitAnimations(&p.glide)?;
        Ok(p)
    }

    pub fn set_icon(&mut self, g: &Gfx, launch: &str, im: &Image) {
        for c in self.cells.iter_mut().filter(|c| !c.loaded && c.app.launch == launch) {
            c.loaded = true;
            let _ = g.paint(&c.icon, ICON, ICON, 1.0, |k| k.image(im, 0.0, 0.0, ICON, ICON));
        }
    }

    pub fn filter(&mut self, g: &Gfx) {
        let l = if self.query.trim().is_empty() {
            let keys: Vec<String> = self.cells.iter().map(|c| c.app.key.clone()).collect();
            sections(&keys, &self.plan, self.cols)
        } else {
            let names: Vec<String> = self.cells.iter().map(|c| c.key.clone()).collect();
            vec![(String::new(), search(&names, &self.query, &self.plan.ranks))]
        };
        // what the assistant found stands first, the rest below it
        let told: Vec<usize> = self.help.iter().flat_map(|a| a.apps()).filter_map(|k| self.cells.iter().position(|c| c.app.key == *k)).collect();
        // these stand right under the card, not at the far edge
        let cols = if told.is_empty() { self.cols } else { self.cols.min(5) };
        let l = if told.is_empty() { l } else {
            let rest: Vec<usize> = if self.query.trim().is_empty() { vec![] } else { l.into_iter().flat_map(|s| s.1).filter(|i| !told.contains(i)).collect() };
            let mut l = vec![(tr("Trợ lý tìm thấy", "Found by the assistant").to_string(), told)];
            if !rest.is_empty() { l.push((tr("Trùng tên", "By name").into(), rest)); }
            l
        };
        self.sel = 0;
        (self.to, self.scroll) = (0.0, 0.0);
        let _ = self.grid.SetOffset(v3(0.0, 0.0));
        (self.found, self.at, self.high) = (vec![], vec![], 0.0);
        if let Some(a) = &mut self.help { a.draw(g, &self.query); self.high = GAP + a.h + 8.0; }
        let _ = self.heads.Children().and_then(|c| c.RemoveAll());
        let (x0, wide) = (((self.w - cols as f32 * CELL_W) / 2.0).round(), cols as f32 * CELL_W);
        for (title, apps) in &l {
            if !title.is_empty() {
                let head = g.sprite(wide, HEAD, |c| {
                    let t = g.measure(title, 15.0, 600);
                    c.text(title, 14.0, 12.0, wide - 90.0, 22.0, 15.0, 600, Align::Left, white(0.92));
                    c.text(&apps.len().to_string(), 22.0 + t, 13.0, 50.0, 22.0, 12.0, 500, Align::Left, white(0.42));
                    c.fill(56.0 + t, 24.0, (wide - 70.0 - t).max(0.0), 0.8, 0.0, white(0.13));
                });
                if let Ok(h) = head { let _ = h.SetOffset(v3(x0, self.high)); let _ = self.heads.Children().and_then(|c| c.InsertAtTop(&h)); }
                self.high += HEAD;
            }
            for (n, &i) in apps.iter().enumerate() {
                self.found.push(i);
                self.at.push((x0 + (n % cols) as f32 * CELL_W, self.high + (n / cols) as f32 * CELL_H));
            }
            self.high += apps.len().div_ceil(cols) as f32 * CELL_H;
        }
        let mut seen = vec![false; self.cells.len()];
        for (&i, &(x, y)) in self.found.iter().zip(&self.at) {
            seen[i] = true;
            let _ = self.cells[i].v.SetOffset(v3(x, y));
            let _ = self.cells[i].v.SetIsVisible(true);
        }
        for (c, s) in self.cells.iter().zip(seen) { if !s { let _ = c.v.SetIsVisible(false); } }
        self.draw_tabs(g);
        let _ = g.redraw(&self.field, g.s, |c| {
            c.fill(0.5, 0.5, 319.0, 37.0, 11.0, white(0.13));
            c.stroke(0.5, 0.5, 319.0, 37.0, 11.0, 1.0, white(0.18));
            c.glyph("\u{E721}", 12.0, 0.0, 18.0, 37.0, 14.0, white(0.7));
            if self.query.is_empty() { c.text(if self.help.is_some() { tr("Tìm app hoặc hỏi trợ lý", "Search apps or ask") } else { tr("Tìm ứng dụng", "Search apps") }, 40.0, 0.0, 260.0, 37.0, 14.0, 400, Align::Left, white(0.5)); }
            else { c.text(&tail(&format!("{}|", self.query), 262.0, |t| g.measure(t, 14.0, 500)), 40.0, 0.0, 266.0, 37.0, 14.0, 500, Align::Left, WHITE); }
        });
        self.select(0);
    }

    fn draw_tabs(&self, g: &Gfx) {
        let _ = g.redraw(&self.tabs, g.s, |c| {
            c.fill(0.5, 0.5, 3.0 * TAB - 1.0, 37.0, 11.0, white(0.10));
            for (n, t) in tab_names().iter().enumerate() {
                let (x, on) = (n as f32 * TAB, n == self.plan.order as usize);
                if on || self.over == Some(n) { c.fill(x + 3.0, 3.5, TAB - 6.0, 31.0, 9.0, white(if on { 0.24 } else { 0.09 })); }
                c.text(t, x, 0.0, TAB, 37.0, 12.5, 600, Align::Center, white(if on { 1.0 } else { 0.72 }));
            }
        });
        let note = if self.plan.order != 1 || !self.query.is_empty() { "" } else if self.plan.groups.names.is_empty() { tr("Chưa có nhóm. Vào Cài đặt, mục Sắp xếp app, để nhờ AI chia giúp", "No groups yet. Ask the AI under Settings, Sorting apps") } else { &self.plan.groups.note };
        let _ = self.remark.SetIsVisible(!note.is_empty());
        if !note.is_empty() { let _ = g.paint(&self.remark, 900.0, 22.0, 1.0, |c| c.text(note, 0.0, 0.0, 900.0, 21.0, 12.5, 400, Align::Center, white(0.62))); }
    }
    pub fn plan(&self) -> &Plan { &self.plan }
    pub fn order(&mut self, g: &Gfx, n: u8) { if n != self.plan.order { self.plan.order = n; self.query.clear(); self.filter(g); } }
    pub fn groups(&mut self, g: &Gfx, l: Groups) { self.plan.groups = l; self.filter(g); }
    /// Which way of sorting lies under the cursor.
    pub fn tab(&self, x: f32, y: f32) -> Option<usize> {
        let n = (x - (self.w / 2.0).round() - 44.0) / TAB;
        ((52.0..90.0).contains(&y) && (0.0..3.0).contains(&n)).then_some(n as usize)
    }

    fn left(&self) -> f32 { ((self.w - self.cols as f32 * CELL_W) / 2.0).round() }
    fn pos(&self, n: usize) -> (f32, f32) { self.at.get(n).copied().unwrap_or((self.left(), 0.0)) }
    fn max_scroll(&self) -> f32 { (self.high - (self.hgt - TOP) + 30.0).max(0.0) }
    fn select(&mut self, n: usize) {
        self.sel = n;
        let _ = self.mark.SetIsVisible(n < self.found.len());
        let (x, y) = self.pos(n);
        let _ = self.mark.SetOffset(v3(x + 4.0, y + 2.0));
    }
    pub fn wheel(&mut self, d: f32) { self.to = (self.to - d * CELL_H).clamp(0.0, self.max_scroll()); }
    pub fn arrow(&mut self, dx: i32, dy: i32) {
        if self.found.is_empty() { return; }
        let n = step_to(&self.at, self.sel, dx, dy);
        self.select(n);
        let y = self.pos(n).1;
        let view = self.hgt - TOP - 20.0;
        self.to = self.to.clamp((y + CELL_H - view).max(0.0), y.max(0.0)).min(self.max_scroll());
    }
    // ---- the assistant ----
    /// Something new was typed or a picture came: old answers no longer fit.
    pub fn typed(&mut self, g: &Gfx) { if let Some(a) = &mut self.help { a.reset(); } self.filter(g); }
    pub fn picture(&mut self, g: &Gfx, p: Option<Pic>) {
        let Some(a) = &mut self.help else { return };
        a.reset();
        if p.is_none() { a.state = State::Bad(tr("Trong clipboard không có ảnh đọc được", "The clipboard holds no readable picture").into(), false); }
        a.pic = p;
        self.filter(g);
    }
    pub fn told(&mut self, g: &Gfx, no: u32, r: std::result::Result<Reply, String>) { if self.help.as_mut().is_some_and(|a| a.take(no, r)) { self.filter(g); } }
    /// Enter means the question, not the app that is marked.
    pub fn asks(&self) -> bool { self.help.as_ref().is_some_and(|a| a.apps().is_empty() && !matches!(a.state, State::Said(_)) && (a.pic.is_some() || self.query.trim_end().ends_with('?'))) }
    fn in_card(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let a = self.help.as_ref()?;
        let (x, y) = (x - ((self.w - help::W) / 2.0).round(), y - TOP + self.scroll - GAP);
        (y + GAP >= self.scroll && (0.0..help::W).contains(&x) && (0.0..a.h).contains(&y)).then_some((x, y))
    }
    /// The search field and the card are no empty space: a click there closes nothing.
    pub fn solid(&self, x: f32, y: f32) -> bool { ((self.w / 2.0).round() - 290.0..(self.w / 2.0).round() + 30.0).contains(&x) && (52.0..90.0).contains(&y) || self.in_card(x, y).is_some() }
    pub fn act(&self, x: f32, y: f32) -> Option<Act> { let (x, y) = self.in_card(x, y)?; self.help.as_ref()?.act(x, y) }

    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        if y < TOP { return None; }
        let y = y - TOP + self.scroll;
        self.at.iter().position(|c| (c.0..c.0 + CELL_W).contains(&x) && (c.1..c.1 + CELL_H).contains(&y))
    }
    pub fn hover(&mut self, g: &Gfx, x: f32, y: f32) {
        let t = self.tab(x, y);
        if t != self.over { self.over = t; self.draw_tabs(g); }
        let (cx, cy) = self.in_card(x, y).unwrap_or((-1.0, -1.0));
        if let Some(a) = &mut self.help { if a.hover(cx, cy) { a.draw(g, &self.query); } }
        if let Some(n) = self.at(x, y) { if n != self.sel { self.select(n); } }
    }
    pub fn app(&self, n: usize) -> Option<App> { self.found.get(n).map(|&i| self.cells[i].app.clone()) }
    fn play(&self, to: f32) -> Result<()> {
        let mut t = self.t;
        let [k, a] = crate::motion::ahead([1.10 - 0.10 * t, t], |dt| { t = near(t, to, dt); ([1.10 - 0.10 * t, t], t != to) });
        let v: Visual = self.body.cast()?;
        Gfx::play(&v, "Scale.X", &k)?;
        Gfx::play(&v, "Scale.Y", &k)?;
        // each piece fades by itself: fading the whole would have the graphics chip draw a second full screen for every picture
        let mut all = self.fades.clone();
        for v in self.heads.Children()? { all.push(v); }
        for (&i, at) in self.found.iter().zip(&self.at) {
            let y = at.1 - self.scroll;
            if y > -CELL_H && y < self.hgt - TOP { all.push(self.cells[i].label.cast()?); all.push(self.cells[i].icon.cast()?); }
        }
        for v in &all { Gfx::play(v, "Opacity", &a)?; }
        self.root.SetOpacity(1.0)
    }
    pub fn chosen(&self) -> Option<App> { self.app(self.sel) }

    /// None once it has closed.
    pub fn step(&mut self, dt: f32) -> Option<bool> {
        let to = if self.closing { 0.0 } else { 1.0 };
        let mut moving = false;
        if self.t != to {
            if self.plays != Some(self.closing) { self.plays = Some(self.closing); let _ = self.play(to); }
            self.t = near(self.t, to, dt);
            moving = true;
        } else if self.closing { return None; }
        if self.scroll != self.to {
            self.scroll = self.to + (self.scroll - self.to) * (-15.0 * dt).exp();
            if (self.scroll - self.to).abs() < 0.3 { self.scroll = self.to; }
            let _ = self.grid.SetOffset(v3(0.0, -self.scroll));
            moving = true;
        }
        Some(moving)
    }
}

fn near(t: f32, to: f32, dt: f32) -> f32 { let t = to + (t - to) * (-13.0 * dt).exp(); if (t - to).abs() < 0.004 { to } else { t } }

/// From one app to the next; up and down go to the nearest row, also into another section.
fn step_to(at: &[(f32, f32)], n: usize, dx: i32, dy: i32) -> usize {
    if at.is_empty() { return 0; }
    if dy == 0 { return (n as i32 + dx).clamp(0, at.len() as i32 - 1) as usize; }
    let me = at[n.min(at.len() - 1)];
    let far = |c: &(f32, f32)| (c.1 - me.1) * dy as f32;
    let Some(row) = at.iter().filter(|c| far(c) > 1.0).min_by(|a, b| far(a).total_cmp(&far(b))).map(|c| c.1) else { return n };
    (0..at.len()).filter(|&i| at[i].1 == row).min_by(|&a, &b| (at[a].0 - me.0).abs().total_cmp(&(at[b].0 - me.0).abs())).unwrap_or(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_ranks_starts_first() {
        let n: Vec<String> = ["google chrome", "visual studio code", "chrome remote desktop", "synchromesh", "cai dat"].map(String::from).to_vec();
        assert_eq!(search(&n, "Chrom", &[]), vec![2, 0, 3]);
        assert_eq!(search(&n, "cài", &[]), vec![4]);
        assert_eq!(search(&n, " ", &[]).len(), 5);
        assert_eq!(search(&n, "c", &[0.0, 0.0, 0.0, 0.0, 9.0])[0], 4);
    }
    #[test]
    fn every_app_has_one_place_whatever_the_order() {
        let keys: Vec<String> = (0..30).map(|n| format!("k{n}")).collect();
        let mut p = Plan { ranks: vec![0.0; 30], ..Default::default() };
        for i in [3, 7, 9, 20] { p.ranks[i] = i as f32; }
        p.groups.names = vec!["A".into(), "Empty".into(), "B".into()];
        for (k, g) in [("k7", 0), ("k9", 0), ("k1", 2), ("gone", 1)] { p.groups.of.insert(k.into(), g); }
        for order in 0..3 {
            p.order = order;
            let l = sections(&keys, &p, 8);
            let mut all: Vec<usize> = l.iter().flat_map(|s| s.1.clone()).collect();
            all.sort();
            assert_eq!(all, (0..30).collect::<Vec<_>>(), "{order}");
            assert!(l.iter().all(|s| !s.1.is_empty()));
        }
        p.order = 0;
        assert_eq!(sections(&keys, &p, 8)[0].1, vec![20, 9, 7, 3]);
        p.order = 1;
        assert_eq!(sections(&keys, &p, 8)[0].1, vec![9, 7]);
    }
    #[test]
    fn arrows_cross_sections() {
        let at = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.0, 168.0), (1.0, 168.0)];
        assert_eq!((step_to(&at, 2, 0, 1), step_to(&at, 3, 0, -1), step_to(&at, 4, 0, 1), step_to(&at, 2, 1, 0), step_to(&at, 0, -1, 0)), (4, 0, 4, 3, 0));
        assert_eq!(step_to(&[], 0, 0, 1), 0);
    }
}
