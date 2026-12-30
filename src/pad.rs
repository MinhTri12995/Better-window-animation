//! Launchpad: every app on a frosted full screen, with search as you type.
use crate::lang::tr;
use crate::{gfx::*, sys::{fold, App}};
use std::{collections::HashMap, rc::Rc};
use windows::{core::*, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::Foundation::HWND};

const CELL_W: f32 = 132.0;
const CELL_H: f32 = 122.0;
const ICON: f32 = 64.0;
const TOP: f32 = 118.0;

struct Cell { app: App, key: String, v: ContainerVisual, icon: SpriteVisual, loaded: bool }

pub struct Pad {
    pub h: HWND, _t: DesktopWindowTarget, body: ContainerVisual, grid: ContainerVisual, mark: SpriteVisual, field: CompositionDrawingSurface,
    cells: Vec<Cell>, pub query: String, found: Vec<usize>, sel: usize, cols: usize, w: f32, hgt: f32,
    t: f32, pub closing: bool, scroll: f32, to: f32,
}

pub fn icon_px(s: f32) -> i32 { (ICON * s).ceil() as i32 }

/// Matches at the start of a word come first.
pub fn search(names: &[String], q: &str) -> Vec<usize> {
    let q = fold(q.trim());
    if q.is_empty() { return (0..names.len()).collect(); }
    let mut v: Vec<(u8, usize)> = names.iter().enumerate().filter_map(|(i, n)| {
        let r = if n.starts_with(&q) { 0 } else if n.contains(&format!(" {q}")) { 1 } else if n.contains(&q) { 2 } else { return None };
        Some((r, i))
    }).collect();
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}

impl Pad {
    pub fn new(g: &Gfx, h: HWND, w: f32, hgt: f32, apps: &[App], imgs: &HashMap<String, Rc<Image>>) -> Result<Pad> {
        let (t, root) = g.target(h)?;
        let c = &g.comp;
        let body = c.CreateContainerVisual()?;
        let (glass, _) = g.glass(w, hgt, 0.0)?;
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
        let field = g.surface(320.0, 38.0, 1.0, |_| {})?;
        let fv = c.CreateSpriteVisual()?;
        fv.SetSize(v2(320.0, 38.0))?;
        fv.SetOffset(v3(((w - 320.0) / 2.0).round(), 52.0))?;
        fv.SetBrush(&c.CreateSurfaceBrushWithSurface(&field)?)?;
        body.Children()?.InsertAtTop(&view)?;
        body.Children()?.InsertAtTop(&fv)?;
        body.SetCenterPoint(v3(w / 2.0, hgt / 2.0))?;
        let mut p = Pad { h, _t: t, body, grid, mark, field, cells: vec![], query: String::new(), found: vec![], sel: 0, cols: ((w * 0.86 / CELL_W) as usize).clamp(3, 9), w, hgt, t: 0.0, closing: false, scroll: 0.0, to: 0.0 };
        for a in apps {
            let v = c.CreateContainerVisual()?;
            let label = g.sprite(CELL_W - 12.0, 20.0, |c| c.text(&a.name, 0.0, 0.0, CELL_W - 12.0, 19.0, 12.5, 500, Align::Center, white(0.96)))?;
            label.SetOffset(v3(6.0, 14.0 + ICON + 10.0))?;
            let icon = c.CreateSpriteVisual()?;
            icon.SetOffset(v3((CELL_W - ICON) / 2.0, 14.0))?;
            v.Children()?.InsertAtTop(&label)?;
            v.Children()?.InsertAtTop(&icon)?;
            p.grid.Children()?.InsertAtTop(&v)?;
            p.cells.push(Cell { app: a.clone(), key: fold(&a.name), v, icon, loaded: false });
        }
        for (l, im) in imgs { p.set_icon(g, l, im); }
        p.filter(g);
        Ok(p)
    }

    pub fn set_icon(&mut self, g: &Gfx, launch: &str, im: &Image) {
        for c in self.cells.iter_mut().filter(|c| !c.loaded && c.app.launch == launch) {
            c.loaded = true;
            let _ = g.paint(&c.icon, ICON, ICON, 1.0, |k| k.image(im, 0.0, 0.0, ICON, ICON));
        }
    }

    pub fn filter(&mut self, g: &Gfx) {
        let names: Vec<String> = self.cells.iter().map(|c| c.key.clone()).collect();
        self.found = search(&names, &self.query);
        self.sel = 0;
        (self.to, self.scroll) = (0.0, 0.0);
        for c in &self.cells { let _ = c.v.SetIsVisible(false); }
        for (n, &i) in self.found.iter().enumerate() {
            let (x, y) = self.pos(n);
            let _ = self.cells[i].v.SetOffset(v3(x, y));
            let _ = self.cells[i].v.SetIsVisible(true);
        }
        let _ = g.redraw(&self.field, g.s, |c| {
            c.fill(0.5, 0.5, 319.0, 37.0, 11.0, white(0.13));
            c.stroke(0.5, 0.5, 319.0, 37.0, 11.0, 1.0, white(0.18));
            c.glyph("\u{E721}", 12.0, 0.0, 18.0, 37.0, 14.0, white(0.7));
            if self.query.is_empty() { c.text(tr("Tìm ứng dụng", "Search apps"), 40.0, 0.0, 260.0, 37.0, 14.0, 400, Align::Left, white(0.5)); }
            else { c.text(&format!("{}|", self.query), 40.0, 0.0, 266.0, 37.0, 14.0, 500, Align::Left, WHITE); }
        });
        self.select(0);
    }

    fn pos(&self, n: usize) -> (f32, f32) {
        (((self.w - self.cols as f32 * CELL_W) / 2.0).round() + (n % self.cols) as f32 * CELL_W, (n / self.cols) as f32 * CELL_H)
    }
    fn max_scroll(&self) -> f32 { (self.found.len().div_ceil(self.cols) as f32 * CELL_H - (self.hgt - TOP) + 30.0).max(0.0) }
    fn select(&mut self, n: usize) {
        self.sel = n;
        let _ = self.mark.SetIsVisible(n < self.found.len());
        let (x, y) = self.pos(n);
        let _ = self.mark.SetOffset(v3(x + 4.0, y + 2.0));
    }
    pub fn wheel(&mut self, d: f32) { self.to = (self.to - d * CELL_H).clamp(0.0, self.max_scroll()); }
    pub fn arrow(&mut self, dx: i32, dy: i32) {
        if self.found.is_empty() { return; }
        let n = (self.sel as i32 + dx + dy * self.cols as i32).clamp(0, self.found.len() as i32 - 1) as usize;
        self.select(n);
        let y = self.pos(n).1;
        let view = self.hgt - TOP - 20.0;
        self.to = self.to.clamp((y + CELL_H - view).max(0.0), y.max(0.0)).min(self.max_scroll());
    }
    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        if y < TOP { return None; }
        let (x0, y0) = (self.pos(0).0, y - TOP + self.scroll);
        if x < x0 || x >= x0 + self.cols as f32 * CELL_W { return None; }
        let n = (y0 / CELL_H) as usize * self.cols + ((x - x0) / CELL_W) as usize;
        (n < self.found.len()).then_some(n)
    }
    pub fn hover(&mut self, x: f32, y: f32) { if let Some(n) = self.at(x, y) { if n != self.sel { self.select(n); } } }
    pub fn app(&self, n: usize) -> Option<App> { self.found.get(n).map(|&i| self.cells[i].app.clone()) }
    pub fn chosen(&self) -> Option<App> { self.app(self.sel) }

    /// None once it has closed.
    pub fn step(&mut self, dt: f32) -> Option<bool> {
        let to = if self.closing { 0.0 } else { 1.0 };
        let mut moving = false;
        if self.t != to {
            self.t = to + (self.t - to) * (-13.0 * dt).exp();
            if (self.t - to).abs() < 0.004 { self.t = to; }
            let k = 1.10 - 0.10 * self.t;
            let _ = self.body.SetScale(windows_numerics::Vector3 { x: k, y: k, z: 1.0 });
            if let Ok(r) = self.body.Parent() { let _ = r.SetOpacity(self.t); }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_ranks_starts_first() {
        let n: Vec<String> = ["google chrome", "visual studio code", "chrome remote desktop", "synchromesh", "cai dat"].map(String::from).to_vec();
        assert_eq!(search(&n, "Chrom"), vec![2, 0, 3]);
        assert_eq!(search(&n, "cài"), vec![4]);
        assert_eq!(search(&n, " ").len(), 5);
    }
}
