//! Settings: a flat `key = value` file, plus one `pin = name|launch|key` line per pinned app.
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Pin { pub name: String, pub launch: String, pub key: String }

/// What the menu bar shows, one bit each.
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Show { Cpu = 1, Ram = 2, Gb = 4, Clip = 8, Bell = 16, Title = 32, Pct = 64 }

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub magnify: bool,
    pub genie: bool,
    pub autohide: bool,
    pub ram_auto: bool,
    pub ram_threshold: u32,
    pub ram_cooldown_s: u64,
    /// Programs the user wants left alone when memory is cleaned.
    pub ram_keep: Vec<String>,
    /// Turn off the start with Windows of apps nobody opens.
    pub lean: bool,
    /// Win+V opens the clipboard card instead of the panel of Windows.
    pub win_v: bool,
    pub clip_keep: u32,
    pub clip_pics: bool,
    /// How long the dock waits before it hides.
    pub hide_ms: u32,
    pub bar: u8,
    /// 0 calm, 1 as designed, 2 quick.
    pub pace: u8,
    /// "vi" or "en"; empty follows Windows.
    pub lang: String,
    pub sound: bool,
    pub ring: u8,
    pub snooze: u32,
    /// Closed windows leave slowly.
    pub bye: bool,
    /// Order of the apps in Launchpad: 0 most used, 1 groups made by the AI, 2 by name.
    pub order: u8,
    /// Count which apps are used.
    pub habits: bool,
    pub ai_url: String,
    pub ai_model: String,
    /// Music in the menu bar.
    pub island: bool,
    /// How many minutes a quiet time lasts.
    pub focus: u32,
    /// Minutes of one round of studying; the break is a fifth of it.
    pub study: u32,
    /// Asks the AI what the running apps are, and which colours suit a film.
    pub sense: bool,
    /// Win+Tab opens Lumen's overview of all windows.
    pub win_tab: bool,
    /// The assistant in the search field; it sends something only when asked.
    pub helper: bool,
    /// Modes come and go by themselves.
    pub auto: bool,
    /// Closes apps that a game does not need.
    pub tidy: bool,
    /// Colours of a cinema while a film runs.
    pub color: bool,
    /// Film colours chosen by hand, in percent; otherwise Lumen or the AI picks them.
    pub film_own: bool,
    pub film_warm: u32,
    pub film_deep: u32,
    pub film_lift: u32,
    /// Minutes someone wants to study in a day.
    pub goal: u32,
    pub icon: f32,
    pub zoom: f32,
    pub pins: Option<Vec<Pin>>,
}

impl Default for Config {
    fn default() -> Self {
        Config { magnify: true, genie: true, autohide: true, ram_auto: true, ram_threshold: 88,
                 ram_cooldown_s: 900, ram_keep: vec![], lean: true, win_v: true, clip_keep: 100, clip_pics: true, hide_ms: 300, bar: 127, pace: 1, lang: String::new(), sound: true, ring: 0, snooze: 5, bye: true, order: 0, habits: true, ai_url: crate::ai::URL.into(), ai_model: crate::ai::MODEL.into(), island: true, focus: 30, study: 25, film_own: false, film_warm: 35, film_deep: 30, film_lift: 0, goal: 120, sense: false, win_tab: true, helper: true, auto: true, tidy: true, color: true, icon: 40.0, zoom: 1.6, pins: None }
    }
}

pub fn dir() -> PathBuf {
    if let Ok(d) = std::env::var("LUMEN_DATA") { return d.into(); }
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())).join("Lumen")
}

/// Writes a small file beside the work: a disk or a virus scanner that takes its time must not hold up a picture.
pub fn later(file: PathBuf, text: String) {
    use std::sync::{mpsc, Mutex, OnceLock};
    static TO: OnceLock<Mutex<mpsc::Sender<(PathBuf, String)>>> = OnceLock::new();
    let tx = TO.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(PathBuf, String)>();
        crate::sys::spawn("save", move || for (f, t) in rx {
            let tmp = f.with_extension("tmp");
            if fs::write(&tmp, t).is_ok() { let _ = fs::rename(tmp, f); }
        });
        Mutex::new(tx)
    });
    let _ = tx.lock().unwrap().send((file, text));
}

impl Config {
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') { continue; }
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let b = v == "true";
            match k {
                "magnify" => c.magnify = b,
                "genie" => c.genie = b,
                "autohide" => c.autohide = b,
                "ram_auto" => c.ram_auto = b,
                "ram_threshold" => if let Ok(n) = v.parse::<u32>() { c.ram_threshold = n.clamp(40, 98) },
                "ram_cooldown_s" => if let Ok(n) = v.parse::<u64>() { c.ram_cooldown_s = n.max(30) },
                "ram_keep" => if !v.is_empty() { c.ram_keep.push(v.to_lowercase()) },
                "lean" => c.lean = b,
                "win_v" => c.win_v = b,
                "clip_keep" => if let Ok(n) = v.parse::<u32>() { c.clip_keep = n.clamp(10, 1000) },
                "clip_pics" => c.clip_pics = b,
                "hide_ms" => if let Ok(n) = v.parse::<u32>() { c.hide_ms = n.clamp(100, 5000) },
                "bar" => if let Ok(n) = v.parse::<u8>() { c.bar = n & 127 },
                "pace" => if let Ok(n) = v.parse::<u8>() { c.pace = n.min(2) },
                "lang" => c.lang = if matches!(v, "vi" | "en") { v.into() } else { String::new() },
                "sound" => c.sound = b,
                "ring" => if let Ok(n) = v.parse::<u8>() { c.ring = n.min(4) },
                "snooze" => if let Ok(n) = v.parse::<u32>() { c.snooze = n.clamp(1, 120) },
                "bye" => c.bye = b,
                "order" => if let Ok(n) = v.parse::<u8>() { c.order = n.min(2) },
                "habits" => c.habits = b,
                "ai_url" => c.ai_url = v.into(),
                "ai_model" => c.ai_model = v.into(),
                "island" => c.island = b,
                "film_own" => c.film_own = b,
                "film_warm" => if let Ok(n) = v.parse::<u32>() { c.film_warm = n.min(100) },
                "film_deep" => if let Ok(n) = v.parse::<u32>() { c.film_deep = n.min(100) },
                "film_lift" => if let Ok(n) = v.parse::<u32>() { c.film_lift = n.min(100) },
                "goal" => if let Ok(n) = v.parse::<u32>() { c.goal = n.clamp(15, 720) },
                "study" => if let Ok(n) = v.parse::<u32>() { c.study = n.clamp(10, 120) },
                "sense" => c.sense = b, "helper" => c.helper = b, "win_tab" => c.win_tab = b, "auto" => c.auto = b, "tidy" => c.tidy = b, "color" => c.color = b,
                "focus" => if let Ok(n) = v.parse::<u32>() { c.focus = n.clamp(5, 240) },
                "icon" => if let Ok(n) = v.parse::<f32>() { c.icon = n.clamp(24.0, 72.0) },
                "zoom" => if let Ok(n) = v.parse::<f32>() { c.zoom = n.clamp(1.0, 2.2) },
                "pins" => { c.pins.get_or_insert_with(Vec::new); }
                "pin" => {
                    let p: Vec<&str> = v.splitn(3, '|').collect();
                    if p.len() == 3 {
                        c.pins.get_or_insert_with(Vec::new).push(Pin { name: p[0].into(), launch: p[1].into(), key: p[2].into() });
                    }
                }
                _ => {}
            }
        }
        c
    }

    pub fn to_text(&self) -> String {
        let mut s = format!(
            "# Lumen\nmagnify = {}\ngenie = {}\nautohide = {}\nram_auto = {}\nram_threshold = {}\nram_cooldown_s = {}\nlean = {}\nwin_v = {}\nicon = {}\nzoom = {}\n",
            self.magnify, self.genie, self.autohide, self.ram_auto, self.ram_threshold, self.ram_cooldown_s, self.lean, self.win_v, self.icon, self.zoom);
        s += &format!("clip_keep = {}\nclip_pics = {}\nhide_ms = {}\nbar = {}\npace = {}\nlang = {}\nsound = {}\nring = {}\nsnooze = {}\nbye = {}\norder = {}\nhabits = {}\nai_url = {}\nai_model = {}\nisland = {}\nfocus = {}\nstudy = {}\nsense = {}\nhelper = {}\nwin_tab = {}\nauto = {}\ntidy = {}\ncolor = {}\nfilm_own = {}\nfilm_warm = {}\nfilm_deep = {}\nfilm_lift = {}\ngoal = {}\n", self.clip_keep, self.clip_pics, self.hide_ms, self.bar, self.pace, self.lang, self.sound, self.ring, self.snooze, self.bye, self.order, self.habits, self.ai_url, self.ai_model, self.island, self.focus, self.study, self.sense, self.helper, self.win_tab, self.auto, self.tidy, self.color, self.film_own, self.film_warm, self.film_deep, self.film_lift, self.goal);
        for k in &self.ram_keep { s += &format!("ram_keep = {k}\n"); }
        if let Some(pins) = &self.pins {
            s += "pins = set\n";
            for p in pins { s += &format!("pin = {}|{}|{}\n", p.name.replace('|', " "), p.launch, p.key); }
        }
        s
    }

    pub fn shows(&self, s: Show) -> bool { self.bar & s as u8 != 0 }
    pub fn load() -> Config {
        fs::read_to_string(dir().join("config.txt")).map(|t| {
            let mut c = Config::parse(&t);
            // settings from before there was a choice belong to someone who has been reading Vietnamese
            if !t.lines().any(|l| l.starts_with("lang")) { c.lang = "vi".into(); }
            c
        }).unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = fs::create_dir_all(dir());
        let tmp = dir().join("config.tmp");
        if fs::write(&tmp, self.to_text()).is_ok() { let _ = fs::rename(tmp, dir().join("config.txt")); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.lang = "en".into(); c.genie = false; c.lean = false; c.island = false; c.focus = 45; c.ram_keep = vec!["zalo.exe".into()]; c.ram_threshold = 70;
        c.pins = Some(vec![Pin { name: "Tệp".into(), launch: r"C:\Windows\explorer.exe".into(), key: "exe:explorer.exe".into() }]);
        assert_eq!(Config::parse(&c.to_text()), c);
        c.pins = Some(vec![]);
        assert_eq!(Config::parse(&c.to_text()), c);
    }
    #[test]
    fn bad_values_keep_safe_limits() {
        let c = Config::parse("ram_threshold = 5\nzoom = 99\nicon = abc\njunk\npin = broken");
        assert_eq!((c.ram_threshold, c.zoom, c.icon), (40, 2.2, 40.0));
        assert_eq!(c.pins, None);
    }
}
