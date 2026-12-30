//! A clipped list whose rows glide to their places. Rows out of sight have no picture, and at most three are drawn per frame.
use crate::gfx::*;
use std::{collections::HashMap, hash::Hash};
use windows::{core::*, UI::Composition::*};

struct Row<D> { v: SpriteVisual, shown: Option<(f32, D)>, y: f32, a: f32 }
pub struct Rows<K, D> { pub area: ContainerVisual, pub items: Vec<(K, f32, D)>, map: HashMap<K, Row<D>>, w: f32, view: f32, scroll: f32, to: f32, moved: bool }

impl<K: Clone + Eq + Hash, D: Clone + PartialEq> Rows<K, D> {
    pub fn new(g: &Gfx, x: f32, y: f32, w: f32, view: f32) -> Result<Self> {
        let area = g.comp.CreateContainerVisual()?;
        area.SetSize(v2(w, view))?;
        area.SetOffset(v3(x, y))?;
        area.SetClip(&g.comp.CreateInsetClip()?)?;
        Ok(Rows { area, items: vec![], map: HashMap::new(), w, view, scroll: 0.0, to: 0.0, moved: true })
    }
    pub fn set(&mut self, items: Vec<(K, f32, D)>) {
        if self.items == items { return; }
        self.items = items;
        self.to = self.to.min(self.max());
        self.moved = true;
    }
    fn max(&self) -> f32 { (self.items.iter().map(|i| i.1).sum::<f32>() - self.view).max(0.0) }
    pub fn wheel(&mut self, d: f32) { let to = (self.to - d * 90.0).clamp(0.0, self.max()); if to != self.to { (self.to, self.moved) = (to, true); } }
    /// Brings one row into sight.
    pub fn show(&mut self, n: usize) {
        let y: f32 = self.items[..n.min(self.items.len())].iter().map(|i| i.1).sum();
        let h = self.items.get(n).map_or(0.0, |i| i.1);
        let to = self.to.clamp((y + h - self.view).min(y), y).clamp(0.0, self.max());
        if to != self.to { (self.to, self.moved) = (to, true); }
    }
    pub fn top(&mut self) { if self.to != 0.0 { (self.to, self.moved) = (0.0, true); } }
    /// The row at `y` inside the view, and how far down in it.
    pub fn at(&self, y: f32) -> Option<(usize, f32)> {
        if !(0.0..self.view).contains(&y) { return None; }
        let mut p = y + self.scroll;
        for (n, i) in self.items.iter().enumerate() { if p < i.1 { return Some((n, p)); } p -= i.1; }
        None
    }
    /// True while anything still moves. Touches no visual when nothing does, or the message loop would never sleep.
    pub fn step(&mut self, g: &Gfx, dt: f32, draw: impl Fn(&Cv, &D, f32)) -> bool {
        if !std::mem::take(&mut self.moved) { return false; }
        if self.scroll != self.to { self.scroll = self.to + (self.scroll - self.to) * (-18.0 * dt).exp(); if (self.scroll - self.to).abs() < 0.2 { self.scroll = self.to; } self.moved = true; }
        let Ok(kids) = self.area.Children() else { return false };
        let (mut y, mut left, mut live) = (-self.scroll, 3, Vec::new());
        for (n, (k, h, d)) in self.items.iter().enumerate() {
            let at = y;
            y += h;
            if at + h < -60.0 || at > self.view + 60.0 { continue; }
            live.push(k.clone());
            if !self.map.contains_key(k) {
                let Ok(v) = g.comp.CreateSpriteVisual() else { continue };
                let _ = v.SetOpacity(0.0);
                let _ = kids.InsertAtTop(&v);
                // a new row rises into place, the lower ones a little later
                self.map.insert(k.clone(), Row { v, shown: None, y: at + self.scroll + 18.0 + n.min(8) as f32 * 6.0, a: 0.0 });
            }
            let r = self.map.get_mut(k).unwrap();
            if r.shown.as_ref().is_none_or(|s| s.0 != *h || s.1 != *d) {
                if left == 0 { self.moved = true; if r.shown.is_none() { continue; } }
                else { left -= 1; let _ = g.paint(&r.v, self.w, *h, 1.0, |c| draw(c, d, *h)); r.shown = Some((*h, d.clone())); }
            }
            let to = at + self.scroll;
            r.y = to + (r.y - to) * (-15.0 * dt).exp();
            r.a = (r.a + dt / 0.16).min(1.0);
            if (r.y - to).abs() < 0.15 { r.y = to; }
            if r.y != to || r.a < 1.0 { self.moved = true; }
            let _ = r.v.SetOffset(v3(0.0, r.y - self.scroll));
            let _ = r.v.SetOpacity(r.a);
        }
        self.map.retain(|k, r| { let on = live.contains(k); if !on { let _ = kids.Remove(&r.v); } on });
        true
    }
}
