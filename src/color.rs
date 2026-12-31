//! The colours of the screen while a film runs, by the table the graphics chip sends every picture through on its way out:
//! that costs nothing. How it was before lies in `colors.bin`, so that a crash never leaves the screen tinted.
use crate::{config, sys};
use std::{sync::{Mutex, atomic::{AtomicU64, Ordering::SeqCst}}, time::Duration};
use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};

pub type Ramp = [u16; 768];
/// All from 0 to 1: how much warmer the white is, how far dark scenes are lifted, how much deeper the picture gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look { pub warm: f32, pub lift: f32, pub deep: f32 }
const PLAIN: Look = Look { warm: 0.0, lift: 0.0, deep: 0.0 };
/// Laptop screens are bluer than a cinema; at night a little warmer still.
pub fn usual(night: bool) -> Look { Look { warm: if night { 0.45 } else { 0.28 }, lift: 0.0, deep: 0.30 } }

static NOW: Mutex<Look> = Mutex::new(PLAIN);
static TURN: AtomicU64 = AtomicU64::new(0);

#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetDeviceGammaRamp(dc: isize, r: *mut Ramp) -> i32;
    fn SetDeviceGammaRamp(dc: isize, r: *const Ramp) -> i32;
}
fn read() -> Option<Ramp> { unsafe { let d = GetDC(None); let mut r = [0u16; 768]; let ok = GetDeviceGammaRamp(d.0 as isize, &mut r) != 0; ReleaseDC(None, d); ok.then_some(r) } }
fn write(r: &Ramp) -> bool { unsafe { let d = GetDC(None); let ok = SetDeviceGammaRamp(d.0 as isize, r) != 0; ReleaseDC(None, d); ok } }

fn file() -> std::path::PathBuf { config::dir().join("colors.bin") }
fn kept() -> Option<Ramp> {
    let b = std::fs::read(file()).ok().filter(|b| b.len() == 1536)?;
    let mut r = [0u16; 768];
    for (x, c) in r.iter_mut().zip(b.as_chunks::<2>().0) { *x = u16::from_le_bytes(*c); }
    Some(r)
}

/// The table for a look, on top of the one the screen had.
pub fn ramp(base: &Ramp, k: Look) -> Ramp {
    let mut o = [0u16; 768];
    let k = Look { warm: k.warm.clamp(0.0, 1.0), lift: k.lift.clamp(0.0, 1.0), deep: k.deep.clamp(0.0, 1.0) };
    for (c, most) in [1.0, 1.0 - 0.13 * k.warm, 1.0 - 0.36 * k.warm].into_iter().enumerate() {
        for i in 0..256 {
            let x = i as f32 / 255.0;
            let y = x.powf((1.0 + 0.16 * k.deep) * (1.0 - 0.22 * k.lift)) * 255.0;
            let (a, f) = ((y as usize).min(254), y - (y as usize).min(254) as f32);
            let at = |n: usize| base[c * 256 + n] as f32;
            o[c * 256 + i] = ((at(a) + (at(a + 1) - at(a)) * f) * most).round().clamp(0.0, 65535.0) as u16;
        }
    }
    o
}

/// Glides to a look, or back to how it was. False where the screen does not allow it.
pub fn show(to: Option<Look>) -> bool {
    if kept().is_none() {
        if to.is_none() { return true; }
        let Some(r) = read() else { return false };
        if std::fs::write(file(), r.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()).is_err() { return false; }
    }
    let turn = TURN.fetch_add(1, SeqCst) + 1;
    sys::spawn("colour", move || {
        let Some(base) = kept() else { return };
        let (a, z) = (*NOW.lock().unwrap(), to.unwrap_or(PLAIN));
        for n in 1..=40 {
            let t = n as f32 / 40.0;
            let t = t * t * (3.0 - 2.0 * t);
            let mix = |a: f32, z: f32| a + (z - a) * t;
            let k = Look { warm: mix(a.warm, z.warm), lift: mix(a.lift, z.lift), deep: mix(a.deep, z.deep) };
            {
                let mut now = NOW.lock().unwrap();
                // someone asked for another look meanwhile, that one goes on from here
                if TURN.load(SeqCst) != turn { return; }
                write(&ramp(&base, k));
                *now = k;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        if to.is_none() && TURN.load(SeqCst) == turn { undo(); }
    });
    true
}
/// Back at once; also for the copy that watches over the running one.
pub fn undo() { if let Some(r) = kept() { TURN.fetch_add(1, SeqCst); if write(&r) { let _ = std::fs::remove_file(file()); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_look_is_a_table_that_only_rises() {
        let base: Ramp = std::array::from_fn(|i| (i % 256 * 257) as u16);
        assert!(ramp(&base, PLAIN).iter().zip(&base).all(|(a, b)| a.abs_diff(*b) < 3));
        for warm in [0.0, 0.5, 9.0] { for lift in [0.0, 1.0] { for deep in [-3.0, 1.0] {
            let r = ramp(&base, Look { warm, lift, deep });
            for c in 0..3 { assert!((1..256).all(|i| r[c * 256 + i] >= r[c * 256 + i - 1])); }
            assert!(r[767] <= r[511] && r[511] <= r[255] && r[255] == 65535 && r[767] > 40000);
        } } }
    }
}
