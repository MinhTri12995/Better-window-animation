//! Pictures of windows, taken while they can still be seen and shown when they come back.
//! A program that was hidden needs a while to draw itself again, a fifth of a second or far more after a long time;
//! until then Windows shows an empty grey pane. The picture stands in for it. Pictures live in memory only and are never written anywhere.
use crate::{gfx::Image, guard, sys};
use std::{collections::HashMap, sync::mpsc::*, time::{Duration, Instant}};
use windows::Win32::{Foundation::*, Graphics::{Gdi::*, Imaging::*}, Storage::Xps::*, System::Com::{StructuredStorage::CreateStreamOnHGlobal, *}, UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*}};

const KEEP: usize = 14;
const NX: usize = 48;
const NY: usize = 32;

pub enum Ask {
    /// Picture this window now. The sender hears when it is done.
    Take(isize, Sender<()>),
    /// Just the picture, as it is.
    Now(isize, Box<dyn FnOnce(Option<Image>) + Send>),
    /// Keep a picture for later unless there is a fresh one.
    Refresh(isize),
    /// Give me the picture. For a window that is only covered: just if it has dropped its content, as browsers do then.
    Load(isize, Box<dyn FnOnce(Option<Image>) + Send>),
    /// Tell when the window has drawn itself again.
    Watch(isize, Box<dyn FnOnce() + Send>),
}

struct Shot { jpg: Vec<u8>, grid: Vec<[u8; 3]>, at: Instant }

/// The window as it looks, without the invisible border Windows adds for resizing.
fn capture(h: HWND) -> Option<Image> {
    unsafe {
        if IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() || IsHungAppWindow(h).as_bool() { return None; }
        let (mut r, f) = (RECT::default(), sys::frame_rect(h));
        GetWindowRect(h, &mut r).ok()?;
        let (w, hh) = (r.right - r.left, r.bottom - r.top);
        let (fw, fh) = (f.right - f.left, f.bottom - f.top);
        if fw < 40 || fh < 40 || w > 8000 || hh > 8000 { return None; }
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let dc = CreateCompatibleDC(None);
        let mut bits = std::ptr::null_mut();
        let b = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let mut out = None;
        if let Some(b) = b {
            let old = SelectObject(dc, b.into());
            // 2: PW_RENDERFULLCONTENT, the only way that also works for browsers and store apps
            if PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)).as_bool() && !IsIconic(h).as_bool() {
                let _ = GdiFlush();
                // an old program that knows nothing of scaling paints small, and Windows enlarges it on the screen only
                let (own, real) = (GetDpiForWindow(h) as i32, (sys::scale() * 96.0).round() as i32);
                if own > 0 && own < real {
                    let (sw, sh) = (w * own / real, hh * own / real);
                    let tmp = CreateCompatibleDC(None);
                    let mut from = std::ptr::null_mut();
                    if let Ok(t) = CreateDIBSection(Some(tmp), &bi, DIB_RGB_COLORS, &mut from, None, 0) {
                        let was = SelectObject(tmp, t.into());
                        std::ptr::copy_nonoverlapping(bits as *const u8, from as *mut u8, (w * hh * 4) as usize);
                        SetStretchBltMode(dc, HALFTONE);
                        let _ = StretchBlt(dc, 0, 0, w, hh, Some(tmp), 0, 0, sw, sh, SRCCOPY);
                        let _ = GdiFlush();
                        SelectObject(tmp, was);
                        let _ = DeleteObject(t.into());
                    }
                    let _ = DeleteDC(tmp);
                }
                let all = std::slice::from_raw_parts(bits as *const u8, (w * hh * 4) as usize);
                let (dx, dy) = ((f.left - r.left).max(0) as usize, (f.top - r.top).max(0) as usize);
                let (fw, fh) = ((fw as usize).min(w as usize - dx), (fh as usize).min(hh as usize - dy));
                let mut px = Vec::with_capacity(fw * fh * 4);
                for y in 0..fh { let a = ((y + dy) * w as usize + dx) * 4; px.extend_from_slice(&all[a..a + fw * 4]); }
                px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
                out = Some(Image { w: fw as u32, h: fh as u32, px });
            }
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
        out
    }
}

fn grid(i: &Image) -> Vec<[u8; 3]> {
    let (w, h) = (i.w as usize, i.h as usize);
    (0..NX * NY).map(|n| { let p = ((n / NX * 2 + 1) * h / (2 * NY) * w + (n % NX * 2 + 1) * w / (2 * NX)) * 4; [i.px[p], i.px[p + 1], i.px[p + 2]] }).collect()
}
fn variety(g: &[[u8; 3]]) -> usize { let mut v: Vec<_> = g.iter().map(|c| c.map(|x| x >> 4)).collect(); v.sort(); v.dedup(); v.len() }

/// Has the window drawn itself? It looks like its picture again, or at least about as lively: its content may have changed meanwhile.
pub fn drawn(now: &[[u8; 3]], was: &[[u8; 3]]) -> bool {
    let same = now.iter().zip(was).filter(|(a, b)| a.iter().zip(*b).all(|(x, y)| x.abs_diff(*y) < 28)).count();
    // almost all of a window can be plain background, so a high share is asked for
    same * 100 >= was.len() * 96 || variety(now) * 10 >= variety(was) * 7 && variety(now) > 6
}

pub fn pack(f: &IWICImagingFactory, i: &Image) -> Option<Vec<u8>> {
    let b = unsafe { f.CreateBitmapFromMemory(i.w, i.h, &GUID_WICPixelFormat32bppBGR, i.w * 4, &i.px).ok()? };
    encode(f, &b.into(), i.w, i.h, &GUID_ContainerFormatJpeg)
}
pub fn encode(f: &IWICImagingFactory, b: &IWICBitmapSource, w: u32, h: u32, kind: &windows::core::GUID) -> Option<Vec<u8>> {
    unsafe {
        let s = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let e = f.CreateEncoder(kind, std::ptr::null()).ok()?;
        e.Initialize(&s, WICBitmapEncoderNoCache).ok()?;
        let mut fr = None;
        e.CreateNewFrame(&mut fr, std::ptr::null_mut()).ok()?;
        let fr = fr?;
        fr.Initialize(None).ok()?;
        fr.SetSize(w, h).ok()?;
        let mut pf = GUID_WICPixelFormat24bppBGR;
        fr.SetPixelFormat(&mut pf).ok()?;
        fr.WriteSource(b, std::ptr::null()).ok()?;
        fr.Commit().ok()?;
        e.Commit().ok()?;
        let mut st = STATSTG::default();
        s.Stat(&mut st, STATFLAG_NONAME).ok()?;
        let mut v = vec![0u8; st.cbSize as usize];
        s.Seek(0, STREAM_SEEK_SET, None).ok()?;
        let mut n = 0;
        s.Read(v.as_mut_ptr() as _, v.len() as u32, Some(&mut n)).ok().ok()?;
        (n as usize == v.len()).then_some(v)
    }
}
pub fn unpack(f: &IWICImagingFactory, d: &[u8]) -> Option<Image> {
    unsafe {
        let s = f.CreateStream().ok()?;
        s.InitializeFromMemory(d).ok()?;
        let i = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
        pixels(f, &i.into())
    }
}
pub fn pixels(f: &IWICImagingFactory, i: &IWICBitmapSource) -> Option<Image> {
    unsafe {
        let v = f.CreateFormatConverter().ok()?;
        v.Initialize(i, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let (mut w, mut h) = (0, 0);
        v.GetSize(&mut w, &mut h).ok()?;
        let mut px = vec![0u8; (w * h * 4) as usize];
        v.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
        Some(Image { w, h, px })
    }
}

pub fn run(rx: Receiver<Ask>) {
    crate::sys::com();
    let Ok(f) = (unsafe { CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }) else { return };
    let mut all: HashMap<isize, Shot> = HashMap::new();
    'next: for a in rx {
        match a {
            Ask::Take(h, done) => {
                let i = capture(HWND(h as _));
                // the click waits for the picture, not for the packing
                let _ = done.send(());
                if let Some(i) = i { keep(&f, &mut all, h, &i); }
            }
            Ask::Now(h, to) => to(capture(HWND(h as _))),
            Ask::Refresh(h) => if guard::window(HWND(h as _)) { all.remove(&h); } else if all.get(&h).is_none_or(|s| s.at.elapsed() > Duration::from_secs(60)) { if let Some(i) = capture(HWND(h as _)) { keep(&f, &mut all, h, &i); } },
            Ask::Load(h, to) => {
                let blank = unsafe { IsIconic(HWND(h as _)).as_bool() } || all.contains_key(&h) && capture(HWND(h as _)).is_some_and(|i| variety(&grid(&i)) < 4);
                to(if blank { all.get(&h).and_then(|s| unpack(&f, &s.jpg)) } else { None })
            }
            Ask::Watch(h, done) => {
                let t = Instant::now();
                let mut before = 0;
                while t.elapsed() < Duration::from_millis(1500) {
                    if let Some(i) = capture(HWND(h as _)) {
                        let g = grid(&i);
                        let ok = match all.get(&h) {
                            Some(s) => drawn(&g, &s.grid),
                            // never seen before: there is something in it, and no more is being added
                            None => { let (v, b) = (variety(&g), before); before = v; v > 4 && v <= b + 1 }
                        };
                        if ok { done(); if !all.contains_key(&h) { keep(&f, &mut all, h, &i); } note(h, t); continue 'next; }
                    }
                    std::thread::sleep(Duration::from_millis(12));
                }
                note(h, t);
                crate::mark("drawn");
                done();
            }
        }
    }
}

/// Test builds note how long programs take to come back: the way to see which one is slow.
fn note(h: isize, t: Instant) {
    if !cfg!(debug_assertions) { return; }
    let p = crate::config::dir().join("returns.txt");
    let old = std::fs::read_to_string(&p).unwrap_or_default();
    let skip = old.lines().count().saturating_sub(199);
    let mut s: String = old.lines().skip(skip).map(|l| format!("{l}\n")).collect();
    s += &format!("{} drawn after {} ms\n", sys::proc_path(sys::pid_of(HWND(h as _))).map(|p| sys::file_name(&p)).unwrap_or_default(), t.elapsed().as_millis());
    let _ = std::fs::write(p, s);
}

fn keep(f: &IWICImagingFactory, all: &mut HashMap<isize, Shot>, h: isize, i: &Image) {
    if guard::window(HWND(h as _)) { all.remove(&h); return; }
    let g = grid(i);
    // an empty pane: a covered browser drops its content. That is what the picture is meant to hide
    if variety(&g) < 4 { return; }
    if let Some(jpg) = pack(f, i) { all.insert(h, Shot { jpg, grid: g, at: Instant::now() }); }
    all.retain(|&h, _| unsafe { IsWindow(Some(HWND(h as _))).as_bool() });
    while all.len() > KEEP { if let Some(o) = all.iter().min_by_key(|s| s.1.at).map(|s| *s.0) { all.remove(&o); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn page(k: usize) -> Vec<[u8; 3]> { (0..NX * NY).map(|n| [(n * 7 % 251) as u8, (n * k % 241) as u8, 90]).collect() }
    #[test]
    fn a_grey_pane_is_not_drawn_and_new_content_is() {
        let was = page(13);
        let mut blank = vec![[50, 50, 50]; NX * NY];
        assert!(!drawn(&blank, &was));
        blank[..NX].fill([0, 0, 0]);
        assert!(!drawn(&blank, &was));
        assert!(drawn(&was, &was) && drawn(&page(17), &was));
    }
    #[test]
    fn a_plain_window_counts_once_it_looks_the_same() {
        let mut was = vec![[30, 30, 30]; NX * NY];
        was[..200].fill([220, 220, 220]);
        assert!(!drawn(&vec![[30, 30, 30]; NX * NY], &was));
        assert!(drawn(&was, &was));
    }
    #[test]
    fn pictures_survive_packing() {
        crate::sys::com();
        let f: IWICImagingFactory = unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let px: Vec<u8> = (0..320 * 200).flat_map(|n| [(n % 320 / 2) as u8, (n / 320) as u8, 120, 255]).collect();
        let i = Image { w: 320, h: 200, px };
        let j = pack(&f, &i).unwrap();
        let o = unpack(&f, &j).unwrap();
        assert_eq!((o.w, o.h), (320, 200));
        assert!(j.len() < 20_000 && i.px.iter().zip(&o.px).all(|(a, b)| a.abs_diff(*b) < 16));
    }
}
