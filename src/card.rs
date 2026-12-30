//! What every card under the menu bar shares: frosted glass, a soft frame, one surface to draw on, and how it opens and closes.
use crate::{gfx::*, motion::Spring};
use windows::{core::*, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::Foundation::HWND};

pub const W: f32 = 340.0;
/// Room around the card for its shadow.
pub const M: f32 = 14.0;

pub struct Card { pub h: HWND, _t: DesktopWindowTarget, pub body: ContainerVisual, pub face: SpriteVisual, pub sf: CompositionDrawingSurface, t: Spring, a: f32, pub closing: bool, up: bool }

impl Card {
    /// `x` is where it grows from: the button that opened it, seen from the card's left edge.
    pub fn new(g: &Gfx, h: HWND, height: f32, x: f32) -> Result<Card> { Card::sized(g, h, W, height, x) }
    pub fn sized(g: &Gfx, h: HWND, w: f32, height: f32, x: f32) -> Result<Card> {
        let (t, root) = g.target(h)?;
        let body = g.comp.CreateContainerVisual()?;
        let (glass, _) = g.glass(w, height, 18.0)?;
        glass.SetOffset(v3(M, M))?;
        let frame = g.frame(18.0, M, [0.07, 0.07, 0.10, 0.80])?;
        frame.SetSize(v2(w + 2.0 * M, height + 2.0 * M))?;
        let sf = g.surface(w, height, 1.0, |_| {})?;
        let v = g.comp.CreateSpriteVisual()?;
        v.SetSize(v2(w, height))?;
        v.SetOffset(v3(M, M))?;
        v.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&sf)?)?;
        for x in [&glass, &frame, &v] { body.Children()?.InsertAtTop(x)?; }
        body.SetCenterPoint(v3(x, 0.0))?;
        body.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&body)?;
        Ok(Card { h, _t: t, body, face: v, sf, t: Spring::new(0.0, 24.0, 0.8), a: 0.0, closing: false, up: false })
    }
    /// Grows upwards instead, from a point on its lower edge.
    pub fn rise(&mut self, x: f32, y: f32) -> Result<()> { self.up = true; self.body.SetCenterPoint(v3(x, y)) }

    /// None once it has closed; Some(moving) before.
    pub fn slide(&mut self, dt: f32) -> Option<bool> {
        let to = if self.closing { 0.0 } else { 1.0 };
        if self.closing && self.a == 0.0 { return None; }
        let moved = self.t.step(to, dt) | (self.a != to);
        if !moved { return Some(false); }
        self.a = if self.closing { (self.a - dt / 0.12).max(0.0) } else { (self.a + dt / 0.10).min(1.0) };
        let k = 0.86 + 0.14 * self.t.x;
        let _ = self.body.SetScale(windows_numerics::Vector3 { x: k, y: k, z: 1.0 });
        let _ = self.body.SetOffset(v3(0.0, if self.up { 14.0 } else { -14.0 } * (1.0 - self.t.x)));
        let _ = self.body.SetOpacity(self.a);
        Some(true)
    }
}
