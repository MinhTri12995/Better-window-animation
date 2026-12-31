//! Everything that asks Windows for something: windows, apps, icons, the taskbar, battery, sound.
use crate::{config::{self, Pin}, gfx::Image};
use std::{collections::HashMap, path::Path};
use windows::{
    core::*,
    Win32::{
        Foundation::*, Graphics::{Dwm::*, Gdi::*}, Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        Storage::{EnhancedStorage::*, Packaging::Appx::GetApplicationUserModelId},
        System::{Com::{StructuredStorage::*, *}, Power::*, Registry::*, SystemInformation::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, Shell::{PropertiesSystem::*, *}, WindowsAndMessaging::*},
    },
};

/// Seconds between two pictures of the screen as it runs now, so a change of the refresh rate is noticed at once.
pub fn screen_period() -> f32 {
    let mut t = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    unsafe { if DwmGetCompositionTimingInfo(HWND::default(), &mut t).is_err() { return 0.0; } }
    let (n, d) = (t.rateRefresh.uiNumerator, t.rateRefresh.uiDenominator);
    if n == 0 { 0.0 } else { d as f32 / n as f32 }
}

/// Windows slows programs without a window in front down to save power. This one has to keep up with the screen;
/// it asks for full speed, and for a place ahead of busy apps, only while something moves.
pub fn keep_pace(on: bool) {
    use std::cell::Cell;
    thread_local!(static NOW: Cell<Option<bool>> = const { Cell::new(None) });
    if NOW.replace(Some(on)) == Some(on) { return; }
    let p = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED, StateMask: 0 };
    let auto = PROCESS_POWER_THROTTLING_STATE { ControlMask: 0, ..p };
    unsafe {
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, if on { &p } else { &auto } as *const _ as _, size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32);
        let _ = SetThreadPriority(GetCurrentThread(), if on { THREAD_PRIORITY_HIGHEST } else { THREAD_PRIORITY_NORMAL });
    }
}

/// The screen neither dims nor goes off while this is on; it ends with this program at the latest.
pub fn stay_awake(on: bool) {
    #[link(name = "kernel32")]
    unsafe extern "system" { fn SetThreadExecutionState(flags: u32) -> u32; }
    // continuous, display, system
    unsafe { SetThreadExecutionState(if on { 0x8000_0003 } else { 0x8000_0000 }); }
}

/// How much larger than at 96 dots per inch the main screen shows everything.
pub fn scale() -> f32 {
    use windows::Win32::UI::HiDpi::*;
    let (mut x, mut y) = (96, 96);
    unsafe { let _ = GetDpiForMonitor(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), MDT_EFFECTIVE_DPI, &mut x, &mut y); }
    x as f32 / 96.0
}

/// Time since the last key or mouse movement.
pub fn idle() -> std::time::Duration {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    unsafe { if !GetLastInputInfo(&mut i).as_bool() { return Default::default(); } std::time::Duration::from_millis(GetTickCount().wrapping_sub(i.dwTime) as u64) }
}

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
pub fn pw(v: &[u16]) -> PCWSTR { PCWSTR(v.as_ptr()) }
unsafe fn take(p: PWSTR) -> String { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }

// ---- apps and windows ----

#[derive(Clone, Debug, PartialEq)]
pub struct App { pub name: String, pub launch: String, pub key: String }

pub fn class_of(h: HWND) -> String { let mut b = [0u16; 128]; let n = unsafe { GetClassNameW(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }
pub fn title_of(h: HWND) -> String { let mut b = [0u16; 256]; let n = unsafe { GetWindowTextW(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]) }
pub fn pid_of(h: HWND) -> u32 { let mut p = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut p)); } p }

pub fn proc_path(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}

pub fn file_name(p: &str) -> String { p.rsplit(['\\', '/']).next().unwrap_or(p).to_lowercase() }

fn proc_aumid(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 512];
        let mut n = b.len() as u32;
        let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(p);
        (r == ERROR_SUCCESS && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
    }
}

fn window_aumid(h: HWND) -> Option<String> {
    unsafe {
        let s: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = s.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let t = take(PropVariantToStringAlloc(&v).ok()?);
        (!t.is_empty()).then_some(t)
    }
}

fn item_name(parse: &str, prop: bool) -> Option<String> {
    unsafe {
        let it: IShellItem2 = SHCreateItemFromParsingName(pw(&wide(parse)), None).ok()?;
        let s = if prop { take(it.GetString(&PKEY_FileDescription).ok()?) } else { take(it.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?) };
        (!s.trim().is_empty()).then(|| s.trim().to_string())
    }
}

pub fn app_from_exe(path: &str) -> App {
    let f = file_name(path);
    let stem = Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    App { name: item_name(path, true).unwrap_or(stem), launch: path.into(), key: format!("exe:{f}") }
}

pub fn app_from_aumid(id: &str) -> Option<App> {
    let launch = format!("shell:AppsFolder\\{id}");
    Some(App { name: item_name(&launch, false)?, launch, key: format!("app:{}", id.to_lowercase()) })
}

pub fn app_of(h: HWND) -> Option<App> {
    let pid = pid_of(h);
    let path = proc_path(pid)?;
    let low = path.to_lowercase();
    if low.ends_with("applicationframehost.exe") { return app_from_aumid(&window_aumid(h)?); }
    if low.contains("\\windowsapps\\") {
        if let Some(a) = proc_aumid(pid).and_then(|i| app_from_aumid(&i)) { return Some(a); }
    }
    Some(app_from_exe(&path))
}

pub fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe { let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut c as *mut _ as _, 4); }
    c != 0
}

pub fn is_app_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || pid_of(h) == GetCurrentProcessId() { return false; }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        let appw = ex.contains(WS_EX_APPWINDOW);
        if ex.contains(WS_EX_TOOLWINDOW) && !appw { return false; }
        if ex.contains(WS_EX_NOACTIVATE) && !appw { return false; }
        if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) && !appw { return false; }
        if GetWindowTextLengthW(h) == 0 || cloaked(h) { return false; }
        !matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Windows.UI.Core.CoreWindow")
    }
}

/// Front to back.
pub fn app_windows() -> Vec<HWND> {
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        if is_app_window(h) { (*(l.0 as *mut Vec<HWND>)).push(h); }
        true.into()
    }
    let mut v = Vec::new();
    unsafe { let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize)); }
    v
}

pub fn frame_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() { let _ = GetWindowRect(h, &mut r); }
    }
    r
}

/// Where a minimized window will come back to, for one that was never seen open.
pub fn landing(h: HWND) -> Option<RECT> {
    unsafe {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(h, &mut p).ok()?;
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromRect(&p.rcNormalPosition, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() { return None; }
        if p.flags.contains(WPF_RESTORETOMAXIMIZED) { return Some(m.rcWork); }
        // the stored place counts from the free part of the screen and includes the invisible border
        let (dx, dy, d) = (m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top, windows::Win32::UI::HiDpi::GetDpiForWindow(h).max(96));
        use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
        let b = GetSystemMetricsForDpi(SM_CXSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) - 1;
        let r = p.rcNormalPosition;
        Some(RECT { left: r.left + dx + b, top: r.top + dy, right: r.right + dx - b, bottom: r.bottom + dy - b })
    }
}

pub fn is_fullscreen(h: HWND, w: i32, hgt: i32) -> bool {
    if h.is_invalid() || cloaked(h) || pid_of(h) == unsafe { GetCurrentProcessId() } { return false; }
    if matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow" | "ForegroundStaging" | "MultitaskingViewFrame") { return false; }
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
        IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && r.left <= 0 && r.top <= 0 && r.right >= w && r.bottom >= hgt
    }
}

pub fn activate(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
        let _ = SetForegroundWindow(h);
    }
}

/// A thread with a name, so that tools can tell which one is busy.
/// COM for a worker. The shared apartment is held for good: when its last thread left, Windows took it down
/// under whoever was still using it.
pub fn com() {
    static HOLD: std::sync::Once = std::sync::Once::new();
    unsafe {
        HOLD.call_once(|| { let _ = windows::Win32::System::Com::CoIncrementMTAUsage(); });
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
}

pub fn spawn(name: &str, f: impl FnOnce() + Send + 'static) { let _ = std::thread::Builder::new().name(name.into()).spawn(f); }

/// Takes the keyboard also when Windows would rather leave it where it is.
pub fn to_front(h: HWND) {
    unsafe {
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
        let tie = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool();
        let _ = SetForegroundWindow(h);
        if tie { let _ = AttachThreadInput(me, other, false); }
    }
}

pub fn open(target: &str, args: &str) {
    let (t, a) = (wide(target), wide(args));
    unsafe { ShellExecuteW(None, w!("open"), pw(&t), if args.is_empty() { PCWSTR::null() } else { pw(&a) }, None, SW_SHOWNORMAL); }
}

/// Starts something without bringing it to the front.
pub fn open_low(target: &str) { let t = wide(target); unsafe { ShellExecuteW(None, w!("open"), pw(&t), None, None, SW_SHOWMINNOACTIVE); } }

/// Starts this program once as administrator and waits. False if the user said no.
pub fn run_as_admin(arg: &str) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let (e, a) = (wide(&exe.to_string_lossy()), wide(arg));
    let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: pw(&e), lpParameters: pw(&a), nShow: SW_HIDE.0, ..Default::default() };
    unsafe {
        if ShellExecuteExW(&mut i).is_err() || i.hProcess.is_invalid() { return false; }
        WaitForSingleObject(i.hProcess, 20000);
        let _ = CloseHandle(i.hProcess);
    }
    true
}

pub fn chord(keys: &[VIRTUAL_KEY]) {
    let k = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
    let mut v: Vec<INPUT> = keys.iter().map(|&x| k(x, false)).collect();
    v.extend(keys.iter().rev().map(|&x| k(x, true)));
    unsafe { SendInput(&v, size_of::<INPUT>() as i32); }
}

/// Every entry of the Start menu, sorted by name.
pub fn all_apps() -> Vec<App> {
    let mut out: Vec<App> = Vec::new();
    unsafe {
        let Ok(f) = SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None) else { return out };
        let Ok(e) = f.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let mut it = [None];
            let mut n = 0;
            if e.Next(&mut it, Some(&mut n)).is_err() || n == 0 { break; }
            let Some(i) = it[0].take() else { break };
            let (Ok(a), Ok(b)) = (i.GetDisplayName(SIGDN_NORMALDISPLAY), i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) else { continue };
            let (name, id) = (take(a), take(b));
            let low = fold(&name);
            if low.contains("uninstall") || low.starts_with("go cai dat") || id.starts_with("http") { continue; }
            out.push(App { name, launch: format!("shell:AppsFolder\\{id}"), key: format!("app:{}", id.to_lowercase()) });
        }
    }
    out.sort_by_key(|a| fold(&a.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// Lower case without Vietnamese marks, so "cai dat" finds "Cài đặt".
pub fn fold(s: &str) -> String {
    const T: [(&str, char); 7] = [
        ("àáảãạăằắẳẵặâầấẩẫậ", 'a'), ("èéẻẽẹêềếểễệ", 'e'), ("ìíỉĩị", 'i'), ("òóỏõọôồốổỗộơờớởỡợ", 'o'), // vi
        ("ùúủũụưừứửữự", 'u'), ("ỳýỷỹỵ", 'y'), ("đ", 'd'), // vi
    ];
    s.to_lowercase().chars().map(|c| T.iter().find(|(set, _)| set.contains(c)).map_or(c, |t| t.1)).collect()
}

pub fn default_pins() -> Vec<Pin> {
    let mut v = vec![Pin { name: "File Explorer".into(), launch: r"C:\Windows\explorer.exe".into(), key: "exe:explorer.exe".into() }];
    let dir = std::env::var("APPDATA").unwrap_or_default() + r"\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar";
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Some(t) = link_target(&e.path().to_string_lossy()) else { continue };
        let a = app_from_exe(&t);
        if !t.is_empty() && !v.iter().any(|p| p.key == a.key) {
            v.push(Pin { name: e.path().file_stem().unwrap_or_default().to_string_lossy().into(), launch: t, key: a.key });
        }
    }
    v
}

pub fn link_target(p: &str) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(pw(&wide(p)), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        let n = b.iter().position(|&c| c == 0)?;
        (n > 0).then(|| String::from_utf16_lossy(&b[..n]))
    }
}

pub fn icon(parse: &str, px: i32) -> Option<Image> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(pw(&wide(parse)), None).ok()?;
        let bmp = f.GetImage(SIZE { cx: px, cy: px }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let mut m = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _));
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut d = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let n = GetDIBits(dc, bmp, 0, h as u32, Some(d.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        if n == 0 { return None; }
        if d.as_chunks::<4>().0.iter().all(|p| p[3] == 0) { d.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255); }
        // Some icons come back with straight alpha; a colour above its alpha gives them away.
        if d.as_chunks::<4>().0.iter().any(|p| p[..3].iter().any(|&c| c > p[3])) {
            d.as_chunks_mut::<4>().0.iter_mut().for_each(|p| for i in 0..3 { p[i] = (p[i] as u32 * p[3] as u32 / 255) as u8; });
        }
        Some(Image { w: w as u32, h: h as u32, px: d })
    }
}

// ---- Windows' own minimize animation ----

pub fn native_animation() -> bool {
    let mut a = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: 0 };
    unsafe { let _ = SystemParametersInfoW(SPI_GETANIMATION, a.cbSize, Some(&mut a as *mut _ as _), Default::default()); }
    a.iMinAnimate != 0
}
fn still_file() -> std::path::PathBuf { config::dir().join("animation.txt") }
/// Never written to the user's profile. The marker lets `restore_taskbar` undo it after a crash.
pub fn set_native_animation(on: bool) {
    let mut a = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: on as i32 };
    if on { let _ = std::fs::remove_file(still_file()); } else { let _ = std::fs::write(still_file(), "off"); }
    unsafe { let _ = SystemParametersInfoW(SPI_SETANIMATION, a.cbSize, Some(&mut a as *mut _ as _), Default::default()); }
}

/// Is the cursor pressing the minimize button of this window? Apps that draw their own title bar
/// do not say so; there the usual place of the button decides.
pub fn on_minimize_button(h: HWND, s: f32) -> bool {
    unsafe {
        let root = GetAncestor(h, GA_ROOT);
        let mut p = POINT::default();
        if GetCursorPos(&mut p).is_err() || !is_app_window(root) { return false; }
        let r = frame_rect(root);
        let (dx, dy) = ((r.right - p.x) as f32 / s, (p.y - r.top) as f32 / s);
        if !(0.0..48.0).contains(&dy) || !(0.0..200.0).contains(&dx) { return false; }
        let mut hit = 0usize;
        SendMessageTimeoutW(root, WM_NCHITTEST, WPARAM(0), LPARAM(((p.y as isize & 0xffff) << 16) | (p.x as isize & 0xffff)), SMTO_ABORTIFHUNG, 50, Some(&mut hit));
        match hit as u32 { HTMINBUTTON => true, HTCLIENT => (84.0..142.0).contains(&dx), _ => false }
    }
}

// ---- the Windows taskbar ----

fn trays() -> Vec<HWND> {
    let mut v = Vec::new();
    unsafe {
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), None) { v.push(h); }
        let mut p = None;
        while let Ok(h) = FindWindowExW(None, p, w!("Shell_SecondaryTrayWnd"), None) { if h.is_invalid() { break; } v.push(h); p = Some(h); }
    }
    v
}
fn abd() -> APPBARDATA { APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() } }
fn state_file() -> std::path::PathBuf { config::dir().join("taskbar.txt") }
fn set_state(s: u32) { let mut d = abd(); d.lParam = LPARAM(s as isize); unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d); } }

pub fn taskbar_visible() -> bool { trays().iter().any(|&h| unsafe { IsWindowVisible(h).as_bool() }) }

pub fn hide_taskbar() {
    let f = state_file();
    if !f.exists() {
        let s = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd()) };
        let _ = std::fs::create_dir_all(config::dir());
        let _ = std::fs::write(&f, s.to_string());
    }
    set_state(ABS_AUTOHIDE);
    for h in trays() { unsafe { let _ = ShowWindow(h, SW_HIDE); } }
}

pub fn show_taskbar() { for h in trays() { unsafe { let _ = ShowWindow(h, SW_SHOWNA); } } }

pub fn restore_taskbar() {
    let s = std::fs::read_to_string(state_file()).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    if still_file().exists() { set_native_animation(true); }
    show_taskbar();
    set_state(s);
    let _ = std::fs::remove_file(state_file());
}

/// Reserves an edge of the screen. Returns the rect granted.
pub fn appbar(h: HWND, new: bool, edge: u32, size: i32, sw: i32, sh: i32) {
    unsafe {
        let mut d = abd();
        d.hWnd = h;
        d.uCallbackMessage = WM_APP + 1;
        if new { SHAppBarMessage(ABM_NEW, &mut d); }
        d.uEdge = edge;
        d.rc = if edge == ABE_TOP { RECT { left: 0, top: 0, right: sw, bottom: size } } else { RECT { left: 0, top: sh - size, right: sw, bottom: sh } };
        SHAppBarMessage(ABM_SETPOS, &mut d);
    }
}
pub fn appbar_remove(h: HWND) { let mut d = abd(); d.hWnd = h; unsafe { SHAppBarMessage(ABM_REMOVE, &mut d); } }

// ---- numbers for the menu bar ----

#[derive(Default)]
pub struct Cpu { idle: u64, total: u64 }
impl Cpu {
    pub fn read(&mut self) -> f32 {
        let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe { let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)); }
        let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        let (idle, total) = (n(i), n(k) + n(u));
        let (di, dt) = (idle - self.idle, total - self.total);
        let first = self.total == 0;
        (self.idle, self.total) = (idle, total);
        if first || dt == 0 { 0.0 } else { 1.0 - di as f32 / dt as f32 }
    }
}

/// (used fraction, used GB, total GB, available MB)
pub fn memory() -> (f32, f32, f32, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { let _ = GlobalMemoryStatusEx(&mut m); }
    let (t, a) = (m.ullTotalPhys as f32, m.ullAvailPhys as f32);
    const G: f32 = 1073741824.0;
    if t == 0.0 { return (0.0, 0.0, 0.0, 0); }
    ((t - a) / t, (t - a) / G, t / G, m.ullAvailPhys >> 20)
}

/// (percent, charging); None on a desktop PC
pub fn battery() -> Option<(u8, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()?; }
    (s.BatteryLifePercent <= 100 && s.BatteryFlag & 128 == 0).then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
}

/// Minutes left on battery, once Windows has an estimate.
pub fn battery_minutes() -> Option<u32> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()?; }
    (s.BatteryLifeTime != u32::MAX && s.ACLineStatus == 0).then_some(s.BatteryLifeTime / 60)
}

/// The Wi-Fi this PC is on. A VPN hides it behind an adapter of its own, so all connections are looked through.
pub fn wifi() -> Option<String> {
    use windows::Networking::Connectivity::*;
    NetworkInformation::GetConnectionProfiles().ok()?.into_iter().find(|p| p.IsWlanConnectionProfile() == Ok(true) && p.GetNetworkConnectivityLevel().is_ok_and(|l| l != NetworkConnectivityLevel::None))
        .and_then(|p| p.ProfileName().ok()).map(|n| n.to_string_lossy())
}

/// Calls `f` whenever the connection changes.
pub fn on_network(f: impl Fn() + Send + Sync + 'static) {
    use windows::Networking::Connectivity::*;
    let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| { f(); Ok(()) }));
}

/// 0 offline, 1 cable, 2 Wi-Fi
pub fn network() -> u8 {
    if wifi().is_some() { return 2; }
    windows::Networking::Connectivity::NetworkInformation::GetInternetConnectionProfile().is_ok() as u8
}

pub fn endpoint() -> Option<IAudioEndpointVolume> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        e.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.Activate(CLSCTX_ALL, None).ok()
    }
}

pub fn time() -> String { let t = unsafe { GetLocalTime() }; format!("{:02}:{:02}", t.wHour, t.wMinute) }
/// (day, month, year)
pub fn today() -> (i64, i64, i64) { let t = unsafe { GetLocalTime() }; (t.wDay as i64, t.wMonth as i64, t.wYear as i64) }
pub fn clock() -> String {
    let t = unsafe { GetLocalTime() };
    let d = crate::alarm::short(t.wDayOfWeek as usize + 6);
    format!("{d} {:02}/{:02}   {:02}:{:02}", t.wDay, t.wMonth, t.wHour, t.wMinute)
}

// ---- start with Windows ----

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

pub fn autostart() -> bool {
    unsafe {
        let on = RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Lumen"), RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS;
        let mut b = [0u8; 12];
        let mut n = 12u32;
        let off = RegGetValueW(HKEY_CURRENT_USER, APPROVED, w!("Lumen"), RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut n)) == ERROR_SUCCESS && b[0] & 1 == 1;
        on && !off
    }
}
pub fn set_autostart(on: bool) {
    unsafe {
        if on {
            let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            reg_str(RUN, w!("Lumen"), &format!("\"{exe}\""));
        } else { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Lumen")); }
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, w!("Lumen"));
    }
}
pub fn reg_str(key: PCWSTR, name: PCWSTR, v: &str) {
    let d = wide(v);
    unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(d.as_ptr() as _), d.len() as u32 * 2); }
}

pub fn shortcut(at: &Path, exe: &str) -> Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(pw(&wide(exe)))?;
        l.SetDescription(w!("Lumen"))?;
        l.cast::<IPersistFile>()?.Save(pw(&wide(&at.to_string_lossy())), true)
    }
}

// ---- cache of which app a window is ----

#[derive(Default)]
pub struct Apps { known: HashMap<(isize, u32), Option<App>>, by_pid: HashMap<u32, App> }
impl Apps {
    /// None: not known yet. Some(None): looked up, and it is no app.
    pub fn get(&self, h: HWND) -> Option<Option<App>> {
        let pid = pid_of(h);
        if let Some(a) = self.known.get(&(h.0 as isize, pid)) { return Some(a.clone()); }
        self.by_pid.get(&pid).cloned().map(Some)
    }
    pub fn learn(&mut self, h: isize, pid: u32, a: Option<App>) {
        // one host process shows the windows of many store apps, so that one is kept per window only
        if let Some(a) = &a { if class_of(HWND(h as _)) != "ApplicationFrameWindow" { self.by_pid.insert(pid, a.clone()); } }
        self.known.insert((h, pid), a);
    }
    pub fn prune(&mut self, live: &[HWND]) {
        let l: Vec<(isize, u32)> = live.iter().map(|&h| (h.0 as isize, pid_of(h))).collect();
        self.known.retain(|k, _| l.contains(k));
        self.by_pid.retain(|k, _| l.iter().any(|x| x.1 == *k));
    }
}

// ---- icons kept between runs, so Launchpad opens at once ----

fn icon_file() -> std::path::PathBuf { config::dir().join("icons.bin") }

pub fn save_icons(px: i32, list: &[App], imgs: &HashMap<String, std::rc::Rc<Image>>) {
    let mut o = b"LUM1".to_vec();
    o.extend(px.to_le_bytes());
    for a in list {
        let Some(i) = imgs.get(&a.launch) else { continue };
        for n in [a.launch.len() as u32, i.w, i.h] { o.extend(n.to_le_bytes()); }
        o.extend(a.launch.as_bytes());
        o.extend(&i.px);
    }
    let _ = std::fs::write(icon_file(), o);
}

pub fn read_icons(d: &[u8], px: i32) -> Vec<(String, Image)> {
    let mut v = vec![];
    if d.len() < 8 || &d[..4] != b"LUM1" || d[4..8] != px.to_le_bytes() { return v; }
    let mut p = 8;
    while let Some(h) = d.get(p..p + 12) {
        let n = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
        let (l, w, hg) = (n(0) as usize, n(4), n(8));
        if l > 4096 || w > 1024 || hg > 1024 { break; }
        let size = (w * hg * 4) as usize;
        let Some(b) = d.get(p + 12..p + 12 + l + size) else { break };
        v.push((String::from_utf8_lossy(&b[..l]).into(), Image { w, h: hg, px: b[l..].to_vec() }));
        p += 12 + l + size;
    }
    v
}

/// Two weeks old means read them again: apps change their icons.
pub fn load_icons(px: i32) -> Vec<(String, Image)> {
    let f = icon_file();
    let fresh = std::fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() < 14 * 86400);
    if fresh { std::fs::read(&f).map(|d| read_icons(&d, px)).unwrap_or_default() } else { vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folds_vietnamese() { assert_eq!(fold("Cài Đặt Ứng dụng"), "cai dat ung dung"); }
    #[test]
    fn icon_file_round_trip_and_damage() {
        let mut d = b"LUM1".to_vec();
        d.extend(80i32.to_le_bytes());
        for n in [2u32, 1, 2] { d.extend(n.to_le_bytes()); }
        d.extend(b"ab");
        d.extend([7u8; 8]);
        let v = read_icons(&d, 80);
        assert_eq!((v.len(), v[0].0.as_str(), v[0].1.px.len()), (1, "ab", 8));
        assert!(read_icons(&d, 64).is_empty());
        assert!(read_icons(&d[..d.len() - 1], 80).is_empty());
    }
    #[test]
    fn exe_name() { assert_eq!(file_name(r"C:\A b\Zalo.EXE"), "zalo.exe"); }
}
