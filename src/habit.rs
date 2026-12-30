//! Which apps are used often, and at what time of day. Counted on this PC, kept in `habits.txt`, never sent anywhere by itself.
use crate::{config, sys::{self, fold, App}};
use std::{collections::HashMap, time::{Duration, Instant}};

/// After this many days a use counts half.
const HALF: f32 = 14.0;
/// Going back and forth between two windows is one use, not twenty.
const AGAIN: Duration = Duration::from_secs(300);

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Habit { pub key: String, pub at: [f32; 4] }
#[derive(Default)]
pub struct Habits { day: i64, pub all: HashMap<String, Habit>, last: HashMap<String, Instant> }

/// Night, morning, afternoon, evening.
pub fn part(hour: i64) -> usize { match hour { 5..=11 => 1, 12..=17 => 2, 18..=22 => 3, _ => 0 } }
fn today() -> i64 { let (d, m, y) = sys::today(); crate::calendar::jd(d, m, y) }
fn file() -> std::path::PathBuf { config::dir().join("habits.txt") }

impl Habits {
    pub fn load() -> Habits { std::fs::read_to_string(file()).map(|t| Habits::parse(&t)).unwrap_or_default() }
    pub fn parse(t: &str) -> Habits {
        let mut h = Habits::default();
        for l in t.lines() {
            if let Some(d) = l.strip_prefix("day=") { h.day = d.parse().unwrap_or(0); continue; }
            let p: Vec<&str> = l.split('|').collect();
            if p.len() != 6 { continue; }
            let mut at = [0.0; 4];
            for (a, s) in at.iter_mut().zip(&p[2..]) { *a = s.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(0.0); }
            h.all.insert(p[0].into(), Habit { key: p[1].into(), at });
        }
        h
    }
    pub fn to_text(&self) -> String {
        let mut l: Vec<String> = self.all.iter().map(|(n, h)| format!("{}|{}|{:.2}|{:.2}|{:.2}|{:.2}\n", n.replace('|', " "), h.key.replace('|', " "), h.at[0], h.at[1], h.at[2], h.at[3])).collect();
        l.sort();
        format!("day={}\n{}", self.day, l.concat())
    }
    fn save(&self) {
        let t = config::dir().join("habits.tmp");
        if std::fs::write(&t, self.to_text()).is_ok() { let _ = std::fs::rename(t, file()); }
    }
    /// Everything back to nothing; the empty file stays, so that the start is not filled in again.
    pub fn forget(&mut self) { *self = Habits { day: today(), ..Default::default() }; self.save(); }
    /// The very first time there is nothing to go by yet; Windows has counted a little and gives a start.
    pub fn begin(&mut self, apps: &[App]) { if !file().exists() { self.fill(apps, &crate::startup::fronts(), today()); self.save(); } }
    fn fill(&mut self, apps: &[App], seen: &[(String, u32, f32)], day: i64) {
        self.fade(day);
        for a in apps {
            let Some((_, n, days)) = a.key.strip_prefix("app:").and_then(|k| seen.iter().find(|s| s.0 == k)) else { continue };
            // a rough hint only, the real counts soon outweigh it
            let v = (*n as f32).sqrt().min(30.0) * 0.5f32.powf(days / HALF) / 4.0;
            if v > 0.05 { self.all.entry(fold(&a.name)).or_insert(Habit { key: a.key.clone(), at: [v; 4] }); }
        }
    }

    /// Old uses fade, so that the order follows what someone does now.
    fn fade(&mut self, day: i64) {
        if self.day == day { return; }
        let k = if self.day == 0 { 1.0 } else { 0.5f32.powf((day - self.day).max(0) as f32 / HALF) };
        self.day = day;
        for h in self.all.values_mut() { h.at.iter_mut().for_each(|x| *x *= k); }
        self.all.retain(|_, h| h.at.iter().sum::<f32>() > 0.05);
    }
    fn count(&mut self, a: &App, day: i64, part: usize) {
        self.fade(day);
        let h = self.all.entry(fold(&a.name)).or_default();
        h.key = a.key.to_lowercase();
        h.at[part] += 1.0;
    }
    /// This app came to the front.
    pub fn saw(&mut self, a: &App) {
        let n = fold(&a.name);
        if n.is_empty() || self.last.get(&n).is_some_and(|t| t.elapsed() < AGAIN) { return; }
        self.last.insert(n, Instant::now());
        self.count(a, today(), part(crate::alarm::now() % 86400 / 3600));
        self.save();
    }
    /// The same program has one name as a running window and perhaps another one in the list of apps; then its file tells.
    pub fn of(&self, a: &App) -> Option<&Habit> {
        self.all.get(&fold(&a.name)).or_else(|| self.all.values().find(|h| h.key == a.key || h.key.strip_prefix("exe:").is_some_and(|f| a.key.ends_with(&format!("\\{f}")))))
    }
    /// How much this app is wanted now: what is used at this time of day counts more.
    pub fn rank(&self, a: &App, part: usize) -> f32 { self.of(a).map_or(0.0, |h| h.at.iter().sum::<f32>() + 2.0 * h.at[part]) }
    pub fn ranks(&self, l: &[App]) -> Vec<f32> { let p = part(crate::alarm::now() % 86400 / 3600); l.iter().map(|a| self.rank(a, p)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(n: &str, k: &str) -> App { App { name: n.into(), launch: k.into(), key: k.into() } }
    #[test]
    fn the_time_of_day_and_the_weeks_count() {
        let mut h = Habits::default();
        let (mail, game) = (app("Mail", "exe:mail.exe"), app("Game", "exe:game.exe"));
        for _ in 0..4 { h.count(&mail, 100, 1); }
        for _ in 0..3 { h.count(&game, 100, 3); }
        assert!(h.rank(&mail, 1) > h.rank(&game, 1) && h.rank(&game, 3) > h.rank(&mail, 3));
        let before = h.rank(&mail, 0);
        h.count(&game, 114, 3);
        assert!((h.rank(&mail, 0) - before / 2.0).abs() < 0.01);
        h.count(&game, 300, 3);
        assert_eq!(h.rank(&mail, 1), 0.0);
    }
    #[test]
    fn starts_from_what_windows_counted() {
        let mut h = Habits::default();
        let l = [app("A", "app:a"), app("B", "app:b"), app("C", "app:c")];
        h.fill(&l, &[("b".into(), 100, 0.0), ("a".into(), 100, 28.0), ("zz".into(), 9, 0.0)], 7);
        assert!(h.rank(&l[1], 0) > h.rank(&l[0], 0) && h.rank(&l[0], 0) > 0.0 && h.of(&l[2]).is_none());
    }
    #[test]
    fn finds_a_program_by_its_file_and_survives_the_disk() {
        let mut h = Habits::default();
        h.count(&app("Code | Editor", "exe:code.exe"), 5, 2);
        let h = Habits::parse(&h.to_text());
        assert!(h.rank(&app("Visual Studio Code", r"app:{6d80}\vs\code.exe"), 2) > 0.0);
        assert_eq!(h.rank(&app("Barcode", r"app:{6d80}\vs\barcode.exe"), 2), 0.0);
        assert_eq!(Habits::parse("day=x\nbad|line\na|b|nan|-1|1|2").all["a"].at, [0.0, 0.0, 1.0, 2.0]);
    }
}
