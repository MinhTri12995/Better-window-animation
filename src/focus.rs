//! Quiet time: Windows shows no notifications until it is over. How things were before is kept in a small file,
//! so that a crash or a restart in between never leaves the notifications off.
use crate::{config, sys};
use std::{fs, path::PathBuf};
use windows::{core::*, Win32::System::Com::*};

#[derive(Clone, Debug, PartialEq)]
pub struct Focus { pub end: u64, pub span: u64, pub before: String }

/// Alarms still come through, everything else waits in the notification center.
const QUIET: &str = "Microsoft.QuietHoursProfile.AlarmsOnly";
const LOUD: &str = "Microsoft.QuietHoursProfile.Unrestricted";

fn file() -> PathBuf { config::dir().join("focus.txt") }
pub fn now() -> u64 { crate::clip::now() }

// The switch behind "Do not disturb". Windows has no documented way in; if this one ever goes away, `quiet` says so.
#[repr(C)]
struct Vtbl { base: IUnknown_Vtbl, get: unsafe extern "system" fn(*mut std::ffi::c_void, *mut PWSTR) -> HRESULT, set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR) -> HRESULT }

fn door<T>(f: impl FnOnce(*mut std::ffi::c_void, &Vtbl) -> Option<T>) -> Option<T> {
    const CLASS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
    const FACE: GUID = GUID::from_u128(0x6bff4732_81ec_4ffb_ae67_b6c1bc29631f);
    unsafe {
        let u: IUnknown = CoCreateInstance(&CLASS, None, CLSCTX_ALL).ok()?;
        let mut p = std::ptr::null_mut();
        u.query(&FACE, &mut p).ok().ok()?;
        // released when dropped
        let own = IUnknown::from_raw(p);
        let r = f(p, &**(p as *const *const Vtbl));
        drop(own);
        r
    }
}
fn profile() -> Option<String> {
    door(|p, v| unsafe {
        let mut s = PWSTR::null();
        (v.get)(p, &mut s).ok().ok()?;
        let t = s.to_string().ok();
        CoTaskMemFree(Some(s.0 as _));
        t
    })
}
fn choose(s: &str) -> bool { let w = sys::wide(s); door(|p, v| unsafe { (v.set)(p, sys::pw(&w)).ok().ok() }).is_some() }

impl Focus {
    fn text(&self) -> String { format!("{} {} {}", self.end, self.span, self.before) }
    fn parse(t: &str) -> Option<Focus> {
        let mut p = t.split_whitespace();
        Some(Focus { end: p.next()?.parse().ok()?, span: p.next()?.parse::<u64>().ok()?.max(1), before: p.next()?.into() })
    }
    fn save(&self) -> bool { let _ = fs::create_dir_all(config::dir()); fs::write(file(), self.text()).is_ok() }
    pub fn left(&self) -> i64 { self.end as i64 - now() as i64 }

    /// None when Windows does not let the notifications be turned off.
    pub fn start(minutes: u32) -> Option<Focus> {
        let f = Focus { end: now() + minutes as u64 * 60, span: minutes as u64 * 60, before: profile()? };
        // first the note, then the switch: whatever happens in between can be undone
        if !f.save() { return None; }
        if choose(QUIET) { Some(f) } else { let _ = fs::remove_file(file()); None }
    }
    pub fn more(&mut self, minutes: u64) { self.end += minutes * 60; self.span += minutes * 60; self.save(); }
    pub fn stop(&self) {
        // someone who changed the switch meanwhile meant it
        if profile().is_none_or(|p| p == QUIET) && !choose(&self.before) && !choose(LOUD) { return; }
        let _ = fs::remove_file(file());
    }
    /// One that was still running when Lumen went away; an old one is tidied up.
    pub fn resume() -> Option<Focus> {
        let f = Focus::parse(&fs::read_to_string(file()).ok()?)?;
        if f.left() > 0 && f.left() <= f.span as i64 { Some(f) } else { f.stop(); None }
    }
}

/// For the copy that watches over the running one.
pub fn undo() { if let Some(f) = fs::read_to_string(file()).ok().and_then(|t| Focus::parse(&t)) { f.stop(); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_note_survives_a_restart() {
        let f = Focus { end: 5000, span: 1800, before: LOUD.into() };
        assert_eq!(Focus::parse(&f.text()), Some(f));
        assert_eq!(Focus::parse("12 abc"), None);
        assert_eq!(Focus::parse(""), None);
    }
}
