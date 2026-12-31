//! How long someone studied and played, day by day. Counted on this PC, kept in `times.txt`, never sent anywhere.
use crate::config;

pub const STUDY: &str = "study";
const KEEP: i64 = 60;

#[derive(Default)]
pub struct Times { all: Vec<(i64, String, u32)>, new: u32 }

fn file() -> std::path::PathBuf { config::dir().join("times.txt") }

impl Times {
    pub fn load() -> Times { std::fs::read_to_string(file()).map(|t| Times::parse(&t)).unwrap_or_default() }
    /// One line for each day and thing: `day|name|seconds`.
    fn parse(t: &str) -> Times {
        Times { all: t.lines().filter_map(|l| { let mut p = l.split('|'); Some((p.next()?.parse().ok()?, p.next()?.to_string(), p.next()?.parse().ok()?)) }).collect(), new: 0 }
    }
    fn text(&self) -> String { self.all.iter().map(|(d, n, s)| format!("{d}|{n}|{s}\n")).collect() }
    /// One more second. A game called "study" would be a strange one, but it gets its own line too.
    pub fn add(&mut self, day: i64, game: Option<&str>) {
        let name = game.map_or(STUDY.into(), |g| format!("g:{}", g.replace(['|', '\n'], " ")));
        match self.all.iter_mut().find(|a| a.0 == day && a.1 == name) { Some(a) => a.2 += 1, None => { self.all.retain(|a| a.0 > day - KEEP && a.0 <= day); self.all.push((day, name, 1)); } }
        self.new += 1;
        if self.new >= 60 { self.save(); }
    }
    pub fn save(&mut self) { if self.new > 0 { self.new = 0; config::later(file(), self.text()); } }
    pub fn study(&self, day: i64) -> u32 { self.all.iter().find(|a| a.0 == day && a.1 == STUDY).map_or(0, |a| a.2) }
    /// The games of the last seven days, the most played first.
    pub fn games(&self, day: i64) -> Vec<(String, u32)> {
        let mut v: Vec<(String, u32)> = vec![];
        for (_, n, s) in self.all.iter().filter(|a| (day - 6..=day).contains(&a.0)) {
            let Some(n) = n.strip_prefix("g:") else { continue };
            match v.iter_mut().find(|x| x.0 == n) { Some(x) => x.1 += s, None => v.push((n.into(), *s)) }
        }
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_are_kept_apart_and_a_week_is_added_up() {
        let mut t = Times::parse("100|study|50\n99|g:Osu|30\n93|g:Osu|1000\nrubbish\n30|study|9\n");
        for _ in 0..5 { t.add(100, None); t.add(100, Some("A|b")); t.add(100, Some("Osu")); }
        assert_eq!((t.study(100), t.study(99)), (55, 0));
        assert_eq!(t.games(100), [("Osu".to_string(), 35), ("A b".to_string(), 5)]);
        // what is older than two months goes, and the rest survives being written down
        assert!(!t.text().contains("30|study"));
        assert_eq!(Times::parse(&t.text()).games(100), t.games(100));
    }
}
