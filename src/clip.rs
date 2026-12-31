//! What was copied lately. Kept only on this PC, encrypted for the user's own account.
//! Programs such as password managers mark a copy as private; those never get in, nor does anything from an app for money or security.
use crate::{lang::tr, say};
use crate::{config, gfx::Image, shot, sys};
use std::{collections::{hash_map::DefaultHasher, HashSet}, fs, hash::{Hash, Hasher}, path::PathBuf, sync::{atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed}, mpsc::Receiver, Arc}, time::Duration};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Gdi::HBITMAP, Imaging::*}, Security::Cryptography::*, System::{Com::*, DataExchange::*, Memory::*, Threading::*}, UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*}}};

/// How many without a pin stay; a setting.
pub static KEEP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(100);
fn keep() -> usize { KEEP.load(std::sync::atomic::Ordering::Relaxed) }
const PICS: usize = 20;
/// Longer texts are files, not something to paste again.
const LONG: usize = 1 << 20;
pub const TW: u32 = 96;
pub const TH: u32 = 72;

#[derive(Debug)]
pub enum Body { Text(String), Files(Vec<String>), Image { hash: u64, w: u32, h: u32, thumb: Image } }
#[derive(Clone, Debug)]
pub struct Clip { pub id: u64, pub at: u64, pub pinned: bool, pub body: Arc<Body> }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Text, Link, Color([u8; 3]), Files, Image }

impl Body {
    fn same(&self, o: &Body) -> bool {
        match (self, o) { (Body::Text(a), Body::Text(b)) => a == b, (Body::Files(a), Body::Files(b)) => a == b, (Body::Image { hash: a, .. }, Body::Image { hash: b, .. }) => a == b, _ => false }
    }
    pub fn kind(&self) -> Kind {
        match self {
            Body::Files(_) => Kind::Files,
            Body::Image { .. } => Kind::Image,
            Body::Text(t) => {
                let t = t.trim();
                if ["http://", "https://"].iter().any(|p| t.len() > p.len() + 2 && t.starts_with(p)) && !t.contains(char::is_whitespace) { return Kind::Link; }
                if let Some(x) = t.strip_prefix('#').filter(|x| (x.len() == 3 || x.len() == 6) && x.bytes().all(|b| b.is_ascii_hexdigit())) {
                    let x: String = if x.len() == 3 { x.chars().flat_map(|c| [c, c]).collect() } else { x.into() };
                    let v = u32::from_str_radix(&x, 16).unwrap_or(0);
                    return Kind::Color([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
                }
                Kind::Text
            }
        }
    }
    pub fn words(&self) -> String {
        match self { Body::Text(t) => t.clone(), Body::Files(f) => f.iter().map(|p| p.rsplit('\\').next().unwrap_or(p)).collect::<Vec<_>>().join(", "), Body::Image { w, h, .. } => say!("Ảnh {w} × {h}", "Image {w} × {h}") }
    }
}

pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
pub fn ago(s: u64) -> String {
    match s { 0..=59 => tr("Vừa xong", "Just now").into(), 60..=3599 => say!("{} phút trước", "{} min ago", s / 60), 3600..=86399 => say!("{} giờ trước", "{} h ago", s / 3600), _ => say!("{} ngày trước", "{} days ago", s / 86400) }
}

/// Newest first. A copy that is already there moves up and keeps its pin.
pub fn add(all: &mut Vec<Clip>, mut c: Clip) {
    if let Some(n) = all.iter().position(|o| o.body.same(&c.body)) { let o = all.remove(n); c = Clip { at: c.at, ..o }; }
    all.insert(0, c);
    let (mut n, mut p) = (0, 0);
    let keep = keep();
    all.retain(|c| {
        if c.pinned { return true; }
        let pic = matches!(*c.body, Body::Image { .. });
        p += pic as usize;
        if pic && p > PICS { return false; }
        n += 1;
        n <= keep
    });
}

/// Which entries to show: pinned ones first, then by age. `tab`: 0 all, 1 pinned, 2 pictures, 3 links.
pub fn find(all: &[Clip], tab: usize, query: &str) -> Vec<u64> {
    let q = sys::fold(query.trim());
    let hit = |c: &&Clip| (match tab { 1 => c.pinned, 2 => c.body.kind() == Kind::Image, 3 => c.body.kind() == Kind::Link, _ => true }) && (q.is_empty() || sys::fold(&c.body.words()).contains(&q));
    let mut v: Vec<&Clip> = all.iter().filter(hit).collect();
    v.sort_by_key(|c| !c.pinned);
    v.iter().map(|c| c.id).collect()
}

// ---- on disk ----

fn home() -> PathBuf { config::dir().join("clips") }
fn pic(id: u64) -> PathBuf { home().join(format!("{id:x}.bin")) }

/// Encrypts for this Windows account, or opens what was encrypted so.
pub fn seal(d: &[u8], close: bool) -> Option<Vec<u8>> {
    unsafe {
        let i = CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr() as _ };
        let mut o = CRYPT_INTEGER_BLOB::default();
        if close { CryptProtectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?; } else { CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?; }
        let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(o.pbData as _)));
        Some(v)
    }
}

pub fn pack(all: &[Clip]) -> Vec<u8> {
    let mut o = b"LC1".to_vec();
    let put = |o: &mut Vec<u8>, b: &[u8]| { o.extend((b.len() as u32).to_le_bytes()); o.extend(b); };
    for c in all {
        o.extend(c.id.to_le_bytes()); o.extend(c.at.to_le_bytes()); o.push(c.pinned as u8);
        match &*c.body {
            Body::Text(t) => { o.push(0); put(&mut o, t.as_bytes()); }
            Body::Files(f) => { o.push(1); put(&mut o, f.join("\n").as_bytes()); }
            Body::Image { hash, w, h, thumb } => { o.push(2); let mut b = hash.to_le_bytes().to_vec(); for n in [*w, *h, thumb.w, thumb.h] { b.extend(n.to_le_bytes()); } b.extend(&thumb.px); put(&mut o, &b); }
        }
    }
    o
}
pub fn unpack(d: &[u8]) -> Vec<Clip> {
    let mut v = vec![];
    let Some(mut d) = d.strip_prefix(b"LC1") else { return v };
    while d.len() >= 22 {
        let n64 = |a: usize| u64::from_le_bytes(d[a..a + 8].try_into().unwrap());
        let (id, at, pinned, kind, len) = (n64(0), n64(8), d[16] == 1, d[17], u32::from_le_bytes(d[18..22].try_into().unwrap()) as usize);
        let Some(b) = d.get(22..22 + len) else { break };
        let text = || String::from_utf8_lossy(b).into_owned();
        let body = match kind {
            0 => Body::Text(text()),
            1 => Body::Files(text().lines().map(String::from).collect()),
            _ if len >= 24 => {
                let n = |a: usize| u32::from_le_bytes(b[a..a + 4].try_into().unwrap());
                let (tw, th) = (n(16), n(20));
                if tw as usize * th as usize * 4 != len - 24 { break; }
                Body::Image { hash: u64::from_le_bytes(b[..8].try_into().unwrap()), w: n(8), h: n(12), thumb: Image { w: tw, h: th, px: b[24..].to_vec() } }
            }
            _ => break,
        };
        v.push(Clip { id, at, pinned, body: Arc::new(body) });
        d = &d[22 + len..];
    }
    v
}
fn write(p: PathBuf, d: &[u8]) -> bool {
    let _ = fs::create_dir_all(home());
    let t = p.with_extension("tmp");
    seal(d, true).is_some_and(|s| fs::write(&t, s).is_ok() && fs::rename(&t, &p).is_ok())
}

// ---- the clipboard itself ----

/// Open while it lives.
struct Open;
impl Open {
    fn new(h: HWND) -> Option<Open> {
        // the program that copied may still hold it for a moment
        for _ in 0..12 { if unsafe { OpenClipboard(Some(h)).is_ok() } { return Some(Open); } std::thread::sleep(Duration::from_millis(15)); }
        None
    }
}
impl Drop for Open { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }

fn format(n: PCWSTR) -> u32 { unsafe { RegisterClipboardFormatW(n) } }
fn has(f: u32) -> bool { unsafe { IsClipboardFormatAvailable(f).is_ok() } }
fn bytes(f: u32) -> Option<Vec<u8>> {
    unsafe {
        let m = HGLOBAL(GetClipboardData(f).ok()?.0);
        let p = GlobalLock(m) as *const u8;
        if p.is_null() { return None; }
        let v = std::slice::from_raw_parts(p, GlobalSize(m)).to_vec();
        let _ = GlobalUnlock(m);
        Some(v)
    }
}
/// The text that was copied last.
pub fn copied(h: HWND) -> Option<String> {
    let _o = Open::new(h)?;
    let u: Vec<u16> = bytes(TEXT)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&u))
}
/// Whether there may be a picture to ask about; a copied file counts, too.
pub fn has_picture() -> bool { has(BITMAP) || has(DROP) }
/// The picture that was copied, or the picture file, made small enough to send. Slow, not for the main thread.
pub fn picture(h: HWND) -> Option<crate::ask::Pic> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let src: IWICBitmapSource = {
            let _o = Open::new(h)?;
            if has(DROP) {
                let mut b = vec![0u16; 1024];
                let n = DragQueryFileW(HDROP(GetClipboardData(DROP).ok()?.0), 0, Some(&mut b)) as usize;
                if n == 0 || n >= b.len() - 1 { return None; }
                f.CreateDecoderFromFilename(PCWSTR(b.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?.into()
            } else { f.CreateBitmapFromHBITMAP(HBITMAP(GetClipboardData(BITMAP).ok()?.0), Default::default(), WICBitmapIgnoreAlpha).ok()?.into() }
        };
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w as u64 * h as u64 > 100_000_000 { return None; }
        let to = |k: f32| -> Option<Image> {
            let s = f.CreateBitmapScaler().ok()?;
            s.Initialize(&src, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), WICBitmapInterpolationModeFant).ok()?;
            let mut i = shot::pixels(&f, &s.into())?;
            // what is see-through lies on white, as on paper
            for p in i.px.as_chunks_mut::<4>().0 { let a = p[3]; for c in &mut p[..3] { *c = c.saturating_add(255 - a); } p[3] = 255; }
            Some(i)
        };
        let big = to((1600.0 / w.max(h) as f32).min(1.0))?;
        let jpeg = shot::pack(&f, &big)?;
        Some(crate::ask::Pic { jpeg: Arc::new(jpeg), thumb: Arc::new(to((160.0 / w.max(h) as f32).min(1.0))?) })
    }
}
const TEXT: u32 = 13;
const BITMAP: u32 = 2;
const DIB: u32 = 8;
const DROP: u32 = 15;

fn private() -> bool {
    has(format(w!("ExcludeClipboardContentFromMonitorProcessing"))) || has(format(w!("Clipboard Viewer Ignore")))
        || has(format(w!("CanIncludeInClipboardHistory"))) && bytes(format(w!("CanIncludeInClipboardHistory"))).is_none_or(|b| b.iter().take(4).all(|x| *x == 0))
}

fn grab(h: HWND, f: &IWICImagingFactory, id: u64) -> Option<Clip> {
    let mut png = None;
    let body = {
        let _o = Open::new(h)?;
        if has(format(w!("LumenClip"))) || private() || unsafe { GetClipboardOwner() }.is_ok_and(crate::guard::owner) { return None; }
        if has(DROP) {
            let d = HDROP(unsafe { GetClipboardData(DROP).ok()?.0 });
            let n = unsafe { DragQueryFileW(d, u32::MAX, None) };
            Body::Files((0..n.min(500)).map(|i| { let mut b = vec![0u16; 1024]; let l = unsafe { DragQueryFileW(d, i, Some(&mut b)) } as usize; String::from_utf16_lossy(&b[..l]) }).collect())
        } else if has(TEXT) {
            let b = bytes(TEXT)?;
            let u: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            if u.len() > LONG { return None; }
            let t = String::from_utf16_lossy(&u);
            if t.trim().is_empty() { return None; }
            Body::Text(t)
        } else if has(BITMAP) {
            unsafe {
                let b: IWICBitmap = f.CreateBitmapFromHBITMAP(HBITMAP(GetClipboardData(BITMAP).ok()?.0), Default::default(), WICBitmapIgnoreAlpha).ok()?;
                let (mut w, mut h) = (0, 0);
                b.GetSize(&mut w, &mut h).ok()?;
                if w == 0 || h == 0 || w as u64 * h as u64 > 60_000_000 { return None; }
                let k = (TW as f32 / w as f32).max(TH as f32 / h as f32).min(1.0);
                let (tw, th) = (((w as f32 * k) as u32).clamp(1, TW * 4), ((h as f32 * k) as u32).clamp(1, TH * 4));
                let s = f.CreateBitmapScaler().ok()?;
                s.Initialize(&b, tw, th, WICBitmapInterpolationModeFant).ok()?;
                let mut thumb = shot::pixels(f, &s.cast().ok()?)?;
                thumb.px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
                let d = shot::encode(f, &b.cast().ok()?, w, h, &GUID_ContainerFormatPng)?;
                let mut x = DefaultHasher::new();
                d.hash(&mut x);
                png = Some(d);
                Body::Image { hash: x.finish(), w, h, thumb }
            }
        } else { return None; }
    };
    if let Some(d) = png { if !write(pic(id), &d) { return None; } }
    Some(Clip { id, at: now(), pinned: false, body: Arc::new(body) })
}

fn give(f: u32, d: &[u8]) -> bool {
    unsafe {
        let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, d.len()) else { return false };
        let p = GlobalLock(m) as *mut u8;
        if p.is_null() { return false; }
        std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len());
        let _ = GlobalUnlock(m);
        SetClipboardData(f, Some(HANDLE(m.0))).is_ok()
    }
}
fn put(h: HWND, f: &IWICImagingFactory, c: &Clip) -> bool {
    let wide = |s: &str| -> Vec<u8> { s.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect() };
    let mut out: Vec<(u32, Vec<u8>)> = vec![(format(w!("LumenClip")), vec![1])];
    match &*c.body {
        Body::Text(t) => out.push((TEXT, wide(t))),
        Body::Files(v) => {
            // DROPFILES: where the names begin, a point, two flags; the last one says the names are wide
            let mut d: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|n| n.to_le_bytes()).collect();
            v.iter().for_each(|p| d.extend(wide(p)));
            d.extend([0, 0]);
            out.push((DROP, d));
        }
        Body::Image { .. } => {
            let Some(png) = fs::read(pic(c.id)).ok().and_then(|d| seal(&d, false)) else { return false };
            let Some(im) = shot::unpack(f, &png) else { return false };
            let mut d: Vec<u8> = [40u32, im.w, im.h, 1 | 32 << 16, 0, im.w * im.h * 4, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
            for r in im.px.chunks_exact(im.w as usize * 4).rev() { d.extend(r); }
            out.push((DIB, d));
            out.push((format(w!("PNG")), png));
        }
    }
    let Some(_o) = Open::new(h) else { return false };
    unsafe { if EmptyClipboard().is_err() { return false; } }
    out.iter().map(|(f, d)| give(*f, d)).fold(true, |a, b| a && b)
}

pub enum Ask { Load, Grab, Save(Vec<Clip>), Put(Clip) }
pub enum Got { All(Vec<Clip>), New(Clip), Ready(bool) }

/// `owner` is the window that asks for the clipboard; Windows wants one.
pub fn run(owner: isize, rx: Receiver<Ask>, out: impl Fn(Got)) {
    crate::sys::com();
    let h = HWND(owner as _);
    let Ok(f) = (unsafe { CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }) else { return };
    let index = || config::dir().join("clips.dat");
    // pictures the main side has not listed yet must not be taken for leftovers
    let mut fresh: HashSet<u64> = HashSet::new();
    let mut last = 0;
    let mut broken = false;
    for a in rx {
        match a {
            Ask::Load => {
                let raw = fs::read(index()).ok();
                let all = raw.as_ref().and_then(|d| seal(d, false)).map(|d| unpack(&d));
                // unreadable: leave the file alone for this run
                broken = raw.is_some() && all.is_none();
                let all = all.unwrap_or_default();
                last = all.iter().map(|c| c.id).max().unwrap_or(0);
                out(Got::All(all));
            }
            Ask::Grab => {
                // programs often write twice in a row; the pause lets them finish
                std::thread::sleep(Duration::from_millis(40));
                last += 1;
                if let Some(c) = grab(h, &f, last) { fresh.insert(c.id); out(Got::New(c)); }
            }
            Ask::Save(all) => {
                if broken { continue; }
                for c in &all { fresh.remove(&c.id); }
                write(index(), &pack(&all));
                let known: HashSet<String> = all.iter().map(|c| c.id).chain(fresh.iter().copied()).map(|i| format!("{i:x}.bin")).collect();
                for e in fs::read_dir(home()).into_iter().flatten().flatten() { if !known.contains(&*e.file_name().to_string_lossy()) { let _ = fs::remove_file(e.path()); } }
            }
            Ask::Put(c) => { let ok = put(h, &f, &c); out(Got::Ready(ok)); }
        }
    }
}

// ---- Win+V and pasting ----

/// Off while a game fills the screen, or when the user prefers the panel of Windows.
pub static KEY: AtomicBool = AtomicBool::new(false);
/// Win+Tab shows all windows, under the same conditions.
pub static VIEW_KEY: AtomicBool = AtomicBool::new(false);
pub const VIEW: u32 = WM_APP + 15;
static MAIN: AtomicIsize = AtomicIsize::new(0);
pub const OPEN: u32 = WM_APP + 10;
/// Alt went down (0) or F4 with it (1): the front window may be about to close.
pub const ALT: u32 = WM_APP + 14;

unsafe extern "system" fn hook(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    static HELD: AtomicBool = AtomicBool::new(false);
    if n == 0 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        // one message for a press, however long it is held; both keys go on to the program
        static ALT_DOWN: AtomicBool = AtomicBool::new(false);
        let v = VIRTUAL_KEY(k.vkCode as u16);
        if matches!(v, VK_LMENU | VK_MENU) { if ALT_DOWN.swap(down, Relaxed) != down && down { let _ = PostMessageW(Some(HWND(MAIN.load(Relaxed) as _)), ALT, WPARAM(0), LPARAM(0)); } }
        else if v == VK_F4 && down && ALT_DOWN.load(Relaxed) { let _ = PostMessageW(Some(HWND(MAIN.load(Relaxed) as _)), ALT, WPARAM(1), LPARAM(0)); }
        let ours = if k.vkCode == VK_V.0 as u32 { Some((&KEY, OPEN)) } else if v == VK_TAB { Some((&VIEW_KEY, VIEW)) } else { None };
        if let Some((key, tell)) = ours {
            let on = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
            if !down && HELD.swap(false, Relaxed) { return LRESULT(1); }
            if down && HELD.load(Relaxed) { return LRESULT(1); }
            if down && key.load(Relaxed) && (on(VK_LWIN) || on(VK_RWIN)) && !on(VK_CONTROL) && !on(VK_MENU) && !on(VK_SHIFT) {
                HELD.store(true, Relaxed);
                // a key without meaning, or letting go of Win would open the Start menu
                sys::chord(&[VIRTUAL_KEY(0xE8)]);
                let _ = PostMessageW(Some(HWND(MAIN.load(Relaxed) as _)), tell, WPARAM(0), LPARAM(0));
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, n, w, l)
}
/// Watches for Win+V on a thread of its own, so that typing never waits for a drawing.
pub fn listen(main: HWND) {
    MAIN.store(main.0 as isize, Relaxed);
    crate::sys::spawn("paste", || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let Ok(_h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else { return };
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
    });
}

/// Goes back to the window and presses Ctrl+V once it has the keyboard.
pub fn paste_into(h: HWND) {
    let h = h.0 as isize;
    crate::sys::spawn("keys", move || unsafe {
        let h = HWND(h as _);
        let on = |v: VIRTUAL_KEY| GetAsyncKeyState(v.0 as i32) < 0;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(12));
            if GetForegroundWindow() == h && ![VK_LWIN, VK_RWIN, VK_SHIFT, VK_MENU, VK_CONTROL].into_iter().any(on) { std::thread::sleep(Duration::from_millis(15)); sys::chord(&[VK_CONTROL, VK_V]); return; }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: u64, s: &str) -> Clip { Clip { id, at: id, pinned: false, body: Arc::new(Body::Text(s.into())) } }
    fn p(id: u64) -> Clip { Clip { id, at: id, pinned: false, body: Arc::new(Body::Image { hash: id, w: 9, h: 9, thumb: Image { w: 1, h: 2, px: vec![7; 8] } }) } }
    #[test]
    fn a_second_copy_moves_up_and_keeps_its_pin() {
        let mut v = vec![];
        add(&mut v, t(1, "a")); add(&mut v, t(2, "b"));
        v[1].pinned = true;
        add(&mut v, t(3, "a"));
        assert_eq!(v.iter().map(|c| (c.id, c.at, c.pinned)).collect::<Vec<_>>(), [(1, 3, true), (2, 2, false)]);
    }
    #[test]
    fn old_ones_go_but_pins_stay() {
        let mut v = vec![];
        add(&mut v, t(1, "keep"));
        v[0].pinned = true;
        for i in 0..150 { add(&mut v, t(i + 10, &format!("n{i}"))); }
        for i in 0..30 { add(&mut v, p(i + 900)); }
        assert_eq!(v.iter().filter(|c| !c.pinned).count(), keep().min(v.len()));
        assert_eq!(v.iter().filter(|c| c.body.kind() == Kind::Image).count(), PICS);
        assert!(v.iter().any(|c| c.pinned));
    }
    #[test]
    fn survives_the_disk() {
        let v = vec![t(5, "Xin chào\nbạn"), p(6), Clip { body: Arc::new(Body::Files(vec![r"C:\a.txt".into(), r"D:\b".into()])), pinned: true, ..t(7, "") }];
        let sealed = seal(&pack(&v), true).unwrap();
        assert!(!sealed.windows(3).any(|w| w == b"Xin"));
        let o = unpack(&seal(&sealed, false).unwrap());
        assert_eq!(o.iter().map(|c| (c.id, c.pinned)).collect::<Vec<_>>(), [(5, false), (6, false), (7, true)]);
        assert!(o.iter().zip(&v).all(|(a, b)| a.body.same(&b.body)));
        assert!(unpack(b"junk").is_empty() && unpack(&pack(&v)[..40]).len() == 1);
    }
    #[test]
    fn knows_links_and_colours() {
        let k = |s: &str| Body::Text(s.into()).kind();
        assert_eq!((k("https://a.vn/x"), k("see https://a.vn"), k("#0f8"), k("#12345")), (Kind::Link, Kind::Text, Kind::Color([0, 255, 136]), Kind::Text));
    }
    #[test]
    fn search_ignores_accents_and_puts_pins_first() {
        let mut v = vec![t(1, "Đơn hàng"), t(2, "https://a.vn/don"), t(3, "khác")];
        assert_eq!(find(&v, 0, "don"), [1, 2]);
        v[2].pinned = true;
        assert_eq!((find(&v, 0, ""), find(&v, 1, ""), find(&v, 3, "")), (vec![3, 1, 2], vec![3], vec![2]));
    }
    #[test]
    fn times_read_naturally() { assert_eq!((ago(5), ago(125), ago(7300), ago(200000)), ("Vừa xong".into(), "2 phút trước".into(), "2 giờ trước".into(), "2 ngày trước".into())); }
}
