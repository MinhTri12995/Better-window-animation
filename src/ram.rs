//! Memory manager: hands back memory that idle background programs hold but do not use.
//! It never touches the program in front, one used in the last minutes, one that is busy, or Windows itself.
use crate::{lang::tr, sys};
use std::{collections::HashMap, time::{Duration, Instant}};
use windows::Win32::{
    Foundation::*, System::{ProcessStatus::*, Threading::*},
};

/// Everything these do stays out of reach on purpose: trimming them makes the whole desktop stutter.
const KEEP: &[&str] = &["lumen.exe", "explorer.exe", "dwm.exe", "csrss.exe", "winlogon.exe", "lsass.exe", "services.exe", "smss.exe",
    "wininit.exe", "audiodg.exe", "fontdrvhost.exe", "sihost.exe", "ctfmon.exe", "textinputhost.exe", "shellexperiencehost.exe",
    "startmenuexperiencehost.exe", "searchhost.exe", "msmpeng.exe", "memory compression", "registry", "system", "unikeynt.exe", "conhost.exe"];
/// Smaller programs are not worth the disturbance, nor are tiny helper processes of large ones.
const MIN_WS: u64 = 60 << 20;
const SMALL: u64 = 8 << 20;
/// Trimming an app the user comes back to makes that switch stutter, so automatic runs wait this long.
const RECENT: Duration = Duration::from_secs(1200);
const SAMPLE: Duration = Duration::from_millis(1000);

pub struct Proc { pub pid: u32, pub name: String, pub ws: u64, pub private: u64, cpu: u64, born: i64 }

fn open(pid: u32, a: PROCESS_ACCESS_RIGHTS) -> Option<HANDLE> { unsafe { OpenProcess(a, false, pid).ok() } }

/// Every process from one single question to Windows, instead of opening some three hundred of them one by one.
/// It also tells about those that may not be opened.
pub fn processes() -> Vec<Proc> {
    use windows::{core::*, Win32::System::LibraryLoader::*};
    thread_local! { static BUF: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(vec![]) }; }
    let Some(f) = (unsafe { GetModuleHandleW(w!("ntdll.dll")).ok().and_then(|m| GetProcAddress(m, s!("NtQuerySystemInformation"))) }) else { return vec![] };
    let f: extern "system" fn(i32, *mut u64, u32, *mut u32) -> i32 = unsafe { std::mem::transmute(f) };
    BUF.with_borrow_mut(|b| {
        let mut need = 0;
        for _ in 0..6 {
            if b.is_empty() { b.resize(64 << 10, 0); }
            // SystemProcessInformation
            let r = f(5, b.as_mut_ptr(), b.len() as u32 * 8, &mut need);
            if r >= 0 { let p = read(b); if b.len() > 256 << 10 { *b = vec![]; } return p; }
            b.resize(need as usize / 8 + (8 << 10), 0);
        }
        vec![]
    })
}

/// The fields stand at fixed places in the 64-bit layout of SYSTEM_PROCESS_INFORMATION.
fn read(b: &[u64]) -> Vec<Proc> {
    let (mut v, mut at) = (vec![], 0usize);
    let base = b.as_ptr() as *const u8;
    let len = b.len() * 8;
    while at + 256 <= len {
        let q = |o: usize| unsafe { (base.add(at + o) as *const u64).read_unaligned() };
        let pid = q(80) as u32;
        let (n, p) = ((q(56) & 0xffff) as usize / 2, q(64) as *const u16);
        let inside = (p as usize) >= base as usize && p as usize + n * 2 <= base as usize + len;
        if pid > 4 && n > 0 && inside {
            let name = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) }).to_lowercase();
            v.push(Proc { pid, name, ws: q(144), private: q(8), cpu: q(40) + q(48), born: q(32) as i64 });
        }
        let next = q(0) as u32 as usize;
        if next == 0 { break; }
        at += next;
    }
    v
}

/// Where a process was started from. Asking takes a while, so the answer is kept for as long as it runs; empty if Windows does not tell.
fn path_of(p: &Proc) -> String {
    static KNOWN: std::sync::Mutex<Vec<((u32, i64), String)>> = std::sync::Mutex::new(vec![]);
    let Ok(mut k) = KNOWN.lock() else { return String::new() };
    if let Some(x) = k.iter().find(|x| x.0 == (p.pid, p.born)) { return x.1.clone(); }
    let s = sys::proc_path(p.pid).unwrap_or_default();
    if k.len() > 400 { k.drain(..200); }
    k.push(((p.pid, p.born), s.clone()));
    s
}

/// Programs with a window. The frame host of Windows only holds the windows of others.
fn shown() -> Vec<String> { sys::app_windows().into_iter().filter_map(|h| sys::proc_path(sys::pid_of(h))).map(|p| sys::file_name(&p)).filter(|n| n != "applicationframehost.exe").collect() }

/// A name for what has no file one could ask.
fn bare(exe: &str) -> String {
    match exe {
        "memory compression" => tr("Bộ nhớ nén của Windows", "Compressed by Windows").into(),
        "svchost.exe" => tr("Dịch vụ của Windows", "Windows services").into(),
        "dwm.exe" => tr("Phần vẽ màn hình của Windows", "Windows screen drawing").into(),
        "msmpeng.exe" => tr("Chống virus của Windows", "Windows antivirus").into(),
        _ => exe.trim_end_matches(".exe").into(),
    }
}

/// One program with all its processes. `cpu` is in percent of the whole processor.
#[derive(Clone, PartialEq, Debug)]
pub struct Task { pub exe: String, pub title: String, pub path: String, pub bytes: u64, pub cpu: f32, pub count: u32, pub open: bool, pub may_end: bool }

/// Measures between two looks, so the first one shows no processor use.
#[derive(Default)]
pub struct Meter { last: HashMap<(u32, i64), u64>, at: Option<Instant>, names: HashMap<String, String> }
impl Meter {
    pub fn read(&mut self) -> Vec<Task> {
        let all = processes();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let gone = self.at.replace(Instant::now()).map_or(0.0, |t| t.elapsed().as_secs_f32());
        let shown: Vec<String> = shown();
        let mut m: HashMap<&str, Task> = HashMap::new();
        for p in &all {
            let t = m.entry(&p.name).or_insert_with(|| Task { exe: p.name.clone(), title: String::new(), path: path_of(p), bytes: 0, cpu: 0.0, count: 0, open: shown.contains(&p.name), may_end: false });
            if let (Some(l), true) = (self.last.get(&(p.pid, p.born)), gone > 0.05) { t.cpu += p.cpu.saturating_sub(*l) as f32 / 1e5 / gone / cores; }
            t.bytes += p.private;
            t.count += 1;
        }
        self.last = all.iter().map(|p| ((p.pid, p.born), p.cpu)).collect();
        let mut v: Vec<Task> = m.into_values().collect();
        for t in &mut v {
            t.may_end = may_end(&t.exe, &t.path);
            t.title = if t.path.is_empty() { bare(&t.exe) } else { self.names.entry(t.path.clone()).or_insert_with(|| sys::app_from_exe(&t.path).name).clone() };
        }
        v
    }
}

#[derive(Clone, PartialEq)]
pub struct Use { pub exe: String, pub path: String, pub title: String, pub bytes: u64, pub hidden: bool }

/// Memory per program, largest first. Counts what belongs to the program alone, as Task Manager does;
/// adding up whole working sets would count shared pages once per process.
pub fn top(n: usize) -> Vec<Use> {
    let mut m: HashMap<String, (u64, Proc)> = HashMap::new();
    for p in processes() { let b = p.private; m.entry(p.name.clone()).or_insert_with(|| (0, p)).0 += b; }
    let mut v: Vec<_> = m.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    v.truncate(n);
    let shown: Vec<String> = shown();
    v.into_iter().map(|(exe, (bytes, p))| {
        let path = path_of(&p);
        let title = if path.is_empty() { bare(&exe) } else { sys::app_from_exe(&path).name };
        Use { title, bytes, hidden: !shown.contains(&exe) && may_end(&exe, &path), path, exe }
    }).collect()
}

/// Windows, drivers' services and this app are never ended.
pub fn may_end(name: &str, path: &str) -> bool { !path.is_empty() && !KEEP.contains(&name) && !path.to_lowercase().starts_with(&(std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into()).to_lowercase() + "\\")) }

/// Ends every process of a program at once; the user was asked before. Returns how many could be ended.
pub fn end(name: &str) -> usize {
    processes().iter().filter(|p| p.name == name && may_end(&p.name, &path_of(p))).filter(|p| open(p.pid, PROCESS_TERMINATE).is_some_and(|h| unsafe {
        let ok = TerminateProcess(h, 1).is_ok();
        let _ = CloseHandle(h);
        ok
    })).count()
}

/// Which programs may be trimmed. `busy` is CPU time in 100 ns used during the sample.
pub fn may_trim(name: &str, ws: u64, busy: u64, front: &str, used_ago: Option<Duration>, auto: bool) -> bool {
    if KEEP.contains(&name) || crate::guard::program(name) || name == front || ws < MIN_WS { return false; }
    if busy > 150_000 { return false; } // more than 15 ms in a second: it plays, records, downloads or computes
    !(auto && used_ago.is_some_and(|d| d < RECENT))
}

/// `freed` is what the PC as a whole gained, in MB. `held` is what is left of it a while later, when the
/// programs took back what they do need: the honest number.
#[derive(Clone, Default, Debug)]
pub struct Outcome { pub freed: i64, pub held: Option<i64>, pub apps: Vec<(String, u64)>, pub was: f32, pub is: f32, pub refused: bool }

/// What to clean. `only` names a single program the user picked; `keep` are those never to touch.
#[derive(Clone, Default)]
pub struct Job { pub front: String, pub used: HashMap<String, Instant>, pub keep: Vec<String>, pub auto: bool, pub deep: bool, pub only: Option<String> }

/// After an automatic run that brought next to nothing the next one waits longer, up to eight times:
/// trimming the same programs over and over only costs time.
pub fn next_wait(times: u64, held: i64) -> u64 { if held < 150 { (times * 2).min(8) } else { 1 } }

/// Blocks for about a second; run it on its own thread.
pub fn clean(j: &Job) -> Outcome {
    let (front, used, auto) = (j.front.as_str(), &j.used, j.auto);
    let was = sys::memory().0;
    let before = sys::memory().3 as i64;
    let first: HashMap<u32, u64> = processes().iter().map(|p| (p.pid, p.cpu)).collect();
    std::thread::sleep(SAMPLE);
    let now = processes();
    // Automatic runs leave a program alone when any part of it is busy. By hand, only the busy parts stay:
    // a browser that plays music in one tab still gives back the tabs that sleep.
    let mut sum: HashMap<&str, (u64, u64)> = HashMap::new();
    for p in &now {
        let e = sum.entry(&p.name).or_default();
        e.0 += p.cpu.saturating_sub(*first.get(&p.pid).unwrap_or(&0));
        e.1 += p.ws;
    }
    let mut gone: HashMap<String, u64> = HashMap::new();
    for p in &now {
        let (mut busy, all) = sum[p.name.as_str()];
        if !auto { busy = p.cpu.saturating_sub(*first.get(&p.pid).unwrap_or(&p.cpu)); }
        let pick = match &j.only { Some(o) => *o == p.name && !KEEP.contains(&p.name.as_str()), None => !j.keep.contains(&p.name) && may_trim(&p.name, all, busy, front, used.get(&p.name).map(|t| t.elapsed()), auto) };
        if p.ws < SMALL || !pick { continue; }
        if let Some(h) = open(p.pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA) {
            unsafe {
                if EmptyWorkingSet(h).is_ok() {
                    let mut m = PROCESS_MEMORY_COUNTERS::default();
                    let _ = GetProcessMemoryInfo(h, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
                    *gone.entry(p.name.clone()).or_default() += p.ws.saturating_sub(m.WorkingSetSize as u64);
                }
                let _ = CloseHandle(h);
            }
        }
    }
    std::thread::sleep(Duration::from_millis(400));
    let mut apps: Vec<_> = gone.into_iter().collect();
    apps.sort_by_key(|x| std::cmp::Reverse(x.1));
    Outcome { freed: (sys::memory().3 as i64 - before).max(0), held: None, apps, was, is: sys::memory().0, refused: false }
}

/// What only an administrator may do; Windows asks the user each time. Writes changed pages out and drops the
/// lowest class of cache. The useful cache stays: emptying all of it only makes the next start of every app slower.
pub fn deep() -> bool {
    use windows::{core::*, Win32::{Security::*, System::{LibraryLoader::*, Memory::SetSystemFileCacheSize}}};
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t).is_err() { return false; }
        for n in [w!("SeProfileSingleProcessPrivilege"), w!("SeIncreaseQuotaPrivilege")] {
            let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
            p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
            if LookupPrivilegeValueW(None, n, &mut p.Privileges[0].Luid).is_ok() { let _ = AdjustTokenPrivileges(t, false, Some(&p), 0, None, None); }
        }
        let _ = CloseHandle(t);
        let _ = SetSystemFileCacheSize(usize::MAX, usize::MAX, 0);
        let Some(f) = GetModuleHandleW(w!("ntdll.dll")).ok().and_then(|m| GetProcAddress(m, s!("NtSetSystemInformation"))) else { return false };
        let f: extern "system" fn(i32, *mut i32, u32) -> i32 = std::mem::transmute(f);
        // SystemMemoryListInformation: flush the modified list, then purge the low priority standby list
        [3i32, 5].iter().all(|&c| { let mut c = c; f(80, &mut c, 4) >= 0 })
    }
}

/// (in use, cached, free) in GB; the three add up to all memory.
pub fn split() -> (f32, f32, f32) {
    let mut p = PERFORMANCE_INFORMATION { cb: size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
    unsafe { let _ = GetPerformanceInfo(&mut p, p.cb); }
    let g = |pages: usize| (pages * p.PageSize) as f32 / 1073741824.0;
    let cached = p.SystemCache.min(p.PhysicalAvailable);
    (g(p.PhysicalTotal - p.PhysicalAvailable), g(cached), g(p.PhysicalAvailable - cached))
}

pub fn size(b: u64) -> String { let mb = b >> 20; if mb >= 1000 { format!("{:.1} GB", mb as f32 / 1024.0) } else { format!("{mb} MB") } }

#[cfg(test)]
mod tests {
    use super::*;
    const BIG: u64 = 500 << 20;
    #[test]
    fn leaves_front_busy_system_and_small_alone() {
        assert!(may_trim("zalo.exe", BIG, 0, "msedge.exe", None, true));
        assert!(!may_trim("msedge.exe", BIG, 0, "msedge.exe", None, true));
        assert!(!may_trim("spotify.exe", BIG, 900_000, "msedge.exe", None, true));
        assert!(!may_trim("dwm.exe", BIG, 0, "msedge.exe", None, false));
        assert!(!may_trim("zalo.exe", 10 << 20, 0, "msedge.exe", None, true));
    }
    #[test]
    fn windows_itself_is_never_ended() {
        assert!(!may_end("svchost.exe", r"C:\WINDOWS\System32\svchost.exe"));
        assert!(!may_end("lumen.exe", r"C:\x\lumen.exe"));
        assert!(may_end("zalo.exe", r"C:\Users\a\Zalo\Zalo.exe"));
    }
    #[test]
    fn sees_itself_and_its_work() {
        let me = |v: Vec<Proc>| v.into_iter().find(|p| p.pid == std::process::id()).unwrap();
        let a = me(processes());
        assert!(a.ws > 1 << 20 && a.private > 1 << 18 && a.private <= a.ws && path_of(&a).to_lowercase().ends_with(&a.name));
        let mut m = Meter::default();
        m.read();
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(300) { std::hint::black_box(t); }
        let cores = std::thread::available_parallelism().unwrap().get() as f32;
        let t = m.read().into_iter().find(|t| t.exe == a.name).unwrap();
        assert!(t.cpu > 40.0 / cores && t.cpu <= 101.0, "{}", t.cpu);
        assert!(me(processes()).cpu > a.cpu);
    }
    #[test]
    fn useless_runs_get_rarer() {
        assert_eq!([next_wait(1, 20), next_wait(4, 0), next_wait(8, 0), next_wait(8, 900)], [2, 8, 8, 1]);
    }
    #[test]
    fn recently_used_is_only_trimmed_by_hand() {
        let ago = Some(Duration::from_secs(20));
        assert!(!may_trim("zalo.exe", BIG, 0, "x", ago, true));
        assert!(may_trim("zalo.exe", BIG, 0, "x", ago, false));
        assert!(may_trim("zalo.exe", BIG, 0, "x", Some(Duration::from_secs(1500)), true));
    }
}
