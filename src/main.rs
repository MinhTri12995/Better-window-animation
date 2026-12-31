#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Lumen: dock, menu bar, Launchpad, genie and automatic memory cleaning for Windows 11.
use crate::{focus::Mode, lang::tr};
mod bar; mod calendar; mod ai; mod alarm; mod ask; mod bells; mod bye; mod card; mod clip; mod clips; mod color; mod config; mod control; mod device; mod dock; mod fan; mod flight; mod focus; mod genie; mod gfx; mod guard; mod habit; mod help; mod install; mod island; mod lang; mod menu; mod modes; mod motion; mod music; mod net; mod pad; mod panel; mod prefs; mod ram; mod rows; mod sense; mod shot; mod startup; mod sys; mod tasks; mod times; mod view;

use bar::{Bar, Hit};
use config::{Config, Show};
use dock::{Dock, Kind};
use gfx::{Gfx, Image};
use pad::Pad;
use panel::{Act, Panel, View};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet, VecDeque}, rc::Rc, sync::mpsc::*, time::{Duration, Instant}};
use sys::{pw, wide, App};
use windows::{
    core::*,
    Win32::{
        Foundation::*, Graphics::{Dwm::DwmFlush, Gdi::HBRUSH}, Media::Audio::Endpoints::IAudioEndpointVolume,
        System::{Com::*, LibraryLoader::*, Power::SetSuspendState, Threading::*, WinRT::*},
        UI::{Accessibility::*, Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

/// Test builds note what happened when, on the clock the screen films use.
pub fn mark(what: &str) {
    if !cfg!(debug_assertions) { return; }
    use {std::io::Write, windows::Win32::System::Performance::*};
    let (mut t, mut f) = (0, 0);
    unsafe { let _ = QueryPerformanceCounter(&mut t); let _ = QueryPerformanceFrequency(&mut f); }
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(config::dir().join("marks.txt")) { let _ = writeln!(o, "{:.1} {what}", t as f64 * 1000.0 / f as f64); }
}

/// Notes what held up a picture, by the name of the step and in milliseconds, nothing else. Only while someone who
/// looks for a hitch has put an empty `slow.txt` into the data folder.
pub struct Laps { on: bool, from: Instant, l: Vec<(String, f32)>, out: String }
thread_local!(static LAPS: RefCell<Laps> = RefCell::new(Laps { on: config::dir().join("slow.txt").exists(), from: Instant::now(), l: vec![], out: String::new() }));
pub fn lap(what: impl FnOnce() -> String) {
    LAPS.with_borrow_mut(|p| if p.on {
        let ms = p.from.elapsed().as_secs_f32() * 1000.0;
        if ms > 1.0 { p.l.push((what(), ms)); }
        p.from = Instant::now();
    });
}
/// A picture is done: `late` tells how many were left out before it.
fn lap_end(late: f32) {
    LAPS.with_borrow_mut(|p| {
        if !p.on { return; }
        let all: f32 = p.l.iter().map(|x| x.1).sum();
        if all > 4.0 || late > 1.0 { p.out += &format!("{} late {late:.0} work {all:.1}:{}\n", sys::clock(), p.l.iter().map(|x| format!(" {} {:.1}", x.0, x.1)).collect::<String>()); }
        p.l.clear();
    });
}
fn lap_save() {
    LAPS.with_borrow_mut(|p| {
        if p.on && !p.out.is_empty() { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(config::dir().join("slow.txt")) { if f.metadata().is_ok_and(|m| m.len() < 300_000) { let _ = f.write_all(p.out.as_bytes()); } } p.out.clear(); }
        p.from = Instant::now();
    });
}

pub enum Ev { Msg(HWND, u32, usize, isize), Win(u32, HWND) }

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static CREATED: Cell<u32> = const { Cell::new(0) };
}

/// Window procedures only note what happened; the main loop acts on it, so nothing is ever re-entered.
fn push(e: Ev) {
    let first = QUEUE.with(|q| { let mut q = q.borrow_mut(); q.push_back(e); q.len() == 1 });
    if first { unsafe { let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0)); } }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE if WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32).contains(WS_EX_NOACTIVATE) => return LRESULT(MA_NOACTIVATE as isize),
        WM_CLOSE => { push(Ev::Msg(h, m, w.0, l.0)); return LRESULT(0); }
        // test runs name a window of their own to minimize or restore, so no real click is ever needed
        TEST_OPEN if cfg!(debug_assertions) => push(Ev::Msg(h, m, w.0, l.0)),
        TEST_TOGGLE | TEST_BYE if cfg!(debug_assertions) => push(Ev::Msg(h, m, w.0, l.0)),
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_CHAR | WM_KEYDOWN | WM_TIMER
        | WM_ACTIVATE | WM_DISPLAYCHANGE | WM_ENDSESSION | WM_CLIPBOARDUPDATE | WM_DPICHANGED | clip::OPEN | clip::VIEW | clip::ALT | SHOW => push(Ev::Msg(h, m, w.0, l.0)),
        _ if m == CREATED.get() && m != 0 => push(Ev::Msg(h, m, 0, 0)),
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

unsafe extern "system" fn winevent(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if obj != 0 || child != 0 || h.is_invalid() { return; }
    // titles change all the time, only the one in front is shown
    if ev == EVENT_OBJECT_NAMECHANGE && GetForegroundWindow() != h { return; }
    if ev >= EVENT_OBJECT_CREATE && GetAncestor(h, GA_ROOT) != h && ev != EVENT_OBJECT_DESTROY { return; }
    push(Ev::Win(ev, h));
}

fn window(name: PCWSTR, ex: WINDOW_EX_STYLE, x: i32, y: i32, w: i32, h: i32) -> Result<HWND> {
    unsafe {
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        CreateWindowExW(ex, w!("LumenWin"), name, WS_POPUP, x, y, w, h, None, None, Some(hi), None)
    }
}
/// A second start asks the running copy to show itself.
const SHOW: u32 = WM_APP + 12;
const TEST_TOGGLE: u32 = WM_APP + 9;
const TEST_OPEN: u32 = WM_APP + 11;
/// Pretends that the cursor rests on the close button of the window in `w`; with `l` = 1 that it is pressed.
const TEST_BYE: u32 = WM_APP + 13;
const TOOL: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOREDIRECTIONBITMAP.0);
const VIEW: WINDOW_EX_STYLE = WINDOW_EX_STYLE(TOOL.0 | WS_EX_NOACTIVATE.0 | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0);
const TOUCH: WINDOW_EX_STYLE = WINDOW_EX_STYLE(TOOL.0 | WS_EX_NOACTIVATE.0);

/// Launchpad is open and waits for its icons.
static HURRY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

enum Res { Face(isize, Option<Image>), Told(u32, std::result::Result<ask::Reply, String>), Pic(Option<ask::Pic>), Kinds(std::result::Result<Vec<(App, sense::Kind)>, String>), Look(std::result::Result<(color::Look, String), String>), Icon(String, Option<Image>), Apps(Vec<App>), Top(Vec<ram::Use>), Cleaned(ram::Outcome, bool), Starts(Vec<startup::Entry>, startup::Usage, Vec<String>), App(isize, u32, Option<App>), Drawn(isize), Slow(u8), Clip(clip::Got), Groups(std::result::Result<ai::Groups, String>), Tasks(Vec<ram::Task>), Fans(fan::Air), Device(control::State, Option<Option<Image>>), Song(Option<control::Song>, Option<Option<Image>>), Focus(Option<focus::Focus>) }
enum Req { Icon(String, i32), Apps, App(isize, u32), Slow }

/// The card that is open under the menu bar, next to the memory card.
enum Pop { Control(control::Control), Cal(calendar::Cal), Clips(clips::Clips), Tasks(Box<tasks::Tasks>), Bells(bells::Bells), Modes(modes::Modes), Prefs(Box<prefs::Prefs>) }
impl Pop { fn card(&mut self) -> &mut card::Card { match self { Pop::Control(c) => &mut c.card, Pop::Cal(c) => &mut c.card, Pop::Clips(c) => &mut c.card, Pop::Tasks(c) => &mut c.card, Pop::Bells(c) => &mut c.card, Pop::Modes(c) => &mut c.card, Pop::Prefs(c) => &mut c.card } } }

/// Radios, brightness and music. Starts with the first use and sleeps whenever the control center is closed.
fn devices(rx: Receiver<device::Ask>, out: Out) {
    crate::sys::com();
    let mut song = None;
    while let Ok(mut a) = rx.recv() {
        // a slider sends many values; only the newest counts
        let mut rest = vec![];
        for n in rx.try_iter() { if matches!((&a, &n), (device::Ask::Bright(_), device::Ask::Bright(_)) | (device::Ask::Read, _)) { a = n; } else { rest.push(n); } }
        for a in std::iter::once(a).chain(rest) {
            let (s, cover) = device::run(a, &song);
            song = s.song.clone();
            out.send(Res::Device(s, cover));
        }
    }
}

/// Results arrive over a channel plus a nudge to the main thread.
#[derive(Clone)]
struct Out { tx: Sender<Res>, tid: u32 }
impl Out { fn send(&self, r: Res) { let _ = self.tx.send(r); unsafe { let _ = PostThreadMessageW(self.tid, WM_NULL, WPARAM(0), LPARAM(0)); } } }

fn worker(rx: Receiver<Req>, out: Out, slow: bool) {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    for r in rx {
        // reading some two hundred icons is hard work the first time; spread it out, so nobody notices
        let t = Instant::now();
        let pace = slow && matches!(r, Req::Icon(..)) && !HURRY.load(std::sync::atomic::Ordering::Relaxed);
        out.send(match r { Req::Icon(l, px) => { let i = sys::icon(&l, px); Res::Icon(l, i) } Req::Apps => Res::Apps(sys::all_apps()),
            Req::App(h, pid) => Res::App(h, pid, sys::app_of(HWND(h as _))),
            Req::Slow => Res::Slow(sys::network()) });
        if pace { std::thread::sleep((t.elapsed() * 5).min(Duration::from_millis(600))); }
    }
}

struct Lumen {
    cfg: Config, g: Gfx, sw: i32, sh: i32, main: HWND,
    dock_view: HWND, dock_in: HWND, bar_h: HWND, genie_h: HWND,
    island: island::Island, isle_v: HWND, isle_in: HWND, isle: Option<[f32; 4]>, music: Option<Sender<music::Ask>>, focus: Option<focus::Focus>,
    dock: Dock, bar: Bar, pad: Option<Pad>, view: Option<view::View>, times: times::Times, film_end: Option<u64>, film_told: bool, film_pick: usize, taste: Option<Instant>, panel: Option<Panel>, pop: Option<Pop>, menu: Option<menu::Menu>, shut: bool, dev: Option<Sender<device::Ask>>, cover: Option<Rc<Image>>, genie: Option<genie::Genie>, stage: flight::Stage, bye: bye::Bye, bye_want: Option<(isize, RECT, Instant, Receiver<Option<Image>>)>, look: Option<(Instant, u32)>, sham: Option<isize>, alt: Option<Instant>, flight: Option<flight::Flight>, shots: Sender<shot::Ask>, taken: Option<(isize, Receiver<()>, Instant)>, down: Option<(HWND, Option<Receiver<()>>, Instant)>, busy: bool, near: bool, kinds: sense::Kinds, sensing: Option<(Instant, u64)>, auto: Option<Auto>, hush: Option<(u32, Mode)>, seen_for: u8, closing: Option<(Vec<(HWND, App)>, u8)>, closed: Vec<App>, watched: Option<(String, Instant)>, put_off: u8,
    /// The picture of the hidden window the cursor is over, ready to fly.
    pic: Option<(isize, windows::UI::Composition::CompositionDrawingSurface, i32, i32)>, coming: Option<(isize, Receiver<Option<Image>>)>, wanted: Option<(isize, Instant)>, front_at: u64,
    clips: Vec<clip::Clip>, clip_tx: Sender<clip::Ask>, back: HWND,
    alarms: Vec<alarm::Item>, banner: Option<bells::Banner>, meter: Option<Sender<()>>,
    apps: sys::Apps, rects: HashMap<isize, RECT>, front: HWND, before_pad: HWND, used: HashMap<String, Instant>,
    imgs: HashMap<String, Rc<Image>>, asked: HashSet<String>, list: Vec<App>, req: Sender<Req>, res: Receiver<Res>, out: Out,
    dirty: Option<Instant>, full: bool, peek: Option<Instant>, tick: u64, cpu: sys::Cpu, vol: Option<IAudioEndpointVolume>,
    native_off: Option<Instant>, urgent: Sender<Req>, cached: bool, left: usize, seen: Instant, soon: bool, cleaning: bool, last_clean: Option<Instant>, note: (String, String), waits: u64, usage: startup::Usage, habits: habit::Habits, groups: ai::Groups, asking: bool, snip: Option<(Instant, bool, String)>, starts: Vec<startup::Entry>, lean_note: (String, String), hist: Vec<f32>, area: (i32, i32, i32, i32), press: Option<(usize, f32)>, tracked: HashSet<isize>, quit: Option<bool>, pad_px: i32,
}

fn xy(l: isize) -> (f32, f32) { ((l & 0xffff) as u16 as i16 as f32, ((l >> 16) & 0xffff) as u16 as i16 as f32) }

impl Lumen {
    fn new() -> Result<Lumen> {
        unsafe {
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let s = sys::scale();
            let g = Gfx::new(s)?;
            let mut cfg = Config::load();
            lang::choose(&cfg.lang);
            if cfg.pins.is_none() { cfg.pins = Some(sys::default_pins()); cfg.save(); }
            let main = CreateWindowExW(WS_EX_TOOLWINDOW, w!("LumenMain"), w!("Lumen"), WS_POPUP, 0, 0, 0, 0, None, None, None, None)?;
            let vh = (dock::view_height(cfg.icon, cfg.zoom) * s).ceil() as i32;
            let dock_view = window(w!("Lumen dock"), VIEW, 0, sh - vh, sw, vh)?;
            let dock_in = window(w!("Lumen dock input"), TOUCH, 0, sh - 2, 10, 2)?;
            let bar_h = window(w!("Lumen bar"), TOUCH, 0, 0, sw, (bar::H * s).round() as i32)?;
            let genie_h = window(w!("Lumen genie"), VIEW, 0, 0, sw, sh)?;
            let fly_h = window(w!("Lumen flight"), VIEW, 0, 0, sw, sh)?;
            let left = ((sw as f32 - island::VW * s) / 2.0).round() as i32;
            let isle_v = window(w!("Lumen island"), VIEW, left, 0, (island::VW * s) as i32, (island::VH * s) as i32)?;
            let isle_in = window(w!("Lumen island input"), TOUCH, left, 0, 1, 1)?;
            let bye_h = window(w!("Lumen farewell"), VIEW, 0, 0, sw, sh)?;
            for h in [dock_view, genie_h, fly_h, isle_v, bye_h] { SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA)?; }
            let w = sw as f32 / s;
            let stage = flight::Stage::new(&g, fly_h)?;
            let bye = bye::Bye::new(&g, bye_h)?;
            let (shots, shot_rx) = channel();
            sys::spawn("shots", move || shot::run(shot_rx));
            let dock = Dock::new(&g, dock_view, w, &cfg)?;
            let bar = Bar::new(&g, bar_h, w)?;
            let island = island::Island::new(&g, isle_v)?;
            let (tx, res) = channel();
            let out = Out { tx, tid: GetCurrentThreadId() };
            // one worker for the dock, one for the long list of Launchpad icons
            let ((urgent, rx1), (req, rx2)) = (channel(), channel());
            for (rx, slow) in [(rx1, false), (rx2, true)] {
                let o = out.clone();
                sys::spawn(if slow { "slow" } else { "fast" }, move || { if slow { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); } worker(rx, o, slow) });
            }
            let (clip_tx, clip_rx) = channel();
            let (o, owner) = (out.clone(), main.0 as isize);
            sys::spawn("clips", move || clip::run(owner, clip_rx, |g| o.send(Res::Clip(g))));
            let _ = clip_tx.send(clip::Ask::Load);
            let _ = windows::Win32::System::DataExchange::AddClipboardFormatListener(main);
            clip::listen(main);
            let mut l = Lumen {
                cfg, g, sw, sh, main, dock_view, dock_in, bar_h, genie_h, island, isle_v, isle_in, isle: None, music: None, focus: focus::Focus::resume(), dock, bar, pad: None, view: None, times: times::Times::load(), film_end: None, film_told: false, film_pick: 0, taste: None, panel: None, pop: None, menu: None, shut: false, dev: None, cover: None, genie: None, stage, bye, bye_want: None, look: None, sham: None, alt: None, flight: None, shots, taken: None, down: None, busy: false, near: false, kinds: sense::Kinds::load(), sensing: None, auto: None, hush: None, seen_for: 0, closing: None, closed: vec![], watched: None, put_off: 0, pic: None, coming: None, wanted: None, front_at: 0, clips: vec![], clip_tx, back: HWND::default(), alarms: alarm::load(), banner: None, meter: None,
                apps: Default::default(), rects: Default::default(), front: HWND::default(), before_pad: HWND::default(), used: Default::default(),
                imgs: Default::default(), asked: Default::default(), list: vec![], req, res, out, native_off: None, urgent, cached: false, left: 0, seen: Instant::now() + Duration::from_secs(2), soon: false,
                dirty: None, full: false, peek: None, tick: 0, cpu: Default::default(), vol: sys::endpoint(),
                cleaning: false, last_clean: None, note: notes().0, waits: 1, usage: startup::Usage::load(), habits: habit::Habits::load(), groups: ai::Groups::load(), asking: false, snip: None, starts: vec![], lean_note: notes().1, hist: vec![], area: Default::default(), press: None, tracked: Default::default(), quit: None,
                pad_px: pad::icon_px(s),
            };
            l.apply();
            sys::hide_taskbar();
            l.dock_edges(true);
            l.wear();
            color::undo();
            if l.mode() == Some(Mode::Film) { l.paint_film(); }
            l.front_changed();
            l.refresh();
            l.numbers();
            l.layer();
            let _ = l.req.send(Req::Apps);
            let _ = l.urgent.send(Req::Slow);
            let tell = l.urgent.clone();
            sys::on_network(move || { let _ = tell.send(Req::Slow); });
            SetTimer(Some(main), 1, 1000, None);
            for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND), (EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTURESTART),
                (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE), (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)] {
                SetWinEventHook(a, b, None, Some(winevent), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            }
            Ok(l)
        }
    }

    fn dock_edges(&self, new: bool) {
        let px = |d: f32| (d * self.g.s).round() as i32;
        sys::appbar(self.bar_h, new, ABE_TOP, px(bar::H), self.sw, self.sh);
        sys::appbar(self.dock_in, new, ABE_BOTTOM, if self.cfg.autohide { 0 } else { px(dock::reserve(self.cfg.icon)) }, self.sw, self.sh);
    }

    fn layer(&self) {
        unsafe {
            for h in [self.dock_view, self.dock_in, self.bar_h, self.isle_v, self.isle_in] {
                if h == self.isle_in && self.isle.is_none() { continue; }
                let _ = ShowWindow(h, if self.full { SW_HIDE } else { SW_SHOWNA });
                if !self.full { let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            }
        }
    }

    // ---- state of the desktop ----

    fn remember(&mut self, h: HWND) {
        if unsafe { !IsIconic(h).as_bool() && IsWindowVisible(h).as_bool() } {
            let r = sys::frame_rect(h);
            if r.right > r.left && r.left > -30000 { self.rects.insert(h.0 as isize, r); }
        }
    }

    fn front_changed(&mut self) {
        let h = unsafe { GetForegroundWindow() };
        self.check_full(h);
        if h.is_invalid() || sys::pid_of(h) == unsafe { GetCurrentProcessId() } { return; }
        if self.front != h && self.cfg.genie && !self.plain() && self.flight.is_none() && sys::is_app_window(self.front) { let _ = self.shots.send(shot::Ask::Refresh(self.front.0 as isize)); }
        if self.front != h { self.front_at = self.tick; }
        self.front = h;
        if sys::is_app_window(h) {
            self.remember(h);
            if let Some(p) = sys::proc_path(sys::pid_of(h)) { if self.usage.saw(&p) { self.usage.save_later(); } self.used.insert(sys::file_name(&p), Instant::now()); }
            self.front_name();
            if self.cfg.habits { if let Some(a) = self.app(h) { self.habits.saw(&a); } }
        } else if matches!(sys::class_of(h).as_str(), "Progman" | "WorkerW") {
            (self.bar.info.app, self.bar.info.title) = (tr("Màn hình nền", "Desktop").into(), String::new());
        }
        self.bar.draw(&self.g);
        self.dirty.get_or_insert_with(Instant::now);
    }

    fn front_name(&mut self) {
        let h = self.front;
        self.bar.info.app = self.app(h).map(|a| a.name).unwrap_or_default();
        self.bar.info.title = sys::title_of(h);
        if self.bar.info.title == self.bar.info.app { self.bar.info.title.clear(); }
        self.bar.draw(&self.g);
    }

    /// The app of a window if known; otherwise a worker finds out and the dock follows.
    fn app(&mut self, h: HWND) -> Option<App> {
        match self.apps.get(h) {
            Some(a) => a,
            None => { let _ = self.urgent.send(Req::App(h.0 as isize, sys::pid_of(h))); None }
        }
    }

    fn check_full(&mut self, h: HWND) {
        let f = sys::is_fullscreen(h, self.sw, self.sh);
        if f != self.full { self.full = f; self.layer(); }
        clip::KEY.store(self.cfg.win_v && !self.full, std::sync::atomic::Ordering::Relaxed); clip::VIEW_KEY.store(self.cfg.win_tab && !self.full, std::sync::atomic::Ordering::Relaxed);
    }

    fn refresh(&mut self) {
        self.dirty = None;
        let w = sys::app_windows();
        self.apps.prune(&w);
        self.rects.retain(|k, _| w.iter().any(|h| h.0 as isize == *k));
        let open: Vec<(HWND, App)> = w.iter().filter_map(|&h| Some((h, self.app(h)?))).collect();
        let _ = self.dock.sync(&self.g, &open, self.front);
        self.want_dock_icons();
    }

    fn want_dock_icons(&mut self) {
        let px = self.dock.icon_px(&self.g).max(self.pad_px);
        for l in self.dock.missing_icons() {
            if let Some(im) = self.imgs.get(&l).cloned() { self.dock.set_icon(&self.g, &l, Some(&im)); }
            else if self.asked.insert(format!("dock {l}")) { let _ = self.urgent.send(Req::Icon(l, px)); }
        }
    }

    fn numbers(&mut self) {
        let m = sys::memory();
        let i = &mut self.bar.info;
        i.ram = (m.0 * 100.0).round() as u8;
        i.ram_gb = format!("{:.1} GB", m.1);
        self.hist.push(m.0);
        if self.hist.len() > 90 { self.hist.remove(0); }
        i.cpu = (self.cpu.read() * 100.0).round() as u8;
        i.bat = sys::battery();
        i.clock = sys::clock();
        i.cleaning = self.cleaning;
        i.show = self.cfg.bar;
        self.read_volume();
        self.bar.draw(&self.g);
    }

    fn turn_volume(&mut self, up: bool) {
        if let Some(v) = &self.vol { unsafe {
            if let Ok(a) = v.GetMasterVolumeLevelScalar() { let _ = v.SetMasterVolumeLevelScalar((a + if up { 0.02 } else { -0.02 }).clamp(0.0, 1.0), std::ptr::null()); let _ = v.SetMute(false, std::ptr::null()); }
        } }
        self.read_volume();
    }

    fn read_volume(&mut self) {
        self.bar.info.vol = self.vol.as_ref().and_then(|v| unsafe {
            if v.GetMute().ok()?.as_bool() { return Some(0); }
            Some((v.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u8)
        });
    }

    fn second(&mut self) {
        self.ring();
        self.quiet();
        self.count();
        if self.genie.is_some() || self.flight.is_some() { return; }
        self.sense();
        // the figures can wait until a movement is over, though not for ever
        if self.busy && self.put_off < 2 { self.put_off += 1; return; }
        self.put_off = 0;
        self.tick += 1;
        // nobody there: the bar needs no fresh numbers every other second, only the right time
        let away = sys::idle() > Duration::from_secs(60);
        // Windows tells when the network changes; this look is for the case that it forgets. The speaker may be another one by now
        if self.tick.is_multiple_of(60) { let _ = self.urgent.send(Req::Slow); }
        if self.tick.is_multiple_of(10) && !away { self.vol = sys::endpoint(); }
        // many programs draw their own minimize button, which nobody can watch, so pictures are taken ahead of time
        if self.cfg.genie && !self.plain() && !away {
            if self.tick == 3 { for h in sys::app_windows() { if unsafe { !IsIconic(h).as_bool() } { let _ = self.shots.send(shot::Ask::Refresh(h.0 as isize)); } } }
            if (self.tick - self.front_at == 2 || self.tick.is_multiple_of(20)) && sys::is_app_window(self.front) { let _ = self.shots.send(shot::Ask::Refresh(self.front.0 as isize)); }
        }
        // should Windows ever swallow a "mouse left", the dock must not stay open
        let mut c = POINT::default();
        if !cfg!(debug_assertions) && self.dock.cursor.is_some() && self.press.is_none() && unsafe { GetCursorPos(&mut c).is_ok() } {
            let a = self.area;
            if c.x < a.0 || c.x >= a.0 + a.2 || c.y < a.1 { self.dock.cursor = None; self.dock.wake(); }
        }
        if self.genie.is_none() { self.native_resume(false); }
        if self.tick.is_multiple_of(if away || self.mode() == Some(Mode::Game) { 10 } else { 2 }) || self.cleaning { self.numbers(); }
        let fg = unsafe { GetForegroundWindow() };
        self.check_full(fg);
        if self.tick.is_multiple_of(4) && !away { for h in sys::app_windows() { self.remember(h); } }
        if let Some(p) = &mut self.panel {
            if self.tick.is_multiple_of(3) && !p.card.closing { self.ask_top(); }
            self.draw_panel();
        }
        self.feed_pop();
        let page = match &self.pop { Some(Pop::Control(c)) if c.drag.is_none() => Some(c.page()), _ => None };
        if let (Some(p), 0) = (page, self.tick % 2) {
            self.ask_device(match p { None => device::Ask::Read, Some(control::Page::Wifi) => device::Ask::Nets { look: self.tick.is_multiple_of(16) }, Some(control::Page::Bt) => device::Ask::Devices });
        }
        // the Windows taskbar comes back on its own now and then
        match self.peek {
            Some(t) => {
                let c = sys::class_of(fg);
                let there = ["Shell_TrayWnd", "TopLevelWindowForOverflowXamlIsland", "XamlExplorerHostIslandWindow", "NotifyIconOverflowWindow", "#32768"].contains(&c.as_str());
                if there { self.peek = Some(Instant::now()); }
                else if t.elapsed() > Duration::from_millis(2500) { self.peek = None; sys::hide_taskbar(); self.layer(); }
            }
            None => if sys::taskbar_visible() { sys::hide_taskbar(); }
        }
        let mode = self.mode().is_some_and(Mode::away);
        if self.cfg.ram_auto && !mode && self.tick.is_multiple_of(5) && !self.cleaning && self.tick > 1200 {
            let due = self.last_clean.is_none_or(|t| t.elapsed().as_secs() >= self.cfg.ram_cooldown_s * self.waits);
            if due && sys::memory().0 * 100.0 >= self.cfg.ram_threshold as f32 { self.clean(true, false, None); }
        }
        // two minutes after the start, then once an hour
        if self.tick % 3600 == 120 && !mode { self.ask_starts(self.cfg.lean); }
    }

    /// `deep` adds the part that needs an administrator: a short-lived second copy, and Windows asks first.
    fn clean(&mut self, auto: bool, deep: bool, only: Option<String>) {
        if self.cleaning { return; }
        self.cleaning = true;
        self.last_clean = Some(Instant::now());
        let front = sys::proc_path(sys::pid_of(self.front)).map(|p| sys::file_name(&p)).unwrap_or_default();
        let j = ram::Job { front, used: self.used.clone(), keep: self.cfg.ram_keep.clone(), auto, deep, only };
        let out = self.out.clone();
        sys::spawn("job", move || {
            let (was, _, _, start) = sys::memory();
            let refused = j.deep && !sys::run_as_admin("--deep-clean");
            let gain = || (sys::memory().3 as i64 - start as i64).max(0);
            let mut r = ram::clean(&j);
            (r.was, r.refused) = (was, refused);
            if j.deep { r.freed = gain(); if !refused { r.apps.push((tr("bộ đệm Windows", "Windows cache").into(), 0)); } }
            out.send(Res::Cleaned(r.clone(), auto));
            // look again once the programs had time to take back what they need
            std::thread::sleep(Duration::from_secs(20));
            (r.held, r.is) = (Some(gain()), sys::memory().0);
            out.send(Res::Cleaned(r, auto));
        });
        self.numbers();
        self.draw_panel();
    }

    /// Reads the apps that start with Windows; `lean` also turns off those nobody opens.
    fn ask_starts(&mut self, lean: bool) {
        self.usage.new_day();
        // without the Start menu list store apps would be missing
        if self.list.is_empty() { return; }
        let (out, apps, mut u) = (self.out.clone(), self.list.clone(), self.usage.clone());
        sys::spawn("job", move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
            let mut l = startup::list(&apps, &u);
            let off = if lean { startup::lean(&mut l, &mut u) } else { vec![] };
            out.send(Res::Starts(l, u, off));
        });
    }

    fn row_menu(&mut self, n: usize) {
        let Some(u) = self.panel.as_ref().and_then(|p| p.top.get(n).cloned()) else { return };
        let keep = self.cfg.ram_keep.contains(&u.exe);
        let mut m = vec![(11, tr("Dọn riêng app này", "Clean only this app").to_string(), false), (12, tr("Không bao giờ dọn app này", "Never clean this app").into(), keep)];
        if ram::may_end(&u.exe, &u.path) {
            m.push((0, String::new(), false));
            if !u.hidden { m.push((13, tr("Đóng app", "Close app").into(), false)); }
            m.push((14, tr("Tắt hẳn…", "End it…").into(), false));
        }
        self.popup(menu::For::Row(n, u), &m);
    }

    fn row_chosen(&mut self, c: usize, n: usize, u: ram::Use) {
        match c {
            11 => self.clean(false, false, Some(u.exe)),
            12 => {
                if self.cfg.ram_keep.contains(&u.exe) { self.cfg.ram_keep.retain(|k| *k != u.exe); } else { self.cfg.ram_keep.push(u.exe); }
                self.cfg.save();
                self.draw_panel();
            }
            // the list may have changed order since
            13 => { let n = self.panel.as_ref().and_then(|p| p.top.iter().position(|t| t.exe == u.exe)).unwrap_or(n); self.panel_act(Act::Close(n)); }
            14 => self.end_app(u),
            _ => {}
        }
    }

    fn end_app(&mut self, u: ram::Use) {
        let Some(h) = self.panel.as_ref().map(|p| p.card.h) else { return };
        let t = wide(&say!("Tắt hẳn {}?\n\nNhững gì chưa lưu trong app này sẽ mất.", "End {}?\n\nAnything not saved in it will be lost.", u.title));
        if unsafe { MessageBoxW(Some(h), pw(&t), w!("Lumen"), MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2 | MB_TOPMOST) } != IDOK { return; }
        let n = ram::end(&u.exe);
        self.note = if n > 0 { (say!("Đã tắt hẳn {}", "Ended {}", u.title), say!("Trả lại khoảng {}", "About {} given back", ram::size(u.bytes))) } else { (say!("Windows không cho tắt {}", "Windows did not allow ending {}", u.title), tr("App này chạy với quyền quản trị", "It runs as administrator").into()) };
        self.ask_top();
        self.draw_panel();
    }

    fn ask_top(&self) { let out = self.out.clone(); sys::spawn("top", move || out.send(Res::Top(ram::top(5)))); }

    fn results(&mut self) {
        while let Ok(r) = self.res.try_recv() {
            match r {
                Res::Icon(l, im) => {
                    let im = im.map(Rc::new);
                    self.dock.set_icon(&self.g, &l, im.as_ref());
                    if let Some(im) = im {
                        if let Some(p) = &mut self.pad { p.set_icon(&self.g, &l, &im); }
                        self.imgs.insert(l, im);
                        if let Some(Pop::Tasks(c)) = &mut self.pop { c.dirty = true; }
                    }
                    // the first run is done collecting: keep the icons for next time
                    if self.left > 0 { self.left -= 1; if self.left == 0 { sys::save_icons(self.pad_px, &self.list, &self.imgs); } }
                }
                Res::Apps(a) => if self.pad.is_none() {
                    self.list = a;
                    if self.cfg.habits { self.habits.begin(&self.list); }
                    if self.imgs.is_empty() || !self.cached { self.cached = true; for (l, im) in sys::load_icons(self.pad_px) { self.imgs.entry(l).or_insert_with(|| Rc::new(im)); } }
                    for l in self.list.iter().map(|a| a.launch.clone()) {
                        if !self.imgs.contains_key(&l) && self.asked.insert(l.clone()) { self.left += 1; let _ = self.req.send(Req::Icon(l, self.pad_px)); }
                    }
                }
                Res::App(h, pid, a) => { self.apps.learn(h, pid, a); self.dirty.get_or_insert_with(Instant::now); if self.front.0 as isize == h { self.front_name(); if self.cfg.habits { if let Some(a) = self.app(self.front) { self.habits.saw(&a); } } } }
                Res::Groups(r) => {
                    self.asking = false;
                    match r {
                        Ok(g) => {
                            ai::tell(say!("Xong lúc {}, {} nhóm", "Done at {}, {} groups", sys::time(), g.names.len()));
                            g.save();
                            self.groups = g;
                            self.cfg.order = 1;
                            self.cfg.save();
                            if let Some(p) = &mut self.pad { p.order(&self.g, 1); p.groups(&self.g, self.groups.clone().shield(&self.list)); }
                        }
                        Err(e) => ai::tell(e),
                    }
                    if let Some(Pop::Prefs(c)) = &mut self.pop { c.dirty = true; }
                }
                Res::Drawn(h) => if let Some(f) = self.flight.as_mut().filter(|f| f.src.0 as isize == h) { f.drawn(); },
                Res::Slow(n) => { self.bar.info.net = n; self.bar.draw(&self.g); }
                Res::Clip(g) => match g {
                    clip::Got::All(v) => { let new = std::mem::replace(&mut self.clips, v); for c in new.into_iter().rev() { clip::add(&mut self.clips, c); } self.clips_changed(false); }
                    clip::Got::New(c) if !self.cfg.clip_pics && matches!(*c.body, clip::Body::Image { .. }) => self.clips_changed(true),
                    clip::Got::New(c) => { clip::add(&mut self.clips, c); self.clips_changed(true); }
                    clip::Got::Ready(ok) => if ok && !self.back.is_invalid() { let h = std::mem::take(&mut self.back); sys::to_front(h); clip::paste_into(h); },
                },
                Res::Song(s, art) => if self.music.is_some() { self.island.music(&self.g, s, art.map(|a| a.map(Rc::new))); }
                Res::Face(h, i) => if let (Some(v), Some(i)) = (&mut self.view, i) { v.picture(&self.g, h, &i); },
                Res::Told(no, r) => if let Some(p) = &mut self.pad { p.told(&self.g, no, r); },
                Res::Pic(i) => {
                    // back from the snipping tool
                    if let Some((_, _, q)) = self.snip.take() {
                        if self.pad.is_none() { self.toggle_pad(); if let Some(p) = &mut self.pad { sys::to_front(p.h); p.query = q; } }
                    }
                    if let Some(p) = &mut self.pad { p.picture(&self.g, i); }
                }
                Res::Kinds(r) => match r {
                    Ok(l) => { self.kinds.learn(&l); self.sensing = Some((Instant::now(), 20)); }
                    // no key, no network: not again at once
                    Err(_) => self.sensing = Some((Instant::now(), 900)),
                },
                Res::Look(r) => if let (Ok((k, why)), Some(Mode::Film), false) = (r, self.mode(), self.cfg.film_own) {
                    if color::show(Some(k)) && !why.is_empty() { self.island.say(tr("Màu cho phim này", "Colours for this one").into(), why); }
                },
                Res::Focus(f) => match f {
                    Some(f) => {
                        let (a, b) = f.says();
                        // room for the game, once; later cleanings would only make it stutter
                        let m = f.mode;
                        self.focus = Some(f);
                        if m == Mode::Game { self.make_room(); self.clean(true, false, None); }
                        if m == Mode::Film { self.paint_film(); }
                        self.wear();
                        self.quiet();
                        self.island.say(a, b);
                    }
                    None => { self.auto = None; self.wear(); self.island.quiet(None); self.island.say(tr("Chưa tắt được thông báo", "Could not turn notifications off").into(), tr("Windows không cho đổi", "Windows did not allow it").into()) }
                }
                Res::Tasks(t) => {
                    let (cpu, ram) = (self.bar.info.cpu as f32 / 100.0, sys::memory().0);
                    if let Some(Pop::Tasks(c)) = &mut self.pop {
                        c.feed(t, cpu, ram);
                        for l in c.icons() { if !self.imgs.contains_key(&l) && self.asked.insert(format!("top {l}")) { let _ = self.urgent.send(Req::Icon(l, self.pad_px)); } }
                    }
                }
                Res::Fans(f) => if let Some(Pop::Tasks(c)) = &mut self.pop { c.air(f); }
                Res::Device(s, cover) => {
                    if let Some(im) = cover { self.cover = im.map(Rc::new); }
                    if let Some(Pop::Control(c)) = &mut self.pop {
                        // while the hand is on a slider its own value is the newer one
                        let bright = if c.drag.is_some() { c.st.bright } else { s.bright };
                        // lists come only when asked for; until then the last ones stand
                        let refused = if s.nets.is_some() { false } else { s.refused || c.st.refused };
                        let s = control::State { bright, refused, nets: s.nets.clone().or(c.st.nets.take()), devs: s.devs.clone().or(c.st.devs.take()), ..s };
                        if s.nets.iter().flatten().any(|n| n.on && Some(&n.name) == c.joining.as_ref()) { c.joining = None; }
                        if c.st != s || c.cover.as_ref().map(Rc::as_ptr) != self.cover.as_ref().map(Rc::as_ptr) { (c.st, c.cover, c.dirty) = (s, self.cover.clone(), true); }
                    }
                }
                Res::Top(t) => if let Some(p) = &mut self.panel { p.top = t; self.want_top_icons(); self.draw_panel(); }
                Res::Starts(l, u, off) => {
                    self.starts = l;
                    // the main thread may have noted newer uses meanwhile
                    self.usage.merge(u);
                    self.usage.save();
                    if !off.is_empty() { self.lean_note = (say!("Đã tự tắt: {}", "Turned off: {}", off.join(", ")), tr("Lâu rồi bạn không mở. Gạt lại nếu vẫn cần", "Not opened for a while. Flip back if needed").into()); }
                    self.want_top_icons();
                    self.draw_panel();
                }
                Res::Cleaned(o, auto) => {
                    self.cleaning = false;
                    if let (true, Some(h)) = (auto, o.held) { self.waits = ram::next_wait(self.waits, h); }
                    self.note = result(&o, auto, &sys::time());
                    self.numbers();
                    self.ask_top();
                    self.draw_panel();
                }
            }
        }
    }

    // ---- Launchpad and memory card ----

    fn draw_panel(&mut self) {
        if let Some(p) = &mut self.panel {
            p.draw(&self.g, &View { split: ram::split(), hist: &self.hist, auto: self.cfg.ram_auto, limit: self.cfg.ram_threshold, cleaning: self.cleaning, note: (&self.note.0, &self.note.1), starts: &self.starts, lean: self.cfg.lean, lean_note: (&self.lean_note.0, &self.lean_note.1), keep: &self.cfg.ram_keep, imgs: &self.imgs });
        }
    }

    fn want_top_icons(&mut self) {
        let l: Vec<String> = self.panel.iter().flat_map(|p| p.top.iter().map(|u| u.path.clone())).chain(self.starts.iter().map(|e| e.icon.clone())).collect();
        for l in l { if !self.imgs.contains_key(&l) && self.asked.insert(format!("top {l}")) { let _ = self.urgent.send(Req::Icon(l, self.pad_px)); } }
    }

    fn panel_act(&mut self, a: Act) {
        match a {
            Act::Clean => self.clean(false, false, None),
            Act::Deep => self.clean(false, true, None),
            Act::Auto => self.setting(23),
            Act::Less | Act::More => {
                let n = self.cfg.ram_threshold as i32 + if a == Act::More { 5 } else { -5 };
                self.cfg.ram_threshold = n.clamp(50, 95) as u32;
                self.cfg.save();
                self.draw_panel();
            }
            Act::Close(n) => {
                let Some(u) = self.panel.as_ref().and_then(|p| p.top.get(n)).cloned() else { return };
                if !ask_close(&u.exe) {
                    if ram::may_end(&u.exe, &u.path) { return self.end_app(u); }
                    self.note = (say!("{} thuộc về Windows", "{} is part of Windows", u.title), tr("Tắt nó có thể làm máy lỗi nên Lumen để yên", "Ending it could break things, so Lumen won't").into());
                } else {
                    self.note = (say!("Đã yêu cầu đóng {}", "Asked {} to close", u.title), String::new());
                }
                self.draw_panel();
            }
            Act::Row(n) => self.row_menu(n),
            Act::Page(b) => { if let Some(p) = &mut self.panel { p.starts = b; p.scroll = 0; } if b { self.ask_starts(false); } self.draw_panel(); }
            Act::Lean => {
                self.cfg.lean ^= true;
                self.cfg.save();
                if self.cfg.lean { self.ask_starts(true); }
                self.draw_panel();
            }
            Act::Switch(n) => {
                let n = n + self.panel.as_ref().map_or(0, |p| p.scroll);
                let Some(e) = self.starts.get_mut(n) else { return };
                let on = !e.on;
                self.lean_note = if e.set(on) { self.usage.wanted(e, on); (format!("{} {}", if on { tr("Đã bật lại", "Turned on:") } else { tr("Đã tắt", "Turned off:") }, e.name), if on { tr("App sẽ tự mở cùng Windows", "It opens with Windows again") } else { tr("Từ lần mở máy sau, app chỉ chạy khi bạn mở", "From the next start it runs only when opened") }.into()) }
                    else { (say!("Windows không cho đổi {}", "Windows did not allow changing {}", e.name), String::new()) };
                self.draw_panel();
            }
        }
    }

    fn toggle_panel(&mut self) {
        if let Some(p) = &mut self.panel { p.card.closing = true; return; }
        let Some((hw, x)) = self.card_window(w!("Lumen RAM"), panel::H, Hit::Ram) else { return };
        if let Ok(p) = Panel::new(&self.g, hw, x) {
            self.panel = Some(p);
            self.draw_panel();
            self.ask_top();
            self.show_card(hw);
        }
    }

    /// A window for a card under one of the bar's buttons, and where the card grows from.
    fn card_window(&self, name: PCWSTR, height: f32, under: Hit) -> Option<(HWND, f32)> { self.wide_window(name, card::W, height, under) }
    fn wide_window(&self, name: PCWSTR, wide: f32, height: f32, under: Hit) -> Option<(HWND, f32)> {
        let s = self.g.s;
        let (w, h) = (wide + 2.0 * card::M, height + 2.0 * card::M);
        let at = self.bar.left_of(under);
        let x = (at - 120.0).min(self.sw as f32 / s - w + 4.0).max(-4.0);
        Some((window(name, TOOL, (x * s) as i32, ((bar::H - 6.0) * s) as i32, (w * s) as i32, (h * s) as i32).ok()?, (at + 20.0 - x).clamp(0.0, w)))
    }

    fn show_card(&self, h: HWND) {
        unsafe {
            // test runs must not take the keyboard from the user
            if cfg!(debug_assertions) && std::env::var_os("LUMEN_DATA").is_some() { let _ = ShowWindow(h, SW_SHOWNA); }
            else { let _ = ShowWindow(h, SW_SHOW); let _ = SetForegroundWindow(h); }
        }
    }

    // ---- control center and calendar ----

    /// Makes room for another card. True when the open one was the one asked for, which then closes.
    fn leave_pop(&mut self, same: impl Fn(&Pop) -> bool) -> bool {
        let Some(mut p) = self.pop.take() else { return false };
        if same(&p) && !p.card().closing { p.card().closing = true; self.pop = Some(p); return true; }
        let h = p.card().h;
        self.meter = None;
        drop(p);
        unsafe { let _ = DestroyWindow(h); }
        false
    }

    // ---- task manager ----

    fn toggle_tasks(&mut self) {
        if self.leave_pop(|p| matches!(p, Pop::Tasks(_))) { return; }
        let Some((h, x)) = self.wide_window(w!("Lumen tasks"), tasks::W, tasks::H, if self.cfg.shows(Show::Cpu) { Hit::Cpu } else { Hit::Logo }) else { return };
        let Ok(c) = tasks::Tasks::new(&self.g, h, x) else { unsafe { let _ = DestroyWindow(h); } return };
        self.pop = Some(Pop::Tasks(Box::new(c)));
        // the measuring thread lives as long as the card
        let ((tx, rx), out) = (channel::<()>(), self.out.clone());
        sys::spawn("meter", move || { let mut m = ram::Meter::default(); out.send(Res::Tasks(m.read())); std::thread::sleep(Duration::from_millis(350)); out.send(Res::Tasks(m.read()));
            crate::sys::com();
            let (mut fans, f) = fan::Reader::find();
            out.send(Res::Fans(f));
            for _ in rx { out.send(Res::Tasks(m.read())); out.send(Res::Fans(fans.read())); } });
        self.meter = Some(tx);
        self.show_card(h);
    }

    fn task_act(&mut self, a: tasks::Act) {
        let Some(Pop::Tasks(c)) = &mut self.pop else { return };
        let Some(a) = c.act(a) else { return };
        if a == tasks::Act::Windows { c.card.closing = true; return sys::open("taskmgr.exe", ""); }
        let Some(t) = c.chosen().cloned() else { return };
        match a {
            tasks::Act::Quit if t.open => c.note = { ask_close(&t.exe); say!("Đã yêu cầu {} đóng lại", "Asked {} to close", t.title) },
            tasks::Act::End if t.may_end => c.note = if ram::end(&t.exe) > 0 { say!("Đã tắt hẳn {}, trả lại {}", "Ended {}, {} given back", t.title, ram::size(t.bytes)) } else { say!("Windows không cho tắt {}", "Windows did not allow ending {}", t.title) },
            tasks::Act::Trim if t.may_end => { c.note = say!("Đang dọn {}, RAM sẽ giảm sau vài giây", "Cleaning {}, memory drops in a few seconds", t.title); self.clean(false, false, Some(t.exe)); }
            tasks::Act::Folder if !t.path.is_empty() => { c.card.closing = true; return sys::open("explorer.exe", &format!("/select,\"{}\"", t.path)); }
            _ => return,
        }
        if let Some(Pop::Tasks(c)) = &mut self.pop { (c.sel, c.dirty) = (None, true); }
        if let Some(m) = &self.meter { let _ = m.send(()); }
    }

    // ---- alarms ----

    fn toggle_bells(&mut self) {
        if self.leave_pop(|p| matches!(p, Pop::Bells(_))) { return; }
        let Some((h, x)) = self.card_window(w!("Lumen alarms"), bells::H, if self.cfg.shows(Show::Bell) { Hit::Bell } else { Hit::Clock }) else { return };
        let Ok(c) = bells::Bells::new(&self.g, h, x) else { unsafe { let _ = DestroyWindow(h); } return };
        self.pop = Some(Pop::Bells(c));
        self.show_card(h);
    }

    fn alarms_changed(&mut self) {
        alarm::save(&self.alarms);
        alarm::wake_at(self.alarms.iter().filter(|a| a.on).map(|a| a.next).min());
        if let Some(Pop::Bells(c)) = &mut self.pop { c.dirty = true; }
        self.next_bell();
    }

    /// Shows in the bar what rings within the next half day; a running timer counts down there.
    fn next_bell(&mut self) {
        let now = alarm::now();
        let t = self.alarms.iter().filter(|a| a.on && a.next - now < alarm::DAY / 2).min_by_key(|a| (a.kind != alarm::Kind::Timer, a.next));
        let t = t.map_or(String::new(), |a| if a.kind == alarm::Kind::Timer { bells::down(a.next - now) } else { alarm::hm(a.next) });
        if self.bar.info.bell != t { self.bar.info.bell = t; self.bar.draw(&self.g); }
    }

    /// Once a second: what is due comes down as a banner.
    fn ring(&mut self) {
        if let Some(Pop::Bells(c)) = &mut self.pop { c.dirty = true; }
        if let Some(b) = &mut self.banner {
            b.age += 1;
            // nobody there: be quiet, but leave the note standing
            if b.age == 120 { alarm::hush(); }
        }
        if self.alarms.is_empty() { return; }
        if self.banner.is_none() {
            let now = alarm::now();
            // one at a time; the others wait for their turn
            if let Some(n) = self.alarms.iter().position(|a| a.on && a.next <= now) {
                let mut one = vec![self.alarms.remove(n)];
                let rung = alarm::due(&mut one, now);
                for a in one { self.alarms.insert(n, a); }
                for (a, late) in rung { self.show_banner(a, late); }
                self.alarms_changed();
            }
        }
        self.next_bell();
    }

    // ---- the card for the modes ----

    fn toggle_modes(&mut self) {
        if self.leave_pop(|p| matches!(p, Pop::Modes(_))) { return; }
        let Some((h, x)) = self.card_window(w!("Lumen modes"), modes::H, Hit::Logo) else { return };
        let Ok(c) = modes::Modes::new(&self.g, h, x) else { unsafe { let _ = DestroyWindow(h); } return };
        self.pop = Some(Pop::Modes(c));
        self.show_card(h);
    }
    fn draw_modes(&mut self) {
        let Some(Pop::Modes(c)) = &mut self.pop else { return };
        if !std::mem::take(&mut c.dirty) { return; }
        c.draw(&self.g, &self.cfg, modes::Now { mode: self.focus.as_ref().map(|f| f.mode), left: self.focus.as_ref().map(|f| f.left()), ends: self.film_end.map(|e| e as i64 - focus::now() as i64), pick: self.film_pick, times: &self.times, day: alarm::now() / alarm::DAY });
    }
    fn mode_act(&mut self, a: modes::Act, done: bool) {
        use modes::Act::*;
        match a {
            Mode(n) => self.toggle_mode(focus::Mode::ALL[n.min(3)]),
            Slide(n, v) => {
                self.cfg.film_own = true;
                let v = (v * 100.0).round() as u32;
                match n { 0 => self.cfg.film_warm = v, 1 => self.cfg.film_deep = v, _ => self.cfg.film_lift = v }
                self.try_colors();
            }
            Auto => {
                self.cfg.film_own = !self.cfg.film_own;
                if self.cfg.film_own { self.try_colors(); } else { self.taste = None; if self.mode() == Some(focus::Mode::Film) { self.watched = None; self.paint_film(); } else { color::show(None); } }
            }
            End(n) => { let n = n.min(4); self.film_told = false; self.film_pick = n; self.film_end = (n > 0).then(|| focus::now() + modes::ENDS[n] as u64 * 60); }
            Goal(d) => self.cfg.goal = (self.cfg.goal as i32 + d).clamp(15, 720) as u32,
        }
        if done && !matches!(a, Mode(_) | End(_)) { self.cfg.save(); }
        if let Some(Pop::Modes(c)) = &mut self.pop { c.dirty = true; }
    }
    fn own_look(&self) -> color::Look { color::Look { warm: self.cfg.film_warm as f32 / 100.0, deep: self.cfg.film_deep as f32 / 100.0, lift: self.cfg.film_lift as f32 / 100.0 } }
    /// The screen shows at once what a slider does, for a few seconds also without a film.
    fn try_colors(&mut self) {
        self.cfg.color = true;
        color::show(Some(self.own_look()));
        self.taste = (self.mode() != Some(Mode::Film)).then(Instant::now);
    }
    /// Once a second: time studied and played, the end of a film, and colours that were only tried.
    fn count(&mut self) {
        let day = alarm::now() / alarm::DAY;
        // a book needs no mouse, but after a quarter of an hour nobody is there
        if self.focus.as_ref().is_some_and(|f| f.mode == Mode::Study && !f.rest) && sys::idle() < Duration::from_secs(900) { self.times.add(day, None); }
        let h = self.front;
        if !h.is_invalid() && sys::idle() < Duration::from_secs(300) && sys::is_app_window(h) {
            if let Some(a) = self.app(h) {
                if self.kinds.of(&a, &sys::proc_path(sys::pid_of(h)).unwrap_or_default()) == Some(sense::Kind::Game) { self.times.add(day, Some(&a.name)); }
            }
        }
        if self.taste.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) && !matches!(&self.pop, Some(Pop::Modes(c)) if c.drag.is_some()) { self.taste = None; if self.mode() != Some(Mode::Film) { color::show(None); } }
        if let Some(e) = self.film_end {
            let left = e as i64 - focus::now() as i64;
            // a second can be left out, so not only at exactly sixty
            if (1..=60).contains(&left) && !std::mem::replace(&mut self.film_told, true) { self.island.say(tr("Phim tắt sau 1 phút", "The film ends in 1 minute").into(), tr("Muốn xem tiếp thì mở Chế độ để hẹn lại", "Open Modes for more time").into()); }
            if left <= 0 { self.end_film(left > -300); }
        }
        if let Some(Pop::Modes(c)) = &mut self.pop { c.dirty = true; }
    }
    /// `due` is false when the PC slept through it: then there is nothing left to end.
    fn end_film(&mut self, due: bool) {
        (self.film_end, self.film_pick) = (None, 0);
        if !due { return; }
        // a test run must not stop the user's music or turn the screen off
        let test = cfg!(debug_assertions) && std::env::var_os("LUMEN_DATA").is_some();
        if self.island.plays() && !test { if let Some(m) = &self.music { let _ = m.send(music::Ask::Play); } }
        if self.mode() == Some(Mode::Film) { self.stop_mode(); }
        // someone who is still working keeps the screen
        if sys::idle() > Duration::from_secs(60) && !test { unsafe { DefWindowProcW(self.main, WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2)); } }
    }

    // ---- quiet time and the island ----

    /// Once a second while it is quiet: the time left, and the end of it.
    fn quiet(&mut self) {
        if self.focus.as_ref().is_some_and(|f| f.left() <= 0) {
            if self.cfg.sound { alarm::sound("Windows Notify Calendar", false); }
            let study = self.cfg.study;
            if let Some(f) = self.focus.as_mut().filter(|f| f.mode == Mode::Study).and_then(|f| f.turn(study).then_some(f)) {
                let (a, b) = f.says();
                let f = f.clone();
                sys::spawn("job", move || { crate::sys::com(); f.hush(); });
                self.wear();
                self.island.say(a, b);
            } else {
                let what = self.focus.as_ref().map_or("", |f| f.mode.name());
                self.end_focus();
                self.island.say(say!("Hết giờ {}", "{} is over", what.to_lowercase()), tr("Thông báo đã bật lại", "Notifications are back").into());
            }
        }
        self.island.quiet(self.focus.as_ref().filter(|f| f.mode.timed()).map(|f| (f.left(), f.span)));
    }
    /// Colours for a film: the usual ones at once, better ones when the AI has had a look at the title.
    fn paint_film(&mut self) {
        if !self.cfg.color { return; }
        if self.cfg.film_own { self.watched = Some((sys::title_of(self.front), Instant::now())); color::show(Some(self.own_look())); return; }
        let night = matches!(habit::part(alarm::now() % 86400 / 3600), 0 | 3);
        if self.watched.is_none() { color::show(Some(color::usual(night))); }
        let title = sys::title_of(self.front);
        self.watched = Some((title.clone(), Instant::now()));
        if !self.cfg.sense || title.trim().is_empty() || guard::shown(self.front) || self.app(self.front).is_some_and(|a| guard::is(&a)) { return; }
        let (out, url, model) = (self.out.clone(), self.cfg.ai_url.clone(), self.cfg.ai_model.clone());
        sys::spawn("ai", move || out.send(Res::Look(sense::look(&url, &model, &title, night))));
    }
    /// Asks the apps that a game does not need to close; whatever has something to save may still say so.
    fn make_room(&mut self) {
        if !self.cfg.tidy { return; }
        let mut l = vec![];
        for h in sys::app_windows() {
            if h == self.front { continue; }
            let Some(a) = self.app(h) else { continue };
            let path = sys::proc_path(sys::pid_of(h)).unwrap_or_default();
            if self.kinds.of(&a, &path) == Some(sense::Kind::Extra) && sense::may_close(&a, &self.cfg.ram_keep) { l.push((h, a)); }
        }
        for (h, _) in &l { unsafe { let _ = PostMessageW(Some(*h), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)); } }
        if !l.is_empty() { self.closing = Some((l, 0)); }
    }
    /// What did close is remembered and comes back after the game.
    fn count_closed(&mut self) {
        let Some((_, n)) = &mut self.closing else { return };
        *n += 1;
        if *n < 4 { return; }
        for (h, a) in self.closing.take().unwrap().0 {
            if !unsafe { IsWindow(Some(h)).as_bool() && IsWindowVisible(h).as_bool() } && !self.closed.iter().any(|c| c.key == a.key) { self.closed.push(a); }
        }
        if !self.closed.is_empty() {
            let names = self.closed.iter().map(|a| a.name.as_str()).take(3).collect::<Vec<_>>().join(", ");
            self.island.say(say!("Đã đóng {} app cho nhẹ máy", "Closed {} apps to make room", self.closed.len()), say!("{}, thoát game sẽ mở lại", "{}, back after the game", names));
        }
    }
    /// Once a second: recognises a game or a film in front and takes the mode for it, and gives it back.
    fn sense(&mut self) {
        self.count_closed();
        if let Some(a) = &mut self.auto {
            let there = match a.mode { Mode::Game => sys::proc_path(a.pid).is_some(), _ => self.full && sys::pid_of(self.front) == a.pid };
            a.gone = if there { 0 } else { a.gone + 1 };
            if a.gone > 4 { self.stop_mode(); }
        }
        if self.mode() == Some(Mode::Film) && self.cfg.sense && self.watched.as_ref().is_some_and(|w| w.1.elapsed().as_secs() > 45 && w.0 != sys::title_of(self.front)) { self.paint_film(); }
        let h = self.front;
        if h.is_invalid() || !sys::is_app_window(h) { return; }
        let Some(a) = self.app(h) else { return };
        let pid = sys::pid_of(h);
        let path = sys::proc_path(pid).unwrap_or_default();
        let kind = self.kinds.of(&a, &path);
        if self.cfg.sense && self.tick.is_multiple_of(5) && ai::has_key() && self.sensing.is_none_or(|s| s.0.elapsed().as_secs() > s.1) { self.ask_kinds(); }
        // someone who switched it off by hand does not want it back for the same program
        if self.hush.is_some_and(|(p, m)| forgets(m, p == pid, self.full, || sys::proc_path(p).is_some())) { self.hush = None; }
        let want = match kind {
            Some(sense::Kind::Game) => Some(Mode::Game),
            Some(sense::Kind::Film) if self.full => Some(Mode::Film),
            _ if self.full && sense::browser(&a) && self.island.plays() => Some(Mode::Film),
            _ => None,
        };
        let Some(m) = want.filter(|_| self.cfg.auto && self.focus.is_none() && self.auto.is_none() && self.hush.is_none_or(|x| x.0 != pid)) else { self.seen_for = 0; return };
        self.seen_for += 1;
        if self.seen_for >= 3 { self.seen_for = 0; self.auto = Some(Auto { mode: m, pid, gone: 0 }); self.begin(m); }
    }
    fn ask_kinds(&mut self) {
        let mut l: Vec<App> = vec![];
        for h in sys::app_windows() {
            let Some(a) = self.app(h) else { continue };
            let path = sys::proc_path(sys::pid_of(h)).unwrap_or_default();
            if self.kinds.of(&a, &path).is_none() && !l.iter().any(|x| x.key == a.key) { l.push(a); }
        }
        if l.is_empty() { return; }
        l.truncate(40);
        // until the answer comes
        self.sensing = Some((Instant::now(), 300));
        let (out, url, model) = (self.out.clone(), self.cfg.ai_url.clone(), self.cfg.ai_model.clone());
        sys::spawn("ai", move || out.send(Res::Kinds(sense::sort(&url, &model, l))));
    }
    /// What a mode did beyond the quiet: colours go back, closed apps return.
    fn put_back(&mut self) {
        self.watched = None;
        self.taste = None;
        self.times.save();
        color::show(None);
        self.closing = None;
        let l = std::mem::take(&mut self.closed);
        if !l.is_empty() { sys::spawn("job", move || { crate::sys::com(); for a in l { sys::open_low(&a.launch); std::thread::sleep(Duration::from_millis(700)); } }); }
    }
    fn end_focus(&mut self) { if let Some(a) = self.auto.take().filter(|a| a.gone == 0) { self.hush = Some((a.pid, a.mode)); } self.put_back(); if let Some(f) = self.focus.take() { sys::spawn("job", move || { crate::sys::com(); f.stop(); }); } self.island.quiet(None); self.wear(); }
    fn mode(&self) -> Option<Mode> { self.focus.as_ref().map(|f| f.mode) }
    /// Effects rest while something fills the screen, and in a game.
    fn plain(&self) -> bool { self.full || self.mode() == Some(Mode::Game) }
    /// Makes everything look and behave as the mode wants it; without one, as always.
    fn wear(&mut self) {
        let away = self.mode().is_some_and(Mode::away);
        self.bar.dim(away && !self.near);
        self.island.away = away && !self.near;
        sys::stay_awake(away);
        if let Some(f) = &self.focus { if f.rest { self.island.wear("\u{EC32}", [0.36, 0.80, 0.56, 1.0]); } else { let k = f.mode.color(); self.island.wear(f.mode.glyph(), [k[0] * 0.8 + 0.2, k[1] * 0.8 + 0.2, k[2] * 0.8 + 0.2, 1.0]); } }
    }
    fn stop_mode(&mut self) {
        let Some(m) = self.mode() else { return };
        self.end_focus();
        self.island.say(say!("Đã tắt chế độ {}", "{} mode is off", m.name().to_lowercase()), tr("Mọi thứ trở lại như cũ", "Everything is as it was").into());
    }
    /// The same button starts a mode and ends it; another one takes over.
    fn toggle_mode(&mut self, m: Mode) {
        if self.mode() == Some(m) { return self.stop_mode(); }
        self.auto = None;
        self.put_back();
        self.begin(m);
    }
    fn begin(&mut self, m: Mode) {
        let before = self.focus.take().map(|f| f.before);
        let (out, n) = (self.out.clone(), if m == Mode::Study { self.cfg.study } else { self.cfg.focus });
        sys::spawn("job", move || { crate::sys::com(); out.send(Res::Focus(focus::Focus::start(m, n, before))); });
    }

    /// Starts or stops listening for music, as the settings say.
    fn listen(&mut self) {
        if self.cfg.island == self.music.is_some() { return; }
        if let Some(m) = self.music.take() { let _ = m.send(music::Ask::Stop); return self.island.music(&self.g, None, Some(None)); }
        let (tx, rx) = channel();
        self.music = Some(tx.clone());
        let out = self.out.clone();
        sys::spawn("music", move || music::run(tx, rx, |s, c| out.send(Res::Song(s, c))));
    }

    fn island_act(&mut self, a: island::Act) {
        use island::Act::*;
        match a {
            More => { if let Some(f) = &mut self.focus { f.more(10); } self.quiet(); }
            Stop => self.stop_mode(),
            _ => if let Some(m) = &self.music { let _ = m.send(match a { Prev => music::Ask::Prev, Next => music::Ask::Next, _ => music::Ask::Play }); },
        }
    }

    /// Keeps the part that takes the mouse, and the gap in the bar, as large as the island.
    fn fit_island(&mut self) {
        let a = self.island.area();
        if a != self.isle {
            self.isle = a;
            let s = self.g.s;
            let left = ((self.sw as f32 - island::VW * s) / 2.0).round();
            unsafe {
                if let Some([x, y, w, h]) = a { let _ = SetWindowPos(self.isle_in, Some(HWND_TOPMOST), (left + x * s) as i32, (y * s) as i32, (w * s) as i32, (h * s) as i32, SWP_NOACTIVATE); }
                let _ = ShowWindow(self.isle_in, if a.is_some() && !self.full { SW_SHOWNA } else { SW_HIDE });
            }
        }
        let room = self.island.room();
        if self.bar.info.mid != room { self.bar.info.mid = room; self.bar.draw(&self.g); }
    }

    fn show_banner(&mut self, a: alarm::Item, late: i64) {
        let s = self.g.s;
        let (w, h) = (((bells::BW + 2.0 * card::M) * s) as i32, ((bells::BH + 2.0 * card::M) * s) as i32);
        let Ok(hw) = window(w!("Lumen reminder"), TOUCH, self.sw - w, ((bar::H - 4.0) * s) as i32, w, h) else { return };
        if self.cfg.sound {
            if late > 120 || a.kind == alarm::Kind::Remind { alarm::sound("Windows Notify Calendar", false); } else { alarm::sound(prefs::RINGS[self.cfg.ring as usize % 5], true); }
        }
        match bells::Banner::new(&self.g, hw, a, late, self.cfg.snooze) {
            Ok(b) => { self.banner = Some(b); unsafe { let _ = ShowWindow(hw, SW_SHOWNA); } }
            Err(_) => unsafe { let _ = DestroyWindow(hw); }
        }
    }

    fn answer(&mut self, again: bool) {
        let Some(b) = &mut self.banner else { return };
        if b.closing { return; }
        b.closing = true;
        alarm::hush();
        if again {
            let mut a = b.item.clone();
            (a.id, a.next, a.days, a.on) = (self.alarms.iter().map(|a| a.id).max().unwrap_or(0) + 1, alarm::now() + self.cfg.snooze as i64 * 60, 0, true);
            a.span = self.cfg.snooze as i64 * 60;
            self.alarms.push(a);
        }
        self.alarms_changed();
    }

    fn bell_act(&mut self, a: bells::Act) {
        use bells::Act::*;
        let now = alarm::now();
        let Some(Pop::Bells(c)) = &mut self.pop else { return };
        c.dirty = true;
        let new = match a {
            Add => match alarm::parse(&c.input, now) { Some(i) => { c.input.clear(); Some(i) } None => return c.refuse() },
            Quick(s) => Some(alarm::Item { id: 0, kind: alarm::Kind::Timer, next: now + s, days: 0, on: true, span: s, text: String::new() }),
            _ => None,
        };
        if let Some(mut i) = new { i.id = self.alarms.iter().map(|a| a.id).max().unwrap_or(0) + 1; self.alarms.push(i); return self.alarms_changed(); }
        let (Row(n) | Switch(n) | Drop(n) | Day(n, _) | Move(n, _)) = a else { return };
        let Some(id) = c.id(n) else { return };
        let Some(k) = self.alarms.iter().position(|a| a.id == id) else { return };
        let i = &mut self.alarms[k];
        let sec = i.next % alarm::DAY;
        match a {
            Row(n) => return c.toggle(n),
            Switch(_) if i.kind == alarm::Kind::Timer => { self.alarms.remove(k); }
            Switch(_) => { i.on ^= true; if i.on && i.next <= now { i.next = alarm::next_after(now, sec, i.days); } }
            Drop(_) => { self.alarms.remove(k); }
            Day(_, d) => { i.days ^= 1 << d.min(6); i.next = alarm::next_after(now, sec, i.days); i.on = true; }
            Move(_, m) => { let t = (sec + m * 60).rem_euclid(alarm::DAY) / 60 * 60; i.next = if i.days == 0 && i.next / alarm::DAY > now / alarm::DAY { i.next / alarm::DAY * alarm::DAY + t } else { alarm::next_after(now, t, i.days) }; i.on = true; }
            _ => {}
        }
        self.alarms_changed();
    }

    // ---- settings ----

    fn open_prefs(&mut self, page: usize) {
        if self.leave_pop(|p| matches!(p, Pop::Prefs(_))) { return; }
        let Some((h, _)) = self.wide_window(w!("Lumen settings"), prefs::W, prefs::H, Hit::Logo) else { return };
        let s = self.g.s;
        unsafe { let _ = SetWindowPos(h, None, (self.sw - ((prefs::W + 2.0 * card::M) * s) as i32) / 2, (self.sh - ((prefs::H + 2.0 * card::M) * s) as i32) / 2, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
        let Ok(c) = prefs::Prefs::new(&self.g, h, page, sys::autostart()) else { unsafe { let _ = DestroyWindow(h); } return };
        self.pop = Some(Pop::Prefs(Box::new(c)));
        self.show_card(h);
    }

    /// Hands the settings to the parts that keep a copy of their own.
    fn apply(&mut self) {
        clip::KEEP.store(self.cfg.clip_keep as usize, std::sync::atomic::Ordering::Relaxed);
        clip::KEY.store(self.cfg.win_v && !self.full, std::sync::atomic::Ordering::Relaxed); clip::VIEW_KEY.store(self.cfg.win_tab && !self.full, std::sync::atomic::Ordering::Relaxed);
        self.bar.info.show = self.cfg.bar;
        self.listen();
        self.bar.draw(&self.g);
        self.dock.wake();
    }

    /// A dock of another size is a new dock in a new window.
    fn new_dock(&mut self) {
        let vh = (dock::view_height(self.cfg.icon, self.cfg.zoom) * self.g.s).ceil() as i32;
        let Ok(h) = window(w!("Lumen dock"), VIEW, 0, self.sh - vh, self.sw, vh) else { return };
        unsafe { let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA); }
        self.cfg.pins = Some(self.dock.pins());
        let Ok(d) = Dock::new(&self.g, h, self.sw as f32 / self.g.s, &self.cfg) else { unsafe { let _ = DestroyWindow(h); } return };
        self.dock = d;
        let old = std::mem::replace(&mut self.dock_view, h);
        unsafe { let _ = DestroyWindow(old); }
        self.asked.retain(|a| !a.starts_with("dock "));
        // the new size can be seen for a moment
        self.seen = Instant::now() + Duration::from_millis(1500);
        self.dock_edges(false);
        self.layer();
        self.refresh();
    }

    fn pref_act(&mut self, a: prefs::Act, done: bool) {
        use prefs::{Act, Key};
        let Some(Pop::Prefs(c)) = &mut self.pop else { return };
        let (k, v) = match a { Act::Page(n) => return c.go(n), Act::Close => { c.card.closing = true; return; } Act::Set(k, v) => (k, v) };
        c.dirty = true;
        // what cannot be taken back is asked twice
        if matches!(k, Key::Wipe | Key::Reset | Key::Quit | Key::Forget | Key::Unlearn) && c.sure != Some(k) { c.sure = Some(k); return; }
        c.sure = None;
        let size = (self.cfg.icon, self.cfg.zoom);
        if prefs::set(&mut self.cfg, k, v) {
            if k == Key::Lang { self.speak(); }
            if matches!(k, Key::Icon | Key::Zoom | Key::Reset | Key::Lang) && done { self.new_dock(); }
            if k == Key::Hide || k == Key::Reset && size == (self.cfg.icon, self.cfg.zoom) { self.dock_edges(false); }
            if k == Key::Ring && self.cfg.sound { alarm::sound(prefs::RINGS[self.cfg.ring as usize % 5], false); }
            if k == Key::Lean && self.cfg.lean { self.ask_starts(true); }
            if done { self.cfg.save(); }
            self.apply();
            return self.draw_panel();
        }
        match k {
            Key::Start => { sys::set_autostart(v != 0.0); if let Some(Pop::Prefs(c)) = &mut self.pop { c.start = sys::autostart(); } }
            Key::Wipe => { self.clips.retain(|c| c.pinned); self.clips_changed(true); }
            Key::Bells => { self.pop.as_mut().unwrap().card().closing = true; self.toggle_bells(); }
            Key::Secret => self.paste_key(),
            Key::Ai => self.ask_ai(),
            Key::Unlearn => { self.habits.forget(); self.groups = Default::default(); ai::Groups::forget(); ai::tell(tr("Đã xoá", "Cleared").into()); }
            Key::Tray => { self.pop.as_mut().unwrap().card().closing = true; self.show_tray(); }
            Key::File => { self.pop.as_mut().unwrap().card().closing = true; self.setting(26); }
            Key::Quit => self.quit = Some(false),
            _ => {}
        }
    }

    /// Takes the key from the clipboard, or removes the one that is there. It does not stay in the clipboard history.
    fn paste_key(&mut self) {
        if ai::has_key() { ai::drop_key(); return ai::tell(tr("Đã xoá key", "Key removed").into()); }
        let t = clip::copied(self.main).unwrap_or_default();
        let Some(k) = ai::find_key(&t) else { return ai::tell(tr("Không thấy key nào trong clipboard", "There is no key in the clipboard").into()) };
        ai::tell(if ai::keep_key(k) { tr("Sẵn sàng, bấm Phân tích", "Ready, press Sort") } else { tr("Không lưu được key", "The key could not be saved") }.into());
        let n = self.clips.len();
        self.clips.retain(|c| !c.body.words().contains(k));
        if n != self.clips.len() { self.clips_changed(true); }
    }
    fn ask_ai(&mut self) {
        if self.asking { return; }
        if self.list.is_empty() { return ai::tell(tr("Đang đọc danh sách app, thử lại sau vài giây", "Still reading the apps, try again in a moment").into()); }
        self.asking = true;
        ai::tell(tr("Đang phân tích, chừng nửa phút", "Working on it, about half a minute").into());
        let (out, apps, h, url, model) = (self.out.clone(), self.list.clone(), habit::Habits::parse(&self.habits.to_text()), self.cfg.ai_url.clone(), self.cfg.ai_model.clone());
        sys::spawn("ai", move || out.send(Res::Groups(ai::sort(&url, &model, &apps, &h))));
    }

    /// Says everything anew in the chosen language.
    fn speak(&mut self) {
        lang::choose(&self.cfg.lang);
        (self.note, self.lean_note) = notes();
        self.bar.info.clock = sys::clock();
        self.island.renew();
    }

    fn clips_changed(&mut self, save: bool) {
        if save { let _ = self.clip_tx.send(clip::Ask::Save(self.clips.clone())); }
        if let Some(Pop::Clips(c)) = &mut self.pop { c.refresh(&self.clips, false); }
    }
    /// Under its button in the menu bar, or beside the cursor when Win+V asked for it.
    fn toggle_clips(&mut self, near: bool) {
        if self.leave_pop(|p| matches!(p, Pop::Clips(_))) { return; }
        let Some((h, mut x)) = self.card_window(w!("Lumen clipboard"), clips::H, Hit::Clip) else { return };
        if near {
            let (s, mut c) = (self.g.s, POINT::default());
            unsafe { let _ = GetCursorPos(&mut c); }
            let (w, hh) = ((card::W + 2.0 * card::M) * s, (clips::H + 2.0 * card::M) * s);
            let left = (c.x as f32 - w / 2.0).clamp(0.0, self.sw as f32 - w);
            let top = (c.y as f32 + 4.0 * s).clamp(bar::H * s, self.sh as f32 - hh);
            x = ((c.x as f32 - left) / s).clamp(0.0, w / s);
            unsafe { let _ = SetWindowPos(h, None, left as i32, top as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
        }
        self.back = self.front;
        let Ok(c) = clips::Clips::new(&self.g, h, x, &self.clips) else { unsafe { let _ = DestroyWindow(h); } return };
        self.pop = Some(Pop::Clips(c));
        self.show_card(h);
        if near { sys::to_front(h); }
    }
    fn clip_act(&mut self, a: clips::Act) {
        let Some(Pop::Clips(c)) = &mut self.pop else { return };
        use clips::Act::*;
        match a {
            Tab(n) => c.tab(n, &self.clips),
            Clear => {
                if !self.clips.iter().any(|c| !c.pinned) { return; }
                if !c.sure { (c.sure, c.dirty) = (true, true); return; }
                self.clips.retain(|c| c.pinned);
                self.clips_changed(true);
            }
            Row(n) => if let Some(k) = c.id(n).and_then(|i| self.clips.iter().position(|k| k.id == i)) {
                let mut k = self.clips[k].clone();
                k.at = clip::now();
                c.card.closing = true;
                let _ = self.clip_tx.send(clip::Ask::Put(k.clone()));
                clip::add(&mut self.clips, k);
                let _ = self.clip_tx.send(clip::Ask::Save(self.clips.clone()));
            },
            Pin(n) => if let Some(i) = c.id(n) { if let Some(k) = self.clips.iter_mut().find(|k| k.id == i) { k.pinned ^= true; } self.clips_changed(true); },
            Drop(n) => if let Some(i) = c.id(n) { self.clips.retain(|k| k.id != i); self.clips_changed(true); },
        }
    }

    fn toggle_pop(&mut self, under: Hit) {
        let cal = under == Hit::Clock;
        if self.leave_pop(|p| if cal { matches!(p, Pop::Cal(_)) } else { matches!(p, Pop::Control(_)) }) { return; }
        let Some((h, x)) = self.card_window(if cal { w!("Lumen calendar") } else { w!("Lumen control") }, if cal { calendar::H } else { control::H }, under) else { return };
        let p = if cal { calendar::Cal::new(&self.g, h, x, sys::today()).map(Pop::Cal) } else { control::Control::new(&self.g, h, x).map(Pop::Control) };
        let Ok(p) = p else { unsafe { let _ = DestroyWindow(h); } return };
        self.pop = Some(p);
        self.feed_pop();
        self.ask_device(device::Ask::Read);
        self.show_card(h);
    }

    fn ask_device(&mut self, a: device::Ask) {
        if !matches!(self.pop, Some(Pop::Control(_))) { return; }
        let out = self.out.clone();
        let _ = self.dev.get_or_insert_with(|| { let (tx, rx) = channel(); sys::spawn("devices", move || devices(rx, out)); tx }).send(a);
    }

    /// Hands the open card what the bar knows already.
    fn feed_pop(&mut self) {
        let i = &self.bar.info;
        match &mut self.pop {
            Some(Pop::Control(c)) => {
                let new = (i.vol, i.bat, sys::battery_minutes());
                if (c.vol, c.bat, c.left) != new && c.drag.is_none() { (c.vol, c.bat, c.left) = new; c.dirty = true; }
            }
            Some(Pop::Cal(c)) => c.tick(sys::time(), sys::today()),
            Some(Pop::Tasks(c)) if !c.card.closing => if let Some(m) = &self.meter { let _ = m.send(()); },
            _ => {}
        }
    }

    fn slide(&mut self, a: control::Act, x: f32) {
        let v = control::level(x);
        let Some(Pop::Control(c)) = &mut self.pop else { return };
        match a {
            control::Act::Volume if c.vol.is_some() && c.vol != Some(v) => {
                (c.vol, c.dirty) = (Some(v), true);
                if let Some(e) = &self.vol { unsafe { let _ = e.SetMasterVolumeLevelScalar(v as f32 / 100.0, std::ptr::null()); let _ = e.SetMute(v == 0, std::ptr::null()); } }
                self.read_volume();
                self.bar.draw(&self.g);
            }
            // never quite dark, or the way back could not be seen
            control::Act::Bright if c.st.bright.is_some() && c.st.bright != Some(v.max(3)) => { (c.st.bright, c.dirty) = (Some(v.max(3)), true); self.ask_device(device::Ask::Bright(v.max(3))); }
            _ => {}
        }
    }

    fn control_act(&mut self, a: control::Act) {
        use control::Act::*;
        let Some(Pop::Control(c)) = &mut self.pop else { return };
        c.dirty = true;
        let mut leave = false;
        let page = c.page();
        match a {
            WifiPage | BtPage => {
                let p = if a == WifiPage { control::Page::Wifi } else { control::Page::Bt };
                c.open(&self.g, p);
                return self.ask_device(if a == WifiPage { device::Ask::Nets { look: true } } else { device::Ask::Devices });
            }
            Back => return c.close_page(),
            Flip => return self.control_act(if page == Some(control::Page::Wifi) { Wifi } else { Bt }),
            Row(n) if page == Some(control::Page::Wifi) => {
                let Some(net) = c.st.nets.as_ref().and_then(|v| v.get(n)).cloned() else { return };
                if net.on { return; }
                if !net.profile.is_empty() { c.joining = Some(net.name); return self.ask_device(device::Ask::Join(net.profile)); }
                c.card.closing = true;
                return sys::open("ms-availablenetworks:", "");
            }
            Row(_) | Foot => {
                c.card.closing = true;
                return sys::open(match page { Some(control::Page::Wifi) if c.st.refused => "ms-settings:privacy-location", Some(control::Page::Wifi) => "ms-settings:network-wifi", _ => "ms-settings:bluetooth" }, "");
            }
            _ => {}
        }
        // the switch moves at once; the worker's answer corrects it if Windows refused
        let ask = match a {
            Wifi => c.st.wifi.as_mut().map(|b| { *b = !*b; device::Ask::Wifi(*b) }),
            Bt => c.st.bt.as_mut().map(|b| { *b = !*b; device::Ask::Bt(*b) }),
            Dark => { c.st.dark = !c.st.dark; Some(device::Ask::Dark(c.st.dark)) }
            Prev => Some(device::Ask::Prev),
            Next => Some(device::Ask::Next),
            Play => c.st.song.as_mut().map(|s| { s.playing = !s.playing; device::Ask::Play }),
            Bright | Volume => None,
            _ => { leave = true; None }
        };
        if let Some(a) = ask { self.ask_device(a); }
        if !leave { return; }
        if let Some(p) = &mut self.pop { p.card().closing = true; }
        match a {
            Night => sys::open("ms-settings:nightlight", ""),
            Battery => sys::open("ms-settings:powersleep", ""),
            Snip => sys::open("ms-screenclip:", ""),
            Lock => sys::open("rundll32.exe", "user32.dll,LockWorkStation"),
            Settings => sys::open("ms-settings:", ""),
            _ => sys::chord(&[VK_LWIN, VK_A]),
        }
    }

    fn pop_event(&mut self, h: HWND, m: u32, w: usize, x: f32, y: f32) {
        match m {
            WM_ACTIVATE if w & 0xffff == 0 && unsafe { GetForegroundWindow() } != h => { if let Some(p) = &mut self.pop { p.card().closing = true; } return; }
            WM_KEYDOWN if w == VK_ESCAPE.0 as usize => { match &mut self.pop { Some(Pop::Control(c)) if c.page().is_some() => c.close_page(), Some(p) => p.card().closing = true, None => {} } return; }
            _ => {}
        }
        match self.pop.as_mut() {
            Some(Pop::Control(c)) => {
                let hit = c.at(x, y);
                match m {
                    WM_MOUSEMOVE => { if let Some(a) = c.drag { self.slide(a, x); } else { c.point(hit); } }
                    WM_MOUSEWHEEL => c.wheel((w >> 16) as u16 as i16 > 0),
                    WM_MOUSELEAVE => c.point(None),
                    WM_LBUTTONDOWN => if let Some(a @ (control::Act::Bright | control::Act::Volume)) = hit { c.drag = Some(a); unsafe { SetCapture(h); } self.slide(a, x); },
                    WM_LBUTTONUP => if c.drag.take().is_some() { unsafe { let _ = ReleaseCapture(); } c.dirty = true; } else if let Some(a) = hit { self.control_act(a); },
                    _ => {}
                }
            }
            Some(Pop::Cal(c)) => {
                let hit = c.hit(x, y);
                match m {
                    WM_MOUSEMOVE => if c.over != hit { (c.over, c.dirty) = (hit, true); },
                    WM_MOUSELEAVE => if c.over.take().is_some() { c.dirty = true; },
                    WM_MOUSEWHEEL => c.act(if (w >> 16) as u16 as i16 > 0 { calendar::Act::Back } else { calendar::Act::Forward }),
                    WM_KEYDOWN if w == VK_LEFT.0 as usize => c.act(calendar::Act::Back),
                    WM_KEYDOWN if w == VK_RIGHT.0 as usize => c.act(calendar::Act::Forward),
                    WM_LBUTTONUP => match hit { Some(calendar::Act::Notices) => { c.card.closing = true; sys::chord(&[VK_LWIN, VK_N]); } Some(a) => c.act(a), None => {} },
                    _ => {}
                }
            }
            Some(Pop::Clips(c)) => {
                let hit = c.hit(x, y);
                let n = c.sel;
                match m {
                    WM_MOUSEMOVE => c.point(hit),
                    WM_MOUSELEAVE => c.point(None),
                    WM_MOUSEWHEEL => c.wheel((w >> 16) as u16 as i16 as f32 / 120.0),
                    WM_LBUTTONUP => if let Some(a) = hit { self.clip_act(a); },
                    WM_CHAR => {
                        match char::from_u32(w as u32) { Some('\u{8}') => { c.query.pop(); } Some(k) if !k.is_control() => c.query.push(k), _ => return }
                        c.refresh(&self.clips, true);
                    }
                    WM_KEYDOWN => match VIRTUAL_KEY(w as u16) {
                        VK_UP => c.arrow(-1), VK_DOWN => c.arrow(1), VK_PRIOR => c.arrow(-5), VK_NEXT => c.arrow(5),
                        VK_TAB => c.turn(&self.clips),
                        VK_RETURN => self.clip_act(clips::Act::Row(n)),
                        VK_DELETE => self.clip_act(clips::Act::Drop(n)),
                        _ => {}
                    },
                    _ => {}
                }
            }
            Some(Pop::Tasks(c)) => {
                let hit = c.hit(x, y);
                match m {
                    WM_MOUSEMOVE => c.point(hit),
                    WM_MOUSELEAVE => c.point(None),
                    WM_MOUSEWHEEL => c.wheel((w >> 16) as u16 as i16 as f32 / 120.0),
                    WM_LBUTTONUP => if let Some(a) = hit { self.task_act(a); },
                    WM_CHAR => {
                        match char::from_u32(w as u32) { Some('\u{8}') => { c.query.pop(); } Some(k) if !k.is_control() => c.query.push(k), _ => return }
                        c.typed();
                    }
                    WM_KEYDOWN => match VIRTUAL_KEY(w as u16) { VK_UP => c.arrow(-1), VK_DOWN => c.arrow(1), VK_DELETE => self.task_act(tasks::Act::End), _ => {} },
                    _ => {}
                }
            }
            Some(Pop::Bells(c)) => {
                let hit = c.hit(x, y);
                match m {
                    WM_MOUSEMOVE => c.point(hit),
                    WM_MOUSELEAVE => c.point(None),
                    WM_MOUSEWHEEL => c.wheel((w >> 16) as u16 as i16 as f32 / 120.0),
                    WM_LBUTTONUP => if let Some(a) = hit { self.bell_act(a); },
                    WM_CHAR => { match char::from_u32(w as u32) { Some('\u{8}') => { c.input.pop(); } Some(k) if !k.is_control() && c.input.chars().count() < 120 => c.input.push(k), _ => return } c.dirty = true; }
                    WM_KEYDOWN if w == VK_RETURN.0 as usize => self.bell_act(bells::Act::Add),
                    _ => {}
                }
            }
            Some(Pop::Modes(c)) => {
                let hit = modes::Modes::hit(x, y);
                match m {
                    WM_MOUSEMOVE => if let Some(n) = c.drag { self.mode_act(modes::Act::Slide(n, modes::Modes::pulled(x)), false); } else { c.point(hit); },
                    WM_MOUSELEAVE => if c.drag.is_none() { c.point(None); },
                    WM_LBUTTONDOWN => if let Some(modes::Act::Slide(n, v)) = hit { c.drag = Some(n); unsafe { SetCapture(h); } self.mode_act(modes::Act::Slide(n, v), false); },
                    WM_LBUTTONUP => if let Some(n) = c.drag.take() { unsafe { let _ = ReleaseCapture(); } self.mode_act(modes::Act::Slide(n, modes::Modes::pulled(x)), true); }
                        else if let Some(a) = hit.filter(|a| !matches!(a, modes::Act::Slide(..))) { self.mode_act(a, true); },
                    _ => {}
                }
            }
            Some(Pop::Prefs(c)) => {
                let hit = c.hit(x, y, &self.cfg);
                match m {
                    WM_MOUSEMOVE => if let (Some(k), Some(v)) = (c.drag, c.pulled(x, &self.cfg)) { self.pref_act(prefs::Act::Set(k, v), false); } else { c.point(hit); },
                    WM_MOUSELEAVE => if c.drag.is_none() { c.point(None); },
                    WM_LBUTTONDOWN => if let Some(prefs::Act::Set(k, v)) = hit { if c.slides(k, &self.cfg) { c.drag = Some(k); unsafe { SetCapture(h); } self.pref_act(prefs::Act::Set(k, v), false); } },
                    WM_LBUTTONUP => if let Some(k) = c.drag.take() {
                        unsafe { let _ = ReleaseCapture(); }
                        c.drag = Some(k);
                        let v = c.pulled(x, &self.cfg);
                        c.drag = None;
                        if let Some(v) = v { self.pref_act(prefs::Act::Set(k, v), true); }
                    } else if let Some(a) = hit { self.pref_act(a, true); },
                    WM_KEYDOWN => match VIRTUAL_KEY(w as u16) { VK_UP => c.turn(-1), VK_DOWN | VK_TAB => c.turn(1), _ => {} },
                    _ => {}
                }
            }
            None => {}
        }
    }

    fn toggle_pad(&mut self) {
        if let Some(p) = &mut self.pad { p.closing = true; return; }
        self.snip = None;
        let s = self.g.s;
        let Ok(h) = window(w!("Launchpad"), TOOL, 0, 0, self.sw, self.sh) else { return };
        match Pad::new(&self.g, h, self.sw as f32 / s, self.sh as f32 / s, &self.list, &self.imgs, pad::Plan { order: self.cfg.order, ranks: self.habits.ranks(&self.list), groups: self.groups.clone().shield(&self.list) }, self.cfg.helper.then(clip::has_picture)) {
            Ok(p) => {
                self.pad = Some(p);
                HURRY.store(true, std::sync::atomic::Ordering::Relaxed);
                self.before_pad = self.front;
                unsafe { let _ = ShowWindow(h, SW_SHOW); let _ = SetForegroundWindow(h); }
            }
            Err(_) => unsafe { let _ = DestroyWindow(h); }
        }
    }

    fn close_pad(&mut self, back: bool) {
        if let Some(p) = &mut self.pad { if !p.closing { p.closing = true; if back { unsafe { let _ = SetForegroundWindow(self.before_pad); } } } }
    }

    // ---- all windows ----

    /// `only` leaves just these: the windows of one app.
    fn toggle_view(&mut self, only: Option<Vec<HWND>>) {
        if self.view.is_some() { return self.leave_view(None); }
        if self.full { return; }
        self.close_pad(false);
        self.let_down(true);
        self.end_flight();
        self.genie = None;
        let mut l = vec![];
        for h in sys::app_windows().into_iter().filter(|h| only.as_ref().is_none_or(|o| o.contains(h))) {
            let hidden = unsafe { IsIconic(h).as_bool() };
            let win = if hidden { self.rects.get(&(h.0 as isize)).copied().or_else(|| sys::landing(h)).unwrap_or(RECT { left: 0, top: 0, right: 1280, bottom: 800 }) } else { sys::frame_rect(h) };
            if win.right - win.left < 40 || win.bottom - win.top < 40 { continue; }
            let (a, title) = (self.app(h), sys::title_of(h));
            l.push(view::Entry { h: h.0 as isize, title: if title.trim().is_empty() { a.as_ref().map_or(String::new(), |a| a.name.clone()) } else { title }, launch: a.map_or(String::new(), |a| a.launch), hidden, win });
        }
        // the hidden ones last, and not a whole attic of them
        l.sort_by_key(|e| e.hidden);
        l.truncate(24);
        let Ok(h) = window(w!("Lumen view"), TOOL, 0, 0, self.sw, self.sh) else { return };
        let ask: Vec<isize> = l.iter().filter(|e| e.hidden).map(|e| e.h).collect();
        match view::View::new(&self.g, h, self.sw as f32, self.sh as f32, l, &self.imgs) {
            Ok(v) => { self.view = Some(v); self.before_pad = self.front; unsafe { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); } sys::to_front(h); }
            Err(_) => unsafe { let _ = DestroyWindow(h); }
        }
        for k in ask { let out = self.out.clone(); let _ = self.shots.send(shot::Ask::Load(k, Box::new(move |i| out.send(Res::Face(k, i))))); }
    }
    fn leave_view(&mut self, to: Option<isize>) {
        let Some(v) = self.view.as_mut().filter(|v| !v.closing) else { return };
        let hidden = to.is_some_and(|h| v.hidden(h));
        v.leave(to);
        // behind the grid it can already come to the front; a hidden one flies out of the dock afterwards
        match to { Some(h) if !hidden => sys::activate(HWND(h as _)), None => unsafe { let _ = SetForegroundWindow(self.before_pad); }, _ => {} }
    }
    /// Something else came to the front, perhaps the question of a window that was asked to close: it stays there.
    fn lose_view(&mut self) {
        let Some(v) = self.view.as_mut().filter(|v| !v.closing) else { return };
        let ask = v.asked.filter(|a| a.1.elapsed() < Duration::from_secs(3)).map(|a| a.0);
        v.leave(ask.or(Some(unsafe { GetForegroundWindow() }.0 as isize)));
        v.picked = None;
    }
    fn view_close(&mut self, h: isize) {
        let Some(v) = &mut self.view else { return };
        v.asked = Some((h, Instant::now()));
        unsafe { let _ = PostMessageW(Some(HWND(h as _)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)); }
    }

    // ---- the assistant ----

    fn ask_help(&mut self) {
        let Some(p) = &mut self.pad else { return };
        let q = p.query.trim().to_string();
        let Some(a) = &mut p.help else { return };
        if matches!(a.state, help::State::Wait) || q.is_empty() && a.pic.is_none() { return; }
        if !ai::has_key() { a.no_key(); return p.filter(&self.g); }
        let (no, pic) = (a.begin(), a.pic.clone());
        p.filter(&self.g);
        let (out, apps, url, model) = (self.out.clone(), self.list.clone(), self.cfg.ai_url.clone(), self.cfg.ai_model.clone());
        sys::spawn("ask", move || out.send(Res::Told(no, ask::ask(&url, &model, &q, pic.as_ref(), &apps))));
    }
    /// `after` gives the program that copied a moment to finish and to get out of the way.
    fn paste_pic(&self, after: u64) {
        let (out, h) = (self.out.clone(), self.main.0 as isize);
        sys::spawn("picture", move || { sys::com(); std::thread::sleep(Duration::from_millis(after)); out.send(Res::Pic(clip::picture(HWND(h as _)))); });
    }
    fn help_act(&mut self, a: help::Act) {
        use help::Act::*;
        let Some(p) = &mut self.pad else { return };
        match a {
            Ask => self.ask_help(),
            Google => { let u = ask::search(&p.query); self.close_pad(false); sys::open(&u, ""); }
            Page(u) => if ask::safe(&u) { self.close_pad(false); sys::open(&u, ""); },
            Paste => self.paste_pic(0),
            // the tool opens once Launchpad is gone, or it would be in the picture
            Snip => { self.snip = Some((Instant::now(), false, p.query.clone())); self.close_pad(false); }
            Drop => { if let Some(h) = &mut p.help { h.pic = None; } p.typed(&self.g); }
            Copy => {
                let Some(h) = &mut p.help else { return };
                let help::State::Said(r) = &h.state else { return };
                let c = clip::Clip { id: 0, at: 0, pinned: false, body: std::sync::Arc::new(clip::Body::Text(r.text.clone())) };
                h.copied = true;
                h.draw(&self.g, &p.query);
                // only copied, not typed into a window
                self.back = HWND::default();
                let _ = self.clip_tx.send(clip::Ask::Put(c));
            }
            Keys => { self.close_pad(false); self.open_prefs(6); }
        }
    }

    fn start(&mut self, a: App) {
        self.close_pad(false);
        let i = self.dock.items.iter().position(|i| i.app.launch == a.launch || i.app.key == a.key);
        if let Some(i) = i { self.dock.bounce(i); }
        sys::open(&a.launch, "");
    }

    // ---- the dock ----

    fn icon_rect(&self, h: HWND) -> Option<RECT> {
        let (x, y, w) = self.dock.target(h)?;
        let s = self.g.s;
        let top = self.sh as f32 - dock::view_height(self.cfg.icon, self.cfg.zoom) * s + y * s;
        Some(RECT { left: (x * s) as i32, top: top as i32, right: ((x + w) * s) as i32, bottom: (top + w * s) as i32 })
    }

    /// Windows' own minimize movement is off only for the moment the genie plays, so the two never overlap
    /// and maximizing keeps its usual movement.
    fn native_pause(&mut self) {
        if (self.cfg.genie || self.cfg.bye) && !self.plain() && (self.native_off.is_some() || sys::native_animation()) { sys::set_native_animation(false); self.native_off = Some(Instant::now()); }
    }
    fn native_resume(&mut self, now: bool) {
        if self.native_off.is_some_and(|t| now || t.elapsed() > Duration::from_millis(900)) { self.native_off = None; sys::set_native_animation(true); }
    }

    /// Is the cursor about to close the front window? Then its picture is made ready.
    fn watch_close(&mut self) {
        self.look = None;
        let h = self.sham.map_or(self.front, |h| HWND(h as _));
        if !self.cfg.bye || self.plain() || self.genie.is_some() || self.flight.is_some() || !sys::is_app_window(h) || unsafe { IsIconic(h).as_bool() } {
            if !self.bye.covering() { self.drop_bye(); }
            return;
        }
        // nobody moves the mouse: only see now and then whether that has changed
        let idle = sys::idle();
        if self.sham.is_none() && idle > Duration::from_secs(3) {
            if idle < Duration::from_secs(60) { self.look = Some((Instant::now(), 250)); }
            return;
        }
        let (win, mut p) = (sys::frame_rect(h), POINT::default());
        if unsafe { GetCursorPos(&mut p).is_err() } { return; }
        if self.sham.is_some() { p = POINT { x: win.right - 20, y: win.top + 15 }; }
        self.look = Some((Instant::now(), bye::next_look(&win, p, self.g.s)));
        let k = h.0 as isize;
        if self.bye.covering() || self.alt.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) && (self.bye.holds(k) || self.bye_want.as_ref().is_some_and(|w| w.0 == k)) && self.bye.rect().is_none_or(|r| r == win) { return; }
        // only what lies on the main screen can be shown
        let mid = ((win.left + win.right) / 2, (win.top + win.bottom) / 2);
        let hidden = self.sham.is_none() && unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) } != h;
        if hidden || !bye::on_close(&win, p, self.g.s) || !(0..self.sw).contains(&mid.0) || !(0..self.sh).contains(&mid.1) || self.bye.rect().is_some_and(|r| r != win) { return self.drop_bye(); }
        if self.native_off.is_some() { self.native_off = Some(Instant::now()); } else { self.native_pause(); }
        if self.bye.holds(k) && self.bye.fresh() || self.bye_want.as_ref().is_some_and(|w| w.0 == k && w.2.elapsed() < Duration::from_secs(2)) { return; }
        self.ask_bye(h, win);
    }
    fn ask_bye(&mut self, h: HWND, win: RECT) {
        let ((tx, rx), tid) = (channel(), self.out.tid);
        let _ = self.shots.send(shot::Ask::Now(h.0 as isize, Box::new(move |i| { let _ = tx.send(i); unsafe { let _ = PostThreadMessageW(tid, WM_NULL, WPARAM(0), LPARAM(0)); } })));
        self.bye_want = Some((h.0 as isize, win, Instant::now(), rx));
    }
    /// Alt is down: with F4 the window would close at once, too fast to picture it then.
    fn alt_key(&mut self, f4: bool) {
        let h = self.front;
        if !self.cfg.bye || self.plain() || self.genie.is_some() || self.flight.is_some() || unsafe { GetForegroundWindow() } != h || !sys::is_app_window(h) || unsafe { IsIconic(h).as_bool() } { return; }
        if !f4 { self.alt = Some(Instant::now()); if !self.bye.holds(h.0 as isize) { self.ask_bye(h, sys::frame_rect(h)); } return; }
        self.native_pause();
        self.take_bye(Duration::from_millis(40));
        if self.bye.holds(h.0 as isize) { self.bye.cover(); }
    }
    fn drop_bye(&mut self) { self.bye_want = None; if self.bye.rect().is_some() { self.bye.forget(); } }
    fn take_bye(&mut self, wait: Duration) {
        let Some((k, win, _, rx)) = &self.bye_want else { return };
        let Ok(im) = rx.recv_timeout(wait) else { return };
        let (h, win) = (HWND(*k as _), *win);
        self.bye_want = None;
        let Some(im) = im else { return };
        if (im.w as i32 - (win.right - win.left)).abs() > 2 || (im.h as i32 - (win.bottom - win.top)).abs() > 2 || sys::frame_rect(h) != win { return; }
        let _ = self.bye.prepare(&self.g, h, win, &im, win.right - win.left < self.sw);
        mark("farewell ready");
    }
    /// Lumen itself is about to close this window.
    fn close_softly(&mut self, h: HWND) {
        if self.cfg.bye && !self.plain() && h == self.front && sys::is_app_window(h) && unsafe { !IsIconic(h).as_bool() } {
            if !self.bye.holds(h.0 as isize) { self.ask_bye(h, sys::frame_rect(h)); self.take_bye(Duration::from_millis(120)); }
            self.native_pause();
            self.bye.cover();
        }
        unsafe { let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)); }
    }
    /// A window vanished: closed, or put into the tray.
    fn left(&mut self, h: HWND) {
        if !self.bye.holds(h.0 as isize) || unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() } && !sys::cloaked(h) { return; }
        if unsafe { IsIconic(h).as_bool() } { return self.drop_bye(); }
        let pace = [0.72, 1.0, 1.4][self.cfg.pace.min(2) as usize];
        if self.bye.go(&self.g, h.0 as isize, pace) { mark("farewell"); }
    }

    /// Windows minimized this one by itself: follow it down.
    fn pour(&mut self, h: HWND) {
        // still on: Windows already animates this one (Win+D, keyboard)
        if !self.cfg.genie || self.plain() || sys::native_animation() { return; }
        let (Some(win), Some(to)) = (self.rects.get(&(h.0 as isize)).copied(), self.icon_rect(h)) else { return };
        self.genie = None;
        self.genie = genie::Genie::start(self.genie_h, h, win, to, false);
    }

    /// A picture for the way back, taken as soon as the mouse button goes down.
    fn take(&mut self, h: HWND) {
        if !self.cfg.genie || self.plain() || self.taken.as_ref().is_some_and(|t| t.0 == h.0 as isize && t.2.elapsed() < Duration::from_millis(1500)) { return; }
        let (tx, rx) = channel();
        let _ = self.shots.send(shot::Ask::Take(h.0 as isize, tx));
        self.taken = Some((h.0 as isize, rx, Instant::now()));
    }

    /// Lays the live picture over the window first and only then lets the window go.
    fn send_down(&mut self, h: HWND) {
        self.let_down(true);
        self.end_flight();
        self.wanted = None;
        self.remember(h);
        self.native_pause();
        self.take(h);
        if self.cfg.genie && !self.plain() && self.genie.is_none() {
            if let (Some(win), Some(to)) = (self.rects.get(&(h.0 as isize)).copied(), self.icon_rect(h)) {
                self.genie = genie::Genie::start(self.genie_h, h, win, to, true);
                
            }
        }
        // the picture is being taken; meanwhile everything else keeps moving
        self.down = Some((h, self.taken.take().map(|t| t.1), Instant::now()));
        if self.genie.is_none() { self.let_down(true); }
    }
    /// Lets the window go once its picture is there, or when that takes too long. True while it waits.
    fn let_down(&mut self, now: bool) -> bool {
        let Some((h, rx, t)) = &self.down else { return false };
        let t = t.elapsed();
        // the live picture needs a moment to lie over the window
        let ready = rx.as_ref().is_none_or(|r| r.try_recv() != Err(TryRecvError::Empty)) && t > Duration::from_millis(12);
        if !now && !ready && t < Duration::from_millis(90) { return true; }
        mark("minimize asked");
        unsafe { let _ = ShowWindowAsync(*h, SW_MINIMIZE); }
        self.down = None;
        false
    }

    /// Fetches the picture of a hidden window while the cursor is still on its way to the click.
    fn prepare(&mut self, h: HWND) {
        let k = h.0 as isize;
        if self.pic.as_ref().is_some_and(|p| p.0 == k) || self.wanted.is_some_and(|w| w.0 == k && w.1.elapsed() < Duration::from_secs(3)) { return; }
        self.wanted = Some((k, Instant::now()));
        let (tx, rx) = channel();
        let tid = self.out.tid;
        let _ = self.shots.send(shot::Ask::Load(k, Box::new(move |i| { let _ = tx.send(i); unsafe { let _ = PostThreadMessageW(tid, WM_NULL, WPARAM(0), LPARAM(0)); } })));
        self.coming = Some((k, rx));
    }
    fn receive(&mut self, wait: Duration) {
        let Some((k, rx)) = &self.coming else { return };
        let r = if wait.is_zero() { rx.try_recv().map_err(|e| e == TryRecvError::Empty) } else { rx.recv_timeout(wait).map_err(|e| e == RecvTimeoutError::Timeout) };
        let k = *k;
        match r {
            Ok(Some(im)) => {
                let s = self.g.s;
                let sf = self.g.surface(im.w as f32 / s, im.h as f32 / s, 1.0, |c| if (im.w as i32) < self.sw - 2 { c.round_image(&im, 0.0, 0.0, im.w as f32 / s, im.h as f32 / s, 8.0) } else { c.image(&im, 0.0, 0.0, im.w as f32 / s, im.h as f32 / s) });
                self.pic = sf.ok().map(|f| (k, f, im.w as i32, im.h as i32));
                if let (Some(p), None) = (&self.pic, &self.flight) { let _ = self.stage.preload(&self.g, &p.1); }
                self.coming = None;
            }
            Err(true) => {}
            _ => self.coming = None,
        }
    }

    /// Brings a hidden window back, or one that lay behind others and has nothing to show at once.
    fn bring_back(&mut self, h: HWND) {
        self.let_down(true);
        self.end_flight();
        self.genie = None;
        let k = h.0 as isize;
        let covered = unsafe { !IsIconic(h).as_bool() };
        if covered { self.remember(h); }
        if self.cfg.genie && !self.plain() {
            self.prepare(h);
            self.receive(Duration::from_millis(if covered { 25 } else { 60 }));
            let win = self.rects.get(&k).copied().or_else(|| sys::landing(h));
            if let (Some(win), Some(from)) = (win, self.icon_rect(h)) {
                let (w, hh) = (win.right - win.left, win.bottom - win.top);
                // a picture of another size would jump when it lands
                let pic = self.pic.take().filter(|p| p.0 == k && (w - p.2).abs() < 3 && (hh - p.3).abs() < 3);
                let look = match &pic {
                    Some(p) => Some(flight::Look::Pic(&p.1)),
                    None if covered => None,
                    None => self.dock.face(h).map(|b| flight::Look::Icon(b, device::dark())),
                };
                if let (Some(look), true) = (look, w > 40 && hh > 40) {
                    self.native_pause();
                    let from = if covered { RECT { left: win.left + w / 60, top: win.top + hh / 60, right: win.right - w / 60, bottom: win.bottom - hh / 60 } } else { from };
                    self.flight = self.stage.start(&self.g, look, h, win, from, w < self.sw, covered).ok();
                    mark("flight");
                }
            }
        }
        self.wanted = None;
        if self.flight.is_none() { self.stage.end(); if !covered { self.native_resume(true); } sys::activate(h); }
    }

    fn end_flight(&mut self) {
        if let Some(f) = self.flight.take() { self.stage.end(); if unsafe { IsIconic(f.src).as_bool() } { sys::activate(f.src); } }
    }

    /// Drives the flight; true while something moves.
    fn fly(&mut self, dt: f32) -> bool {
        let Some(f) = &mut self.flight else { return false };
        let (now, h) = (f.step(dt), f.src);
        match now {
            flight::Now::Wake => {
                mark("restore asked");
                sys::activate(h);
                let (out, k) = (self.out.clone(), h.0 as isize);
                let _ = self.shots.send(shot::Ask::Watch(k, Box::new(move || out.send(Res::Drawn(k)))));
            }
            flight::Now::Done => { mark("landed"); self.flight = None; self.stage.end(); return false; }
            flight::Now::Fly => {}
        }
        true
    }

    fn click(&mut self, i: usize) {
        match self.dock.items[i].kind {
            Kind::Pad => self.toggle_pad(),
            Kind::Trash => sys::open("shell:RecycleBinFolder", ""),
            Kind::Sep => {}
            Kind::App => {
                let w = self.dock.items[i].wins.clone();
                if w.is_empty() { self.dock.launch(i); return; }
                unsafe {
                    if w.contains(&self.front) && !IsIconic(self.front).as_bool() {
                        if w.len() == 1 { self.send_down(w[0]); }
                        else { self.toggle_view(Some(w)); }
                    } else if let Some(&h) = w.iter().find(|h| !IsIconic(**h).as_bool()) { self.bring_back(h); }
                    else { self.bring_back(w[0]); }
                }
            }
        }
    }

    fn dock_menu(&mut self, i: Option<usize>) {
        let app = i.filter(|&i| self.dock.items[i].kind == Kind::App);
        let mut m: Vec<(usize, String, bool)> = vec![];
        if let Some(i) = app {
            let it = &self.dock.items[i];
            for (n, &h) in it.wins.iter().enumerate().take(12) { m.push((100 + n, sys::title_of(h).chars().take(60).collect(), h == self.front)); }
            if !it.wins.is_empty() { m.push((0, String::new(), false)); }
            m.push((1, tr("Mở cửa sổ mới", "New window").into(), false));
            m.push((2, tr("Giữ trên dock", "Keep in dock").into(), it.pinned));
            m.push((5, tr("Đây là game", "This is a game").into(), self.kinds.of(&it.app, "") == Some(sense::Kind::Game)));
            m.push((6, tr("App tài chính, bảo mật", "Money or security app").into(), guard::is(&it.app)));
            if !it.wins.is_empty() { m.push((3, if it.wins.len() > 1 { tr("Đóng tất cả cửa sổ", "Close all windows").into() } else { tr("Đóng cửa sổ", "Close window").into() }, false)); }
        } else if i.is_some_and(|i| self.dock.items[i].kind == Kind::Trash) {
            m.push((1, tr("Mở thùng rác", "Open Recycle Bin").into(), false));
            m.push((4, tr("Dọn sạch thùng rác…", "Empty Recycle Bin…").into(), false));
        } else {
            m = self.settings_menu();
        }
        let from = i.map(|i| { let it = &self.dock.items[i]; (it.app.key.clone(), it.wins.iter().map(|h| h.0 as isize).collect()) });
        self.popup(menu::For::Dock(from), &m);
    }

    fn dock_chosen(&mut self, c: usize, key: String, wins: Vec<isize>) {
        // the dock may have changed since the menu opened
        let i = self.dock.items.iter().position(|i| i.app.key == key);
        match c {
            1 => if let Some(i) = i { self.dock.launch(i) },
            2 => if let Some(i) = i { let on = !self.dock.items[i].pinned; self.dock.pin(i, on); self.save_pins(); },
            3 => for h in wins { self.close_softly(HWND(h as _)); },
            // Windows shows its own confirmation
            4 => unsafe { let _ = SHEmptyRecycleBinW(None, None, 0); },
            5 => if let Some(i) = i { let a = self.dock.items[i].app.clone(); let game = self.kinds.of(&a, "") == Some(sense::Kind::Game); self.kinds.set(&a, if game { sense::Kind::Other } else { sense::Kind::Game }); },
            6 => if let Some(i) = i { let a = self.dock.items[i].app.clone(); self.kinds.set(&a, if guard::is(&a) { sense::Kind::Plain } else { sense::Kind::Safe }); },
            n if n >= 100 => if let Some(&h) = wins.get(n - 100) { sys::activate(HWND(h as _)); },
            n => self.setting(n),
        }
    }

    fn save_pins(&mut self) { self.cfg.pins = Some(self.dock.pins()); self.cfg.save(); }

    fn settings_menu(&self) -> Vec<(usize, String, bool)> {
        let c = &self.cfg;
        vec![(29, tr("Cài đặt Lumen…", "Lumen settings…").into(), false), (0, String::new(), false), (20, tr("Phóng to icon khi rê chuột", "Magnify icons").into(), c.magnify), (22, tr("Tự ẩn dock", "Hide the dock").into(), c.autohide)]
    }

    fn setting(&mut self, n: usize) {
        match n {
            20 => self.cfg.magnify ^= true,
            21 => self.cfg.genie ^= true,
            22 => { self.cfg.autohide ^= true; self.dock_edges(false); }
            23 => self.cfg.ram_auto ^= true,
            24 => sys::set_autostart(!sys::autostart()),
            25 => return self.show_tray(),
            26 => return sys::open("notepad.exe", &format!("\"{}\"", config::dir().join("config.txt").display())),
            27 => { self.quit = Some(false); return; }
            29 => return self.open_prefs(0),
            _ => return,
        }
        self.cfg.save();
        self.draw_panel();
        self.dock.wake();
    }

    fn logo_menu(&mut self) {
        // the press that closed it must not open it again
        if std::mem::take(&mut self.shut) { return; }
        let on = self.focus.as_ref().map(|f| (f.mode, if f.mode.timed() { bells::down(f.left()) } else { tr("Đang bật", "On").into() }));
        self.show_menu(menu::For::Home, menu::home(on));
    }

    fn home_chosen(&mut self, c: usize) {
        match c {
            40 => sys::open("ms-settings:", ""),
            41 => self.toggle_tasks(),
            47 => self.toggle_bells(),
            48 => self.toggle_clips(false),
            49 => self.toggle_view(None),
            50 => self.toggle_modes(),
            n if (menu::MODES..menu::MODES + 4).contains(&n) => self.toggle_mode(Mode::ALL[n - menu::MODES]),
            43 => sys::open("rundll32.exe", "user32.dll,LockWorkStation"),
            44 => unsafe { let _ = SetSuspendState(0, 0, 0); },
            45 => sys::open("shutdown.exe", "/r /t 0"),
            46 => sys::open("shutdown.exe", "/s /t 0"),
            n => self.setting(n),
        }
    }

    fn popup(&mut self, from: menu::For, m: &[(usize, String, bool)]) { let l = menu::list(&self.g, m); self.show_menu(from, l); }

    /// Under the moon, above the dock, or beside the cursor.
    fn show_menu(&mut self, from: menu::For, l: (Vec<menu::Item>, f32, f32)) {
        self.drop_menu();
        let s = self.g.s;
        let (w, h) = (l.1 + 2.0 * card::M, l.2 + 2.0 * card::M);
        let mut c = POINT::default();
        unsafe { let _ = GetCursorPos(&mut c); }
        let (cx, cy, sw, sh) = (c.x as f32 / s, c.y as f32 / s, self.sw as f32 / s, self.sh as f32 / s);
        let (x, y, up) = match &from {
            menu::For::Home => (-4.0, bar::H - 6.0, false),
            menu::For::Dock(_) => (cx - w / 2.0, self.area.1 as f32 / s - h + 6.0, true),
            menu::For::Row(..) => (cx - card::M, if cy + h > sh { cy - h + card::M } else { cy - card::M }, cy + h > sh),
        };
        let (x, y) = (x.clamp(-4.0, (sw - w + 4.0).max(0.0)), y.max(0.0));
        let grow = if matches!(from, menu::For::Home) { 23.0 - x } else { (cx - x).clamp(0.0, w) };
        let Ok(hw) = window(w!("Lumen menu"), TOOL, (x * s) as i32, (y * s) as i32, (w * s) as i32, (h * s) as i32) else { return };
        let Ok(m) = menu::Menu::new(&self.g, hw, l, grow, up, from) else { unsafe { let _ = DestroyWindow(hw); } return };
        self.menu = Some(m);
        self.show_card(hw);
    }

    fn drop_menu(&mut self) { if let Some(m) = self.menu.take() { let h = m.card.h; drop(m); unsafe { let _ = DestroyWindow(h); } } }

    /// Gives the keyboard back to where it was before the menu.
    fn after_menu(&mut self) {
        let Some(m) = &mut self.menu else { return };
        m.card.closing = true;
        let to = if let (menu::For::Row(..), Some(p)) = (&m.from, &self.panel) { p.card.h } else { self.front };
        unsafe { if GetForegroundWindow() == m.card.h { let _ = SetForegroundWindow(to); } }
        self.dock.cursor = None;
        self.dock.wake();
    }

    fn menu_event(&mut self, h: HWND, m: u32, w: usize, x: f32, y: f32) {
        let Some(k) = &mut self.menu else { return };
        if k.card.closing { return; }
        let hit = k.hit(x, y);
        let mut go = None;
        match m {
            WM_ACTIVATE if w & 0xffff == 0 => {
                let f = unsafe { GetForegroundWindow() };
                if f == h { return; }
                k.card.closing = true;
                if let (menu::For::Row(..), Some(p)) = (&k.from, &mut self.panel) { if p.card.h != f { p.card.closing = true; } }
            }
            WM_MOUSEMOVE => k.point(hit),
            WM_MOUSELEAVE => k.point(None),
            WM_LBUTTONUP | WM_RBUTTONUP => go = hit,
            WM_KEYDOWN => match VIRTUAL_KEY(w as u16) {
                VK_ESCAPE => return self.after_menu(),
                VK_DOWN | VK_RIGHT | VK_TAB => k.arrow(1),
                VK_UP | VK_LEFT => k.arrow(-1),
                VK_RETURN | VK_SPACE => go = k.chosen(),
                _ => {}
            },
            _ => {}
        }
        let Some(c) = go.and_then(|n| k.take(n)) else { return };
        let from = std::mem::replace(&mut k.from, menu::For::Home);
        let row = matches!(from, menu::For::Row(..));
        if row { if let Some(p) = &self.panel { unsafe { let _ = SetForegroundWindow(p.card.h); } } }
        self.after_menu();
        match from {
            menu::For::Home => self.home_chosen(c),
            menu::For::Dock(None) => self.setting(c),
            menu::For::Dock(Some((key, wins))) => self.dock_chosen(c, key, wins),
            menu::For::Row(n, u) => self.row_chosen(c, n, u),
        }
    }

    /// Lends the real taskbar for its tray icons; `second` takes it back.
    fn show_tray(&mut self) {
        self.peek = Some(Instant::now());
        unsafe { let _ = ShowWindow(self.dock_view, SW_HIDE); let _ = ShowWindow(self.dock_in, SW_HIDE); }
        sys::show_taskbar();
        sys::chord(&[VK_LWIN, VK_B]);
    }

    fn bar_click(&mut self, h: Hit) {
        match h {
            Hit::Logo => self.logo_menu(),
            Hit::Tray => self.show_tray(),
            Hit::Ram => self.toggle_panel(),
            Hit::Cpu => self.toggle_tasks(),
            Hit::Bell => self.toggle_bells(),
            Hit::Clip => self.toggle_clips(false),
            Hit::Quick | Hit::Volume | Hit::Clock => self.toggle_pop(h),
        }
    }

    // ---- events ----

    fn track(&mut self, h: HWND) {
        if self.tracked.insert(h.0 as isize) {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            unsafe { let _ = TrackMouseEvent(&mut t); }
        }
    }

    fn handle(&mut self, e: Ev) {
        let s = self.g.s;
        if let Ev::Win(ev, h) = &e { if [EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND].contains(ev) { mark(&format!("event {ev:x} {:?}", h.0)); } }
        match e {
            Ev::Win(ev, h) => match ev {
                EVENT_SYSTEM_FOREGROUND => {
                    // a question of the program must not lie under the picture
                    if self.bye.covering() && unsafe { GetForegroundWindow() } != self.front && sys::is_app_window(self.front) { self.drop_bye(); }
                    self.front_changed();
                }
                EVENT_SYSTEM_MOVESIZEEND => self.remember(h),
                EVENT_SYSTEM_CAPTURESTART if self.bye.holds(unsafe { GetAncestor(h, GA_ROOT) }.0 as isize) => { self.native_pause(); self.bye.cover(); }
                EVENT_SYSTEM_CAPTURESTART => if sys::on_minimize_button(h, s) { let h = unsafe { GetAncestor(h, GA_ROOT) }; self.remember(h); self.native_pause(); self.take(h); self.taken = None; },
                EVENT_SYSTEM_MINIMIZESTART => { self.drop_bye(); if let Some(g) = self.genie.as_ref().filter(|g| g.source() == h) { g.go(); } if self.genie.as_ref().is_none_or(|g| g.source() != h) { self.pour(h); } self.dirty.get_or_insert_with(Instant::now); }
                EVENT_OBJECT_NAMECHANGE => if h == self.front && sys::is_app_window(h) {
                    let t = sys::title_of(h);
                    self.bar.info.title = if t == self.bar.info.app { String::new() } else { t };
                    self.bar.draw(&self.g);
                },
                _ => {
                    if ev == EVENT_OBJECT_SHOW && self.peek.is_none() && matches!(sys::class_of(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { sys::hide_taskbar(); }
                    if ev != EVENT_OBJECT_SHOW {
                        self.left(h);
                        if let Some(v) = &mut self.view { v.sync(&self.g, |k| { let k = HWND(k as _); unsafe { IsWindow(Some(k)).as_bool() && IsWindowVisible(k).as_bool() } }); }
                    }
                    self.dirty.get_or_insert_with(Instant::now);
                }
            },
            Ev::Msg(h, m, w, l) => {
                let (px, py) = xy(l);
                let (x, y) = (px / s, py / s);
                // another size of everything: start afresh, as with another resolution
                if m == WM_DPICHANGED { if sys::scale() != s { self.quit = Some(true); } return; }
                if m == WM_MOUSEMOVE { self.track(h); }
                if m == WM_MOUSELEAVE { self.tracked.remove(&(h.0 as isize)); }
                // the dock and the bar never take the focus, so a press on them has to close an open menu
                if m == WM_LBUTTONDOWN || m == WM_RBUTTONDOWN {
                    self.shut = false;
                    if let Some(k) = self.menu.as_mut().filter(|k| k.card.h != h && !k.card.closing) { k.card.closing = true; self.shut = h == self.bar_h && matches!(k.from, menu::For::Home); }
                }
                if h == self.main {
                    match m {
                        WM_TIMER => self.second(),
                        WM_CLOSE => self.quit = Some(false),
                        WM_CLIPBOARDUPDATE => { if self.snip.as_ref().is_some_and(|s| s.1 && s.0.elapsed().as_secs() < 120) && clip::has_picture() { self.paste_pic(300); } let _ = self.clip_tx.send(clip::Ask::Grab); }
                        clip::OPEN => self.toggle_clips(true),
                        clip::VIEW => self.toggle_view(None),
                        SHOW => if !matches!(self.pop, Some(Pop::Prefs(_))) { self.open_prefs(0) },
                        TEST_OPEN => match w { 0 => self.toggle_tasks(), 1 => self.toggle_bells(), 2 => self.toggle_panel(), 3 => self.toggle_pop(Hit::Quick), 4 => self.toggle_pop(Hit::Clock), 5 => self.logo_menu(), 6 => self.dock_menu(Some(1)), 7 => self.row_menu(0), 8 => self.dock_menu(None), 9 => self.toggle_mode(Mode::Quiet), 20 => self.toggle_pad(), 21 => self.toggle_view(None), 22 => self.toggle_modes(), 24 => if let Some(i) = self.dock.items.iter().position(|i| i.wins.len() > 1) { let w = self.dock.items[i].wins.clone(); self.toggle_view(Some(w)); }, 23 => { self.film_end = Some(focus::now() + 62); self.film_pick = 1; } 30..=33 => self.toggle_mode(Mode::ALL[w - 30]), n if n < 10 => {} n => self.open_prefs(n - 10) },
                        clip::ALT => self.alt_key(w == 1),
                        TEST_BYE => { self.sham = (w != 0).then_some(w as isize); if l == 1 { self.bye.cover(); } }
                        TEST_TOGGLE => {
                            let t = HWND(w as _);
                            mark(if l == 1 { "hover" } else { "toggle" });
                            unsafe {
                                if l == 1 { self.dock.cursor = Some(self.sw as f32 / s / 2.0); self.prepare(t); }
                                else if IsIconic(t).as_bool() { self.bring_back(t); self.dock.cursor = None; }
                                else { self.send_down(t); }
                            }
                        }
                        WM_DISPLAYCHANGE => if unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) } != (self.sw, self.sh) { self.quit = Some(true) },
                        WM_ENDSESSION if w != 0 => sys::restore_taskbar(),
                        _ if m == CREATED.get() => { sys::hide_taskbar(); self.dock_edges(true); self.layer(); }
                        _ => {}
                    }
                } else if h == self.dock_in {
                    let sx = self.area.0 as f32 / s + x;
                    match m {
                        WM_MOUSEMOVE => {
                            if let Some((i, x0)) = self.press {
                                if self.dock.drag.is_none() && (sx - x0).abs() > 8.0 && self.dock.items.get(i).is_some_and(|i| i.kind == Kind::App) { self.dock.drag = Some(i); }
                            }
                            self.dock.cursor = Some(sx);
                            self.dock.drag_to(sx);
                            let over = self.dock.hit(sx).map(|i| self.dock.items[i].wins.clone()).filter(|w| self.cfg.genie && !w.is_empty() && !w.contains(&self.front));
                            if let Some(w) = over { self.prepare(w.iter().copied().find(|h| unsafe { !IsIconic(*h).as_bool() }).unwrap_or(w[0])); }
                            // a click here would send the window in front away: its picture is ready by then
                            else if self.cfg.genie && self.dock.hit(sx).is_some_and(|i| self.dock.items[i].wins == [self.front]) { self.take(self.front); }
                        }
                        // test runs post fake mouse moves, which Windows answers with a leave at once
                        WM_MOUSELEAVE => if !(cfg!(debug_assertions) && std::env::var_os("LUMEN_DATA").is_some()) { self.dock.cursor = None },
                        WM_LBUTTONDOWN => {
                            self.press = self.dock.hit(sx).map(|i| (i, sx));
                            self.dock.press(self.press.map(|p| p.0));
                            unsafe { SetCapture(h); }
                            // this click may hide the window in front
                            if self.press.is_some_and(|p| self.dock.items[p.0].wins == [self.front]) && unsafe { !IsIconic(self.front).as_bool() } { self.take(self.front); }
                        }
                        WM_LBUTTONUP => {
                            unsafe { let _ = ReleaseCapture(); }
                            let p = self.press.take();
                            self.dock.press(None);
                            if let Some(i) = self.dock.drag.take() { self.dock.pin(i, true); self.save_pins(); }
                            else if let (Some((i, _)), Some(j)) = (p, self.dock.hit(sx)) { if i == j { self.click(i); } }
                        }
                        WM_MBUTTONUP => if let Some(i) = self.dock.hit(sx) { if self.dock.items[i].kind == Kind::App { self.dock.launch(i); } },
                        WM_RBUTTONUP => { let i = self.dock.hit(sx); self.dock_menu(i); }
                        _ => {}
                    }
                    self.dock.wake();
                } else if h == self.bar_h {
                    match m {
                        WM_MOUSEMOVE => { if !self.near { self.near = true; self.wear(); } self.bar.over = self.bar.hit(x); self.bar.press(w & 1 == 1); }
                        WM_MOUSELEAVE => { self.near = false; self.wear(); self.bar.over = None; self.bar.press(false); }
                        WM_LBUTTONDOWN => self.bar.press(true),
                        WM_LBUTTONUP => { self.bar.press(false); if let Some(k) = self.bar.hit(x) { self.bar_click(k) } }
                        WM_RBUTTONUP => self.logo_menu(),
                        WM_MOUSEWHEEL => self.turn_volume((w >> 16) as u16 as i16 > 0),
                        _ => {}
                    }
                    self.bar.draw(&self.g);
                } else if h == self.isle_in {
                    match m {
                        WM_MOUSEMOVE => { let a = self.island.hit(x, y); self.island.enter(a); }
                        // as with the dock, made-up mouse moves are followed by a leave
                        WM_MOUSELEAVE => if !(cfg!(debug_assertions) && std::env::var_os("LUMEN_DATA").is_some()) || w == 1 { self.island.leave(); },
                        WM_LBUTTONUP => if let Some(a) = self.island.click(x, y) { self.island_act(a); },
                        WM_RBUTTONUP => self.logo_menu(),
                        WM_MOUSEWHEEL => { self.turn_volume((w >> 16) as u16 as i16 > 0); self.bar.draw(&self.g); }
                        _ => {}
                    }
                } else if self.banner.as_ref().is_some_and(|b| b.h == h) {
                    let hit = bells::Banner::hit(x, y);
                    let b = self.banner.as_mut().unwrap();
                    match m {
                        WM_MOUSEMOVE if b.over != hit => (b.over, b.dirty) = (hit, true),
                        WM_MOUSELEAVE => (b.over, b.dirty) = (None, true),
                        WM_LBUTTONUP => if let Some(again) = hit { self.answer(again); },
                        _ => {}
                    }
                } else if self.menu.as_ref().is_some_and(|k| k.card.h == h) {
                    self.menu_event(h, m, w, x, y);
                } else if self.pop.as_mut().is_some_and(|p| p.card().h == h) {
                    self.pop_event(h, m, w, x, y);
                } else if self.panel.as_ref().is_some_and(|p| p.card.h == h) {
                    let over = Panel::hit(self.panel.as_ref().unwrap().starts, x, y);
                    match m {
                        // a menu or a question of the card itself hands the focus back before this is read
                        WM_ACTIVATE if w & 0xffff == 0 && { let f = unsafe { GetForegroundWindow() }; f != h && !self.menu.as_ref().is_some_and(|k| k.card.h == f) } => self.panel.as_mut().unwrap().card.closing = true,
                        WM_KEYDOWN if w == VK_ESCAPE.0 as usize => self.panel.as_mut().unwrap().card.closing = true,
                        WM_MOUSEMOVE => { let p = self.panel.as_mut().unwrap(); if p.over != over { p.over = over; self.draw_panel(); } }
                        WM_LBUTTONUP => if let Some(a) = over { self.panel_act(a) },
                        WM_RBUTTONUP => if let Some(Act::Row(n) | Act::Close(n)) = over { self.row_menu(n) },
                        WM_MOUSEWHEEL => {
                            let max = self.starts.len().saturating_sub(panel::LINES);
                            let p = self.panel.as_mut().unwrap();
                            p.scroll = if (w >> 16) as u16 as i16 > 0 { p.scroll.saturating_sub(1) } else { (p.scroll + 1).min(max) };
                            self.draw_panel();
                        }
                        _ => {}
                    }
                } else if self.view.as_ref().is_some_and(|v| v.h == h && !v.closing) {
                    let v = self.view.as_mut().unwrap();
                    let (px, py) = (x * self.g.s, y * self.g.s);
                    match m {
                        WM_ACTIVATE if w & 0xffff == 0 => self.lose_view(),
                        WM_MOUSEMOVE => v.hover(&self.g, px, py),
                        WM_LBUTTONUP => match v.click(&self.g, px, py) { Some(Ok(k)) => self.leave_view(Some(k)), Some(Err(k)) => self.view_close(k), None => self.leave_view(None) },
                        WM_MBUTTONUP => if let Some(Ok(k)) = v.click(&self.g, px, py) { self.view_close(k); },
                        WM_KEYDOWN => match VIRTUAL_KEY(w as u16) {
                            VK_ESCAPE => self.leave_view(None),
                            VK_RETURN | VK_SPACE => { let k = v.chosen(); self.leave_view(k) }
                            VK_DELETE => if let Some(k) = v.chosen() { self.view_close(k); },
                            VK_LEFT => v.arrow(&self.g, -1, 0), VK_RIGHT | VK_TAB => v.arrow(&self.g, 1, 0), VK_UP => v.arrow(&self.g, 0, -1), VK_DOWN => v.arrow(&self.g, 0, 1),
                            _ => {}
                        },
                        _ => {}
                    }
                } else if self.pad.as_ref().is_some_and(|p| p.h == h && !p.closing) {
                    let p = self.pad.as_mut().unwrap();
                    match m {
                        WM_ACTIVATE if w & 0xffff == 0 => self.close_pad(false),
                        WM_MOUSEMOVE => p.hover(&self.g, x, y),
                        WM_LBUTTONUP if p.tab(x, y).is_some() => { let n = p.tab(x, y).unwrap() as u8; p.order(&self.g, n); self.cfg.order = n; self.cfg.save(); }
                        WM_MOUSEWHEEL => p.wheel((w >> 16) as u16 as i16 as f32 / 120.0),
                        WM_LBUTTONUP if p.solid(x, y) => if let Some(a) = p.act(x, y) { self.help_act(a); },
                        WM_LBUTTONUP => match p.at(x, y).and_then(|n| p.app(n)) { Some(a) => self.start(a), None => self.close_pad(true) },
                        WM_CHAR => {
                            match char::from_u32(w as u32) {
                                Some('\u{8}') => { p.query.pop(); }
                                // Ctrl+V: a picture to ask about, or text
                                Some('\u{16}') => {
                                    if p.help.is_some() && clip::has_picture() { return self.paste_pic(0); }
                                    let t = clip::copied(self.main).unwrap_or_default();
                                    p.query.extend(t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(500));
                                }
                                Some(c) if !c.is_control() && p.query.chars().count() < 500 => p.query.push(c),
                                _ => return,
                            }
                            p.typed(&self.g);
                        }
                        WM_KEYDOWN => match VIRTUAL_KEY(w as u16) {
                            VK_ESCAPE => self.close_pad(true),
                            // a question goes to the assistant, and so does what no app is called
                            VK_RETURN => match p.chosen() {
                                Some(a) if !p.asks() => self.start(a),
                                _ => self.ask_help(),
                            },
                            VK_TAB if p.help.as_ref().is_some_and(|h| h.pic.is_some()) || p.help.is_some() && !p.query.trim().is_empty() => self.ask_help(),
                            VK_LEFT => p.arrow(-1, 0), VK_RIGHT => p.arrow(1, 0), VK_UP => p.arrow(0, -1), VK_DOWN => p.arrow(0, 1),
                            VK_TAB => { let n = (p.plan().order + 1) % 3; p.order(&self.g, n); self.cfg.order = n; self.cfg.save(); }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
        }
    }

    /// One frame; true while anything moves.
    fn step(&mut self, dt: f32) -> bool {
        motion::set_pace([0.72, 1.0, 1.4][self.cfg.pace.min(2) as usize]);
        let real = dt * motion::pace();
        // after something held this thread up, what it moves goes on from where it was; a leap is what one sees as a hitch
        let dt = real.min(sys::screen_period().max(0.018) * motion::pace());
        let waits = self.let_down(false);
        if self.look.is_none_or(|l| l.0.elapsed().as_millis() as u32 >= l.1) && !self.bye.plays() { self.watch_close(); }
        self.take_bye(Duration::ZERO);
        let leaving = self.bye.step(real);
        lap(|| "bye".into());
        if self.genie.is_none() && self.flight.is_none() && !leaving && self.dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(90)) { self.refresh(); }
        lap(|| "refresh".into());
        // hides shortly after the cursor left, so that slipping off for a moment does not close it
        let held = self.dock.cursor.is_some() || self.press.is_some() || !self.cfg.autohide || self.menu.as_ref().is_some_and(|k| matches!(k.from, menu::For::Dock(_)));
        if held { self.seen = Instant::now(); }
        let hide = !held && self.seen.elapsed() > Duration::from_millis(self.cfg.hide_ms as u64);
        if hide != self.dock.hidden { self.dock.hidden = hide; self.dock.wake(); }
        let mut moving = self.dock.step(&self.g, dt, self.cfg.magnify && !self.plain()).unwrap_or(false);
        let s = self.g.s;
        let (x, y, w, h) = self.dock.area(self.sh as f32 / s);
        let a = ((x * s) as i32, (y * s) as i32, (w * s) as i32, (h * s).ceil() as i32);
        if a != self.area { self.area = a; unsafe { let _ = SetWindowPos(self.dock_in, None, a.0, a.1, a.2, a.3, SWP_NOZORDER | SWP_NOACTIVATE); } }
        lap(|| "dock".into());
        moving |= self.bar.step(dt);
        lap(|| "bar".into());
        moving |= self.island.step(&self.g, dt, !self.full);
        self.fit_island();
        lap(|| "island".into());
        moving |= self.fly(real) | leaving | waits;
        lap(|| "fly".into());
        self.receive(Duration::ZERO);
        lap(|| "picture".into());
        // pictures are large; none is kept once the dock is gone
        if hide && self.flight.is_none() && self.pic.take().is_some() { self.stage.end(); }
        self.soon = !held && !hide || self.island.waits();
        if let Some(g) = &mut self.genie { if g.runs() { moving = true; } else { let h = g.source(); self.genie = None; self.dock.gulp(h); } }
        if let Some(p) = &mut self.panel { match p.step(dt) { Some((m, d)) => { moving |= m; if d { self.draw_panel(); } } None => { let h = p.card.h; self.panel = None; self.g.trim(); unsafe { let _ = DestroyWindow(h); } } } }
        if let Some(p) = &mut self.pop {
            let h = p.card().h;
            match match p { Pop::Control(c) => c.step(&self.g, dt), Pop::Cal(c) => c.step(&self.g, dt), Pop::Clips(c) => c.step(&self.g, dt, &self.clips), Pop::Tasks(c) => c.step(&self.g, dt, &self.imgs), Pop::Bells(c) => c.step(&self.g, dt, &self.alarms), Pop::Modes(c) => c.step(dt), Pop::Prefs(c) => c.step(&self.g, dt, &self.cfg) } { Some(m) => moving |= m, None => { (self.pop, self.meter) = (None, None); self.g.trim(); unsafe { let _ = DestroyWindow(h); } } }
        }
        self.draw_modes();
        if let Some(k) = &mut self.menu { match k.step(&self.g, dt) { Some(m) => moving |= m, None => self.drop_menu() } }
        if let Some(b) = &mut self.banner { match b.step(&self.g, dt) { Some(m) => moving |= m, None => { let h = b.h; self.banner = None; unsafe { let _ = DestroyWindow(h); } } } }
        if let Some(p) = &mut self.pad { match p.step(dt) { Some(m) => moving |= m, None => {
            let h = p.h;
            self.pad = None;
            if let Some(s) = &mut self.snip { if !s.1 { s.1 = true; sys::open("ms-screenclip:", ""); } }
            HURRY.store(false, std::sync::atomic::Ordering::Relaxed);
            self.g.trim();
            unsafe { let _ = DestroyWindow(h); }
            let _ = self.req.send(Req::Apps);
        } } }
        if let Some(v) = &mut self.view { match v.step(dt) { Some(m) => moving |= m, None => {
            let (h, hidden) = (v.h, v.picked.filter(|k| v.hidden(*k)));
            self.view = None;
            self.g.trim();
            unsafe { let _ = DestroyWindow(h); }
            if let Some(k) = hidden { self.bring_back(HWND(k as _)); }
        } } }
        self.busy = moving;
        moving
    }
}

/// Whether a mode that was switched off by hand may come by itself again. A game is spared until it ends, however often one leaves it;
/// a film in a browser only until something else is in front, as the browser itself never ends.
fn forgets(m: Mode, front: bool, full: bool, runs: impl Fn() -> bool) -> bool { !front && (m == Mode::Film && !full || !runs()) }

/// A mode that came by itself, for which program, and for how many seconds that has been away.
struct Auto { mode: Mode, pid: u32, gone: u8 }

/// Asks every window of a program to close, politely: the app may still offer to save. False if it has none.
fn ask_close(exe: &str) -> bool {
    let w: Vec<HWND> = sys::app_windows().into_iter().filter(|&h| sys::proc_path(sys::pid_of(h)).is_some_and(|p| sys::file_name(&p) == exe)).collect();
    for &h in &w { unsafe { let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)); } }
    !w.is_empty()
}

/// What the memory card says before anything was done.
fn notes() -> ((String, String), (String, String)) {
    ((tr("Chưa dọn lần nào", "Not cleaned yet").into(), tr("Bấm vào một app để dọn, đóng hoặc giữ riêng app đó", "Click an app to clean, close or protect it").into()),
     (tr("App bị tắt vẫn còn trên máy", "Apps turned off stay installed").into(), tr("Nó chỉ chạy khi bạn mở. Gạt lại là bật như cũ", "They run only when opened. Flip to undo").into()))
}

/// What one cleaning brought, in two short lines.
fn result(o: &ram::Outcome, auto: bool, time: &str) -> (String, String) {
    if o.apps.is_empty() { return if o.refused { (tr("Chưa dọn sâu", "Deep clean skipped").into(), tr("Windows chưa được bạn cho phép", "Windows was not given permission").into()) } else { (tr("Không có app nền nào nên dọn", "No background app worth cleaning").into(), tr("App còn lại đang chạy, vừa dùng, hoặc thuộc Windows", "The rest is busy, just used, or part of Windows").into()) }; }
    // Windows writes trimmed pages out over the next seconds, so the second look is the honest one
    let mb = o.held.unwrap_or(o.freed);
    let pct = |f: f32| (f * 100.0).round();
    let first = if mb < 20 { tr("Máy đã gọn, gần như không có gì để dọn", "Already tidy, hardly anything to clean").into() }
        else { format!("{} {} ({}% → {}%)", if auto { tr("Đã tự giải phóng", "Freed by itself:") } else { tr("Đã giải phóng", "Freed") }, ram::size((mb as u64) << 20), pct(o.was), pct(o.is)) };
    // names only: what leaves a program is partly kept compressed, so its figure would not add up to the gain
    let names = o.apps.iter().take(3).map(|(n, _)| n.trim_end_matches(".exe")).collect::<Vec<_>>().join(", ");
    let more = o.apps.len().saturating_sub(3);
    (first, format!("{time} · {names}{}", if more > 0 { say!(" và {more} app khác", " and {more} more") } else { String::new() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_note_says_what_happened() {
        let mut o = ram::Outcome { freed: 100, was: 0.752, is: 0.68, apps: ["a.exe", "b.exe", "c.exe", "d.exe"].map(|n| (n.to_string(), 1)).to_vec(), ..Default::default() };
        o.held = Some(1229);
        assert_eq!(result(&o, false, "14:05"), ("Đã giải phóng 1.2 GB (75% → 68%)".into(), "14:05 · a, b, c và 1 app khác".into()));
        o.held = Some(3);
        assert!(result(&o, false, "").0.starts_with("Máy đã gọn"));
        assert!(result(&ram::Outcome { refused: true, ..Default::default() }, false, "").0.starts_with("Chưa dọn sâu"));
    }
}

fn run() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _dq = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE })?;
        let hi: HINSTANCE = GetModuleHandleW(None)?.into();
        for n in [w!("LumenWin"), w!("LumenMain")] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hi, lpszClassName: n, hCursor: LoadCursorW(None, IDC_ARROW)?, hbrBackground: HBRUSH::default(), ..Default::default() });
        }
        CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let mut l = Lumen::new()?;
        let mut log: Vec<String> = vec![];
        let (mut m, mut last, mut moving) = (MSG::default(), Instant::now(), true);
        while l.quit.is_none() {
            if !moving {
                // Sleep until something happens; wake for a pending refresh.
                let ms = if l.dirty.is_some() || l.soon { 95 } else { u32::MAX }.min(l.look.map_or(u32::MAX, |k| k.1));
                MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                last = Instant::now() - Duration::from_secs_f32(sys::screen_period().clamp(0.004, 0.034));
            }
            LAPS.with_borrow_mut(|p| p.from = Instant::now());
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
            lap(|| "messages".into());
            l.results();
            lap(|| "results".into());
            while let Some(e) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
                let k = match &e { Ev::Msg(_, m, ..) => format!("msg{m:x}"), Ev::Win(e, _) => format!("win{e:x}") };
                l.handle(e);
                lap(|| k);
            }
            let now = Instant::now();
            let dt = motion::frame_time((now - last).as_secs_f32(), if moving { sys::screen_period() } else { 0.0 });
            last = now;
            let on = l.genie.is_some() || l.flight.is_some() || l.bye.plays();
            moving = l.step(dt);
            let work = now.elapsed();
            lap(|| "rest".into());
            lap_end(if moving { dt / sys::screen_period().max(0.004) } else { 1.0 });
            sys::keep_pace(moving);
            if on || work.as_millis() > 5 { mark(&format!("frame dt {:.1} work {:.1}", dt * 1000.0, work.as_secs_f32() * 1000.0)); }
            if moving { let _ = DwmFlush(); } else { lap_save(); }
            // debug builds keep frame times, so that smoothness is measured and not guessed
            if cfg!(debug_assertions) {
                if moving { log.push(format!("{} {:.1} {:.2}\n", if on { "fly" } else if l.pad.is_some() { "pad" } else { "dock" }, dt * 1000.0, work.as_secs_f32() * 1000.0)); }
                else if !log.is_empty() { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(config::dir().join("frames.txt")) { let _ = f.write_all(log.drain(..).collect::<String>().as_bytes()); } }
            }
        }
        l.native_resume(true);
        for h in [l.bar_h, l.dock_in] { sys::appbar_remove(h); }
        if l.quit == Some(true) {
            // the screen changed: start afresh at the new size
            if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).arg("--again").spawn(); }
        } else { color::undo(); sys::restore_taskbar(); if let Some(f) = &l.focus { f.stop(); } }
        // skip teardown of the composition tree; the process ends here
        std::process::exit(0);
    }
}

/// Sits beside the running copy and brings the Windows taskbar back if that copy dies.
fn watch(pid: u32) {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return };
        let t = Instant::now();
        WaitForSingleObject(p, INFINITE);
        let mut c = 0;
        let _ = GetExitCodeProcess(p, &mut c);
        if c == 0 { return; }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        sys::restore_taskbar();
        // a crash gets a fresh start, someone ending the task does not
        let booting = windows::Win32::System::SystemInformation::GetTickCount64() < 300_000;
        if c > 0x8000_0000 && (booting || t.elapsed() > Duration::from_secs(20)) {
            if booting { std::thread::sleep(Duration::from_secs(3)); }
            if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).spawn(); }
        // nobody is left to end the quiet time
        } else { focus::undo(); color::undo(); }
    }
}

/// Real numbers for one cleaning on this PC, written to ram.txt.
#[cfg(debug_assertions)]
fn ram_test(auto: bool) {
    use std::fmt::Write;
    let mut o = String::new();
    let front = sys::proc_path(sys::pid_of(unsafe { GetForegroundWindow() })).map(|p| sys::file_name(&p)).unwrap_or_default();
    let base = sys::memory();
    let r = ram::clean(&ram::Job { front: front.clone(), auto, ..Default::default() });
    let _ = writeln!(o, "front {front}, before {:.1}%, avail {} MB, split {:?}", base.0 * 100.0, base.3, ram::split());
    for (n, b) in &r.apps { let _ = writeln!(o, "  {n} {}", ram::size(*b)); }
    let _ = writeln!(o, "freed {} MB", r.freed);
    for s in [10, 20] { std::thread::sleep(Duration::from_secs(10)); let _ = writeln!(o, "+{s}s: {:.1}%, gain {} MB", sys::memory().0 * 100.0, sys::memory().3 as i64 - base.3 as i64); }
    let _ = std::fs::write(config::dir().join("ram.txt"), o);
}

pub fn quit_running() {
    unsafe {
        let Ok(h) = FindWindowW(w!("LumenMain"), None) else { return };
        let p = OpenProcess(PROCESS_SYNCHRONIZE, false, sys::pid_of(h));
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        if let Ok(p) = p { WaitForSingleObject(p, 5000); let _ = CloseHandle(p); }
    }
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    // the download is this same program under the name "Lumen-Setup"
    if a.is_empty() && std::env::current_exe().is_ok_and(|e| install::is_setup(&e)) { a.push("--install".into()); }
    unsafe { let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    let com = || unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); };
    match a.first().map(String::as_str) {
        Some("--watch") => return watch(a.get(1).and_then(|p| p.parse().ok()).unwrap_or(0)),
        Some("--quit") => return quit_running(),
        Some("--restore") => { com(); return sys::restore_taskbar(); }
        Some("--deep-clean") => { ram::deep(); return; }
        #[cfg(debug_assertions)]
        Some("--ram-test") => return ram_test(a.get(1).map(String::as_str) == Some("auto")),
        #[cfg(debug_assertions)]
        Some("--devices") => {
            crate::sys::com();
            let t = Instant::now();
            let (s, c) = device::run(device::Ask::Read, &None);
            let ms = t.elapsed().as_millis();
            // writing the present value back shows whether the screen accepts one
            let set = s.bright.map(device::set_brightness);
            let _ = std::fs::write(config::dir().join("devices.txt"), format!("{ms} ms, wifi {:?}, bt {:?}, network named {}, bright {:?} settable {set:?}, dark {}, song {} cover {}\n", s.wifi, s.bt, !s.net.is_empty(), s.bright, s.dark, s.song.is_some(), c.flatten().is_some()));
            return;
        }
        #[cfg(debug_assertions)]
        Some("--startup-list") => {
            com();
            let l = startup::list(&sys::all_apps(), &startup::Usage::load());
            let _ = std::fs::write(config::dir().join("startup.txt"), l.iter().map(|e| format!("{} {} {} | {}\n", e.on, e.needed, e.name, e.icon)).collect::<String>());
            return;
        }
        Some("--install") => { com(); return install::install(); }
        Some("--uninstall") => { com(); return install::uninstall(a.iter().any(|x| x == "--quiet")); }
        _ => {}
    }
    unsafe {
        let Ok(m) = CreateMutexW(None, false, w!("Local\\Lumen-running")) else { return };
        let wait = if a.first().is_some_and(|x| x == "--again") { 6000 } else { 300 };
        let r = WaitForSingleObject(m, wait);
        if r != WAIT_OBJECT_0 && r != WAIT_ABANDONED {
            // it runs already: whoever clicked its icon wants to see something
            if let (true, Ok(h)) = (a.is_empty(), FindWindowW(w!("LumenMain"), None)) { let _ = AllowSetForegroundWindow(sys::pid_of(h)); let _ = PostMessageW(Some(h), SHOW, WPARAM(0), LPARAM(0)); }
            return;
        }
    }
    if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).args(["--watch", &std::process::id().to_string()]).spawn(); }
    if let Err(e) = run() {
        sys::restore_taskbar();
        let _ = std::fs::write(config::dir().join("error.txt"), format!("{e:?}"));
        // right after the PC came up, the desktop may not be ready yet: a few more tries, further and further apart
        let n: u64 = if a.first().is_some_and(|x| x == "--again") { a.get(1).and_then(|n| n.parse().ok()).unwrap_or(0) } else { 0 };
        if n < 5 {
            std::thread::sleep(Duration::from_secs(n + 1));
            if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new(e).args(["--again", &(n + 1).to_string()]).spawn(); }
        }
        std::process::exit(2);
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    #[test]
    fn a_game_mode_switched_off_stays_off_while_the_game_runs() {
        assert!(!forgets(Mode::Game, false, false, || true) && !forgets(Mode::Game, true, true, || true));
        assert!(forgets(Mode::Game, false, false, || false));
        assert!(forgets(Mode::Film, false, false, || true) && !forgets(Mode::Film, true, false, || true));
    }
}
