//! What every card under the menu bar shares: frosted glass, a soft frame, one surface to draw on, and how it opens and closes.
use crate::gfx::*;
use windows::{core::*, UI::Composition::{Desktop::DesktopWindowTarget, *}, Win32::Foundation::HWND};

pub const W: f32 = 340.0;
/// Room around the card for its shadow.
pub const M: f32 = 14.0;

pub struct Card { pub h: HWND, _t: DesktopWindowTarget, body: ContainerVisual, pub sf: CompositionDrawingSurface, t: f32, pub closing: bool }

impl Card {
    /// `x` is where it grows from: the button that opened it, seen from the card's left edge.
    pub fn new(g: &Gfx, h: HWND, height: f32, x: f32) -> Result<Card> {
        let (t, root) = g.target(h)?;
        let body = g.comp.CreateContainerVisual()?;
        let (glass, _) = g.glass(W, height, 18.0)?;
        glass.SetOffset(v3(M, M))?;
        let frame = g.frame(18.0, M, [0.07, 0.07, 0.10, 0.80])?;
        frame.SetSize(v2(W + 2.0 * M, height + 2.0 * M))?;
        let sf = g.surface(W, height, 1.0, |_| {})?;
        let v = g.comp.CreateSpriteVisual()?;
        v.SetSize(v2(W, height))?;
        v.SetOffset(v3(M, M))?;
        v.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&sf)?)?;
        for x in [&glass, &frame, &v] { body.Children()?.InsertAtTop(x)?; }
        body.SetCenterPoint(v3(x, 0.0))?;
        body.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&body)?;
        Ok(Card { h, _t: t, body, sf, t: 0.0, closing: false })
    }

    /// None once it has closed; Some(moving) before.
    pub fn slide(&mut self, dt: f32) -> Option<bool> {
        let to = if self.closing { 0.0 } else { 1.0 };
        if self.t == to { return if self.closing { None } else { Some(false) }; }
        self.t = to + (self.t - to) * (-18.0 * dt).exp();
        if (self.t - to).abs() < 0.004 { self.t = to; }
        let k = 0.92 + 0.08 * self.t;
        let _ = self.body.SetScale(windows_numerics::Vector3 { x: k, y: k, z: 1.0 });
        let _ = self.body.SetOffset(v3(0.0, -10.0 * (1.0 - self.t)));
        let _ = self.body.SetOpacity(self.t);
        Some(true)
    }
}
