//! Apps that start with Windows, and which of them nobody uses.
//! Turning one off sets the same switch as Task Manager, so it can be turned on again there or here. Nothing is deleted.
use crate::{config, sys::{self, pw, wide, App}};
use std::{collections::HashMap, path::Path, time::SystemTime};
use windows::{core::*, Win32::{Foundation::*, System::Registry::*}};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
/// Days on which the PC was used, not calendar days: a holiday turns nothing off.
pub const LIMIT: u32 = 7;
/// Never turned off automatically: input, security, network, drivers, sync, remote access and updates. By hand all of them can be.
const NEEDED: &[&str] = &["lumen", "unikey", "evkey", "openkey", "gotiengviet", "security", "defender", "antivirus", "kaspersky", "bitdefender", "avast", "avg", "eset", "malwarebytes",
    "vpn", "surfshark", "wireguard", "openvpn", "warp", "tailscale", "zerotier", "realtek", "rtk", "nvidia", "intel", "radeon", "amd", "asus", "armoury", "lenovo", "dell", "synaptics", "elan",
    "drivefs", "onedrive", "dropbox", "remote", "teamviewer", "anydesk", "update", "crossdevice", "backup", "1password", "bitwarden"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum From { Run, Folder, Package }

#[derive(Clone, PartialEq, Debug)]
pub struct Entry { from: From, id: String, pub name: String, pub icon: String, exe: String, pub on: bool, pub needed: bool, pub idle: u32, pub opened: bool }

impl Entry {
    fn key(&self) -> String { format!("{:?}:{}", self.from, self.id.lines().next().unwrap_or("").to_lowercase()) }
    /// Sets the switch and reads it back.
    pub fn set(&mut self, on: bool) -> bool {
        let ok = match self.from {
            // one app may have several tasks; they are switched together
            From::Package => self.id.lines().all(|t| set_value(&format!(r"{PACKAGES}\{t}"), "State", REG_DWORD, &(if on { 2u32 } else { 1 }).to_le_bytes())),
            f => {
                let mut b = [0u8; 12];
                b[0] = if on { 2 } else { 3 };
                if !on { b[4..].copy_from_slice(&filetime().to_le_bytes()); }
                set_value(&approved(f), &self.id, REG_BINARY, &b)
            }
        };
        if ok { self.on = on; }
        ok
    }
}

fn filetime() -> u64 { SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64 * 10_000 + 116_444_736_000_000_000) }
fn approved(f: From) -> String { format!(r"{APPROVED}\{}", if f == From::Run { "Run" } else { "StartupFolder" }) }

struct Key(HKEY);
impl Drop for Key { fn drop(&mut self) { unsafe { let _ = RegCloseKey(self.0); } } }
fn open(path: &str) -> Option<Key> {
    let mut k = HKEY::default();
    unsafe { (RegOpenKeyExW(HKEY_CURRENT_USER, pw(&wide(path)), None, KEY_READ, &mut k) == ERROR_SUCCESS).then_some(Key(k)) }
}
impl Key {
    fn subkeys(&self) -> Vec<String> {
        let mut v = vec![];
        loop {
            let (mut b, mut n) = ([0u16; 256], 256u32);
            if unsafe { RegEnumKeyExW(self.0, v.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) } != ERROR_SUCCESS { return v; }
            v.push(String::from_utf16_lossy(&b[..n as usize]));
        }
    }
    fn values(&self) -> Vec<(String, Vec<u8>)> {
        let mut v = vec![];
        for i in 0.. {
            let (mut b, mut n, mut d, mut l) = ([0u16; 512], 512u32, vec![0u8; 8192], 8192u32);
            let r = unsafe { RegEnumValueW(self.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, Some(d.as_mut_ptr()), Some(&mut l)) };
            if r == ERROR_MORE_DATA { continue; }
            if r != ERROR_SUCCESS { break; }
            d.truncate(l as usize);
            v.push((String::from_utf16_lossy(&b[..n as usize]), d));
        }
        v
    }
}
fn set_value(key: &str, name: &str, kind: REG_VALUE_TYPE, d: &[u8]) -> bool {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, pw(&wide(key)), pw(&wide(name)), kind.0, Some(d.as_ptr() as _), d.len() as u32) == ERROR_SUCCESS }
}
fn text(d: &[u8]) -> String { let w: Vec<u16> = d.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect(); String::from_utf16_lossy(&w) }

/// What Windows itself has counted so far: the id of an app, how often it came to the front, days since then.
pub fn fronts() -> Vec<(String, u32, f32)> {
    let Some(k) = open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count") else { return vec![] };
    let turn = |c: char| match c { 'a'..='m' | 'A'..='M' => (c as u8 + 13) as char, 'n'..='z' | 'N'..='Z' => (c as u8 - 13) as char, c => c };
    k.values().into_iter().filter(|v| v.1.len() >= 72).filter_map(|(n, d)| {
        let count = u32::from_le_bytes(d[8..12].try_into().ok()?);
        let when = u64::from_le_bytes(d[60..68].try_into().ok()?);
        let days = if when == 0 { 0.0 } else { filetime().saturating_sub(when) as f32 / 864_000_000_000.0 };
        (count > 0).then(|| (n.chars().map(turn).collect::<String>().to_lowercase(), count, days))
    }).collect()
}

/// The program a command line starts.
pub fn exe_of(cmd: &str) -> String {
    let c = cmd.trim();
    if let Some(r) = c.strip_prefix('"') { return r.split('"').next().unwrap_or("").into(); }
    match c.to_ascii_lowercase().find(".exe") { Some(i) => c[..i + 4].into(), None => c.into() }
}

pub fn needed(what: &str) -> bool { let w = what.to_lowercase(); NEEDED.iter().any(|n| w.contains(n)) || crate::guard::named(what).is_some() }

/// `apps` is the Start menu list; it gives store apps their names.
pub fn list(apps: &[App], use_: &Usage) -> Vec<Entry> {
    let mut v: Vec<Entry> = vec![];
    let mut add = |from, id: String, name: String, icon: String, exe: String, on| {
        let needed = needed(&format!("{id} {name} {}", sys::file_name(&exe)));
        let mut e = Entry { from, id, name, icon, exe, on, needed, idle: 0, opened: false };
        (e.idle, e.opened) = use_.idle(&e);
        v.push(e);
    };
    let switches = |f| -> HashMap<String, bool> { open(&approved(f)).map(|k| k.values().into_iter().map(|(n, d)| (n.to_lowercase(), d.first().is_none_or(|b| b & 1 == 0))).collect()).unwrap_or_default() };
    let on = switches(From::Run);
    for (id, d) in open(RUN).map(|k| k.values()).unwrap_or_default() {
        let exe = exe_of(&text(&d));
        if id == "Lumen" || !Path::new(&exe).is_file() { continue; }
        let (o, name) = (*on.get(&id.to_lowercase()).unwrap_or(&true), sys::app_from_exe(&exe).name);
        add(From::Run, id, name, exe.clone(), exe, o);
    }
    let on = switches(From::Folder);
    let dir = std::env::var("APPDATA").unwrap_or_default() + r"\Microsoft\Windows\Start Menu\Programs\Startup";
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (id, p) = (f.file_name().to_string_lossy().to_string(), f.path());
        if id.eq_ignore_ascii_case("desktop.ini") { continue; }
        let exe = sys::link_target(&p.to_string_lossy()).unwrap_or_default();
        let o = *on.get(&id.to_lowercase()).unwrap_or(&true);
        add(From::Folder, id, p.file_stem().unwrap_or_default().to_string_lossy().into(), if exe.is_empty() { p.to_string_lossy().into() } else { exe.clone() }, exe, o);
    }
    for pkg in open(PACKAGES).map(|k| k.subkeys()).unwrap_or_default() {
        let low = format!("\\{}!", pkg.to_lowercase());
        // helpers without an entry in the Start menu belong to Windows or a driver
        let Some(a) = apps.iter().find(|a| a.launch.to_lowercase().contains(&low)) else { continue };
        let (mut ids, mut on) = (vec![], false);
        for task in open(&format!(r"{PACKAGES}\{pkg}")).map(|k| k.subkeys()).unwrap_or_default() {
            let id = format!(r"{pkg}\{task}");
            let Some(s) = open(&format!(r"{PACKAGES}\{id}")).and_then(|k| k.values().into_iter().find(|v| v.0 == "State")).filter(|s| s.1.len() == 4) else { continue };
            // 3 and 4 are set by an organisation and are not ours to change
            if s.1[0] > 2 { continue; }
            ids.push(id);
            on |= s.1[0] == 2;
        }
        if !ids.is_empty() { add(From::Package, ids.join("\n"), a.name.clone(), a.launch.clone(), format!(r"\windowsapps\{}", pkg.to_lowercase()), on);
        }
    }
    v.sort_by_key(|e| (!e.on, sys::fold(&e.name)));
    v
}

/// Turns off what has not been opened for `LIMIT` days of use. Returns the names.
pub fn lean(l: &mut [Entry], u: &mut Usage) -> Vec<String> {
    let mut out = vec![];
    for e in l {
        let k = e.key();
        u.seen.entry(format!("new:{k}")).or_insert(u.days);
        // turned on again after this app turned it off: the user wants it
        if e.on && u.seen.remove(&format!("off:{k}")).is_some() { u.seen.insert(format!("want:{k}"), u.days); }
        if due(e, u) && e.set(false) { u.seen.insert(format!("off:{k}"), u.days); out.push(e.name.clone()); }
    }
    out
}
fn due(e: &Entry, u: &Usage) -> bool { e.on && !e.needed && !u.seen.contains_key(&format!("want:{}", e.key())) && u.idle(e).0 >= LIMIT }

/// On which day of use each program was last in front. Stays on this PC, in `usage.txt`.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Usage { pub days: u32, last: u64, seen: HashMap<String, u32> }

fn today() -> u64 { filetime() / 864_000_000_000 }
fn file() -> std::path::PathBuf { config::dir().join("usage.txt") }

impl Usage {
    pub fn load() -> Usage { std::fs::read_to_string(file()).map(|t| Usage::parse(&t)).unwrap_or_default() }
    pub fn parse(t: &str) -> Usage {
        let mut u = Usage::default();
        for (k, v) in t.lines().filter_map(|l| l.rsplit_once('=')) {
            match k { "days" => u.days = v.parse().unwrap_or(0), "last" => u.last = v.parse().unwrap_or(0), _ => if let Ok(n) = v.parse() { u.seen.insert(k.into(), n); } }
        }
        u
    }
    pub fn to_text(&self) -> String {
        let mut l: Vec<_> = self.seen.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        l.sort();
        format!("days={}\nlast={}\n{}", self.days, self.last, l.concat())
    }
    pub fn save_later(&self) { config::later(file(), self.to_text()); }
    pub fn save(&self) {
        let t = config::dir().join("usage.tmp");
        if std::fs::write(&t, self.to_text()).is_ok() { let _ = std::fs::rename(t, file()); }
    }
    fn roll(&mut self, day: u64) -> bool { let new = day != self.last; if new { self.days += 1; self.last = day; } new }
    pub fn new_day(&mut self) -> bool { self.roll(today()) }
    /// True if this was news worth saving, at most once per program and day.
    pub fn saw(&mut self, path: &str) -> bool { let n = self.new_day(); self.seen.insert(path.to_lowercase(), self.days) != Some(self.days) || n }
    /// Takes over the marks a worker added to its copy; days in use only move forward.
    pub fn merge(&mut self, u: Usage) {
        self.seen.retain(|k, _| !k.starts_with("off:") || u.seen.contains_key(k));
        for (k, d) in u.seen { let e = self.seen.entry(k).or_insert(d); *e = (*e).max(d); }
    }
    pub fn wanted(&mut self, e: &Entry, on: bool) {
        let k = e.key();
        self.seen.remove(&format!("off:{k}"));
        if on { self.seen.insert(format!("want:{k}"), self.days); } else { self.seen.remove(&format!("want:{k}")); }
        self.save();
    }
    /// (days of use since it was last in front, was it ever). Any program from the same folder counts: many start through a helper.
    fn idle(&self, e: &Entry) -> (u32, bool) {
        let exe = e.exe.to_lowercase();
        let dir = match e.from { From::Package => exe.clone(), _ => exe.rsplit_once('\\').map_or(String::new(), |d| format!("{}\\", d.0)) };
        let shared = dir.len() < 4 || dir.contains(r"\windows\") || dir.ends_with(r":\program files\");
        let (pkg, tail) = dir.rsplit_once('_').unwrap_or((&dir, ""));
        let same = |p: &str| p == exe || match e.from {
            // C:\...\windowsapps\Name_1.2.3_x64__publisher\app.exe against Name_publisher
            From::Package => p.contains(&format!("{pkg}_")) && p.contains(&format!("__{tail}\\")),
            _ => !shared && p.starts_with(&dir),
        };
        let used = self.seen.iter().filter(|(p, _)| same(p)).map(|(_, &d)| d).max();
        let first = self.seen.get(&format!("new:{}", e.key())).copied();
        (self.days.saturating_sub(used.max(first).unwrap_or(self.days)), used.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(from: From, id: &str, exe: &str) -> Entry { Entry { from, id: id.into(), name: id.into(), icon: String::new(), exe: exe.into(), on: true, needed: false, idle: 0, opened: false } }
    #[test]
    fn finds_the_program_in_a_command() {
        assert_eq!(exe_of(r#""C:\A b\x.exe" --tray"#), r"C:\A b\x.exe");
        assert_eq!(exe_of(r"C:\A b\X.EXE -silent"), r"C:\A b\X.EXE");
    }
    #[test]
    fn needed_ones_are_known() {
        for n in ["Surfshark", "UniKeyNT.exe", "GoogleDriveFS.exe", "RtkAudUService"] { assert!(needed(n), "{n}"); }
        for n in ["Zalo Zalo.exe", "Roblox RobloxPlayerBeta.exe", "Lunar Client"] { assert!(!needed(n), "{n}"); }
    }
    #[test]
    fn off_only_after_days_of_use_without_it() {
        let (z, l) = (entry(From::Run, "Zalo", r"C:\P\Zalo\Zalo.exe"), entry(From::Run, "Lunar", r"C:\P\Lunar\Lunar.exe"));
        let mut u = Usage::default();
        u.roll(100);
        for e in [&z, &l] { u.seen.insert(format!("new:{}", e.key()), u.days); }
        // the same day again and a gap of a month each count as one step
        u.roll(100); u.roll(130);
        assert_eq!(u.days, 2);
        for d in 131..136 { u.roll(d); }
        u.seen.insert(r"c:\p\zalo\app-2\zalo.exe".into(), u.days);
        assert!(!due(&l, &u));
        u.roll(136);
        assert!(due(&l, &u) && !due(&z, &u));
        assert_eq!(u.idle(&z), (1, true));
        u.seen.insert(format!("want:{}", l.key()), 1);
        assert!(!due(&l, &u));
        assert!(!due(&entry(From::Run, "never seen before", r"C:\n\n.exe"), &u));
    }
    #[test]
    fn store_apps_match_their_folder() {
        let e = entry(From::Package, r"MSTeams_8wek\T", r"\windowsapps\msteams_8wek");
        let mut u = Usage { days: 9, ..Default::default() };
        u.seen.insert(r"c:\program files\windowsapps\msteams_26.1.2_x64__8wek\ms-teams.exe".into(), 9);
        assert_eq!(u.idle(&e), (0, true));
    }
    #[test]
    fn usage_round_trip() {
        let mut u = Usage { days: 3, last: 5, ..Default::default() };
        u.seen.insert(r"c:\a=b\x.exe".into(), 2);
        assert_eq!(Usage::parse(&u.to_text()), u);
    }
}
