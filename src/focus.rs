//! Modes for what someone is doing: a quiet time, a film, a game, or studying in rounds. In each of them Windows shows no notifications until it is over. How things were before is kept in a small file,
//! so that a crash or a restart in between never leaves the notifications off.
use crate::{alarm, config, lang::tr, say, sys};
use std::{fs, path::PathBuf};
use windows::{core::*, Win32::System::Com::*};

#[derive(Clone, Debug, PartialEq)]
pub struct Focus { pub end: u64, pub span: u64, pub before: String, pub mode: Mode, pub rest: bool, pub round: u32 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode { Quiet, Film, Game, Study }
use Mode::*;
impl Mode {
    pub const ALL: [Mode; 4] = [Film, Game, Study, Quiet];
    pub fn name(self) -> &'static str { match self { Quiet => tr("Tập trung", "Focus"), Film => tr("Xem phim", "Film"), Game => tr("Chơi game", "Game"), Study => tr("Học bài", "Study") } }
    pub fn glyph(self) -> &'static str { match self { Quiet => "\u{E708}", Film => "\u{E8B2}", Game => "\u{E7FC}", Study => "\u{E7BE}" } }
    pub fn color(self) -> [f32; 4] { match self { Quiet => [0.36, 0.38, 0.86, 1.0], Film => [0.90, 0.30, 0.36, 1.0], Game => [0.16, 0.66, 0.42, 1.0], Study => [0.95, 0.60, 0.18, 1.0] } }
    /// Has an end that is worth counting down to.
    pub fn timed(self) -> bool { matches!(self, Quiet | Study) }
    /// The screen belongs to something else: Lumen steps back and the display stays on.
    pub fn away(self) -> bool { matches!(self, Film | Game) }
}
/// A film or a game has no set end, but nobody should miss messages for days because they forgot to switch back.
const LONGEST: u64 = 6 * 3600;
/// Every fourth break is a long one.
fn rest(study: u32, round: u32) -> u32 { study / 5 * if round.is_multiple_of(4) { 3 } else { 1 } }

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
    fn text(&self) -> String { format!("{} {} {} {} {} {}", self.end, self.span, self.before, self.mode as u8, self.rest as u8, self.round) }
    fn parse(t: &str) -> Option<Focus> {
        let mut p = t.split_whitespace();
        let (end, span, before) = (p.next()?.parse().ok()?, p.next()?.parse::<u64>().ok()?.max(1), p.next()?.into());
        let mut n = || p.next().and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
        Some(Focus { end, span, before, mode: [Quiet, Film, Game, Study][n().min(3) as usize], rest: n() == 1, round: n().max(1) })
    }
    fn save(&self) -> bool { let _ = fs::create_dir_all(config::dir()); fs::write(file(), self.text()).is_ok() }
    pub fn left(&self) -> i64 { self.end as i64 - now() as i64 }

    /// None when Windows does not let the notifications be turned off. `before` is known when another mode was on until now.
    pub fn start(mode: Mode, minutes: u32, before: Option<String>) -> Option<Focus> {
        let span = if mode.timed() { minutes as u64 * 60 } else { LONGEST };
        let f = Focus { end: now() + span, span, before: before.or_else(profile)?, mode, rest: false, round: 1 };
        // first the note, then the switch: whatever happens in between can be undone
        if !f.save() { return None; }
        if choose(QUIET) { Some(f) } else { let _ = fs::remove_file(file()); None }
    }
    /// Studying and resting take turns. False when the turn was missed by a lot, as after a sleep: then it is over.
    pub fn turn(&mut self, study: u32) -> bool {
        if self.mode != Study || self.left() < -600 { return false; }
        let m = if self.rest { self.round += 1; study } else { rest(study, self.round) };
        self.rest = !self.rest;
        self.span = m as u64 * 60;
        self.end = now() + self.span;
        self.save()
    }
    /// Messages may come during a break.
    pub fn hush(&self) { choose(if self.rest { &self.before } else { QUIET }); }
    /// Two lines for the island.
    pub fn says(&self) -> (String, String) {
        let till = alarm::hm(alarm::now() + self.left());
        match self.mode {
            Quiet => (say!("Tập trung {} phút", "Focus for {} minutes", self.span / 60), say!("Không có thông báo tới {}", "No notifications until {}", till)),
            Film => (tr("Chế độ xem phim", "Film mode").into(), tr("Màn hình không tắt, không thông báo", "Screen stays on, no notifications").into()),
            Game => (tr("Chế độ chơi game", "Game mode").into(), tr("Hiệu ứng nghỉ, máy dồn sức cho game", "Effects rest, the PC is all yours").into()),
            Study if self.rest => (say!("Nghỉ {} phút", "{} minute break", self.span / 60), say!("Đứng dậy một chút, học tiếp lúc {}", "Stretch a little, back at {}", till)),
            Study => (say!("Hiệp {}: học {} phút", "Round {}: {} minutes", self.round, self.span / 60), say!("Nghỉ lúc {}, không có thông báo", "Break at {}, no notifications", till)),
        }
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
    fn the_fourth_break_is_long() { assert_eq!([1, 2, 3, 4, 5].map(|r| rest(25, r)), [5, 5, 5, 15, 5]); assert_eq!(rest(50, 1), 10); }
    #[test]
    fn the_note_survives_a_restart() {
        let f = Focus { end: 5000, span: 1800, before: LOUD.into(), mode: Study, rest: true, round: 3 };
        assert_eq!(Focus::parse(&f.text()), Some(f));
        // one from before there were modes
        assert_eq!(Focus::parse("50 60 x").map(|f| (f.mode, f.rest, f.round)), Some((Quiet, false, 1)));
        assert_eq!(Focus::parse("12 abc"), None);
        assert_eq!(Focus::parse(""), None);
    }
}
