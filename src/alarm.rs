//! Alarms, reminders and timers: when they ring, how they are kept, and how a typed line becomes one.
//! Times are local wall clock seconds, counted from the Julian day.
use crate::{lang::{en, tr}, say};
use crate::{calendar::jd, config, sys::fold};
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Alarm, Remind, Timer }
#[derive(Clone, PartialEq, Debug)]
pub struct Item { pub id: u64, pub kind: Kind, pub next: i64, /// Monday is the lowest bit; none means once.
    pub days: u8, pub on: bool, pub span: i64, pub text: String }

pub const DAY: i64 = 86400;
/// The day of the week, 0 for Monday.
pub fn name(n: usize) -> &'static str { let n = n % 7; if en() { ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][n] } else { ["Thứ Hai", "Thứ Ba", "Thứ Tư", "Thứ Năm", "Thứ Sáu", "Thứ Bảy", "Chủ Nhật"][n] } } // vi
pub fn short(n: usize) -> &'static str { let n = n % 7; if en() { ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][n] } else { ["T2", "T3", "T4", "T5", "T6", "T7", "CN"][n] } }

pub fn now() -> i64 { let t = unsafe { GetLocalTime() }; jd(t.wDay as i64, t.wMonth as i64, t.wYear as i64) * DAY + t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64 }
pub fn hm(t: i64) -> String { format!("{:02}:{:02}", t % DAY / 3600, t % 3600 / 60) }

/// Today, with the year.
pub fn today() -> String { let t = unsafe { GetLocalTime() }; format!("{}/{}/{}", t.wDay, t.wMonth, t.wYear) }

/// Day and month of a Julian day.
fn date(j: i64) -> (i64, i64) {
    let a = j + 32044;
    let b = (4 * a + 3) / 146097;
    let c = a - 146097 * b / 4;
    let d = (4 * c + 3) / 1461;
    let e = c - 1461 * d / 4;
    let m = (5 * e + 2) / 153;
    (e - (153 * m + 2) / 5 + 1, m + 3 - 12 * (m / 10))
}

/// The next time the clock shows `sec` of the day on one of `days`.
pub fn next_after(now: i64, sec: i64, days: u8) -> i64 {
    let today = now / DAY;
    (today..today + 9).map(|d| (d, d * DAY + sec)).find(|(d, t)| *t > now && (days == 0 || days >> (d % 7) & 1 == 1)).map_or(now + DAY, |x| x.1)
}

pub fn left(s: i64) -> String {
    let s = s.max(0);
    match (s / DAY, s % DAY / 3600, s % 3600 / 60) {
        (0, 0, 0) => say!("{s} giây", "{s} s"), (0, 0, m) => say!("{m} phút", "{m} min"), (0, h, 0) => say!("{h} giờ", "{h} h"), (0, h, m) => say!("{h} giờ {m} phút", "{h} h {m} min"),
        (d, 0, _) => say!("{d} ngày", "{d} days"), (d, h, _) => say!("{d} ngày {h} giờ", "{d} d {h} h"),
    }
}
pub fn day(t: i64, now: i64) -> String {
    match t / DAY - now / DAY { 0 => tr("Hôm nay", "Today").into(), 1 => tr("Ngày mai", "Tomorrow").into(), n if n < 7 => name((t / DAY % 7) as usize).into(), _ => { let (d, m) = date(t / DAY); format!("{} {d}/{m}", short((t / DAY % 7) as usize)) } }
}
pub fn repeat(days: u8) -> String {
    match days { 0 => tr("Một lần", "Once").into(), 127 => tr("Mỗi ngày", "Every day").into(), 31 => tr("Thứ Hai đến Thứ Sáu", "Monday to Friday").into(), 96 => tr("Cuối tuần", "Weekends").into(), d => (0..7).filter(|n| d >> n & 1 == 1).map(|n| short(n)).collect::<Vec<_>>().join(", ") }
}

/// "7h30" gives [(7, "h"), (30, "")].
fn pieces(w: &str) -> Option<Vec<(i64, String)>> {
    if !w.starts_with(|c: char| c.is_ascii_digit()) { return None; }
    let (mut v, mut c): (Vec<(i64, String)>, _) = (vec![], w.chars().peekable());
    while c.peek().is_some() {
        let mut n = String::new();
        while let Some(d) = c.next_if(|c| c.is_ascii_digit()) { n.push(d); }
        let mut u = String::new();
        while let Some(d) = c.next_if(|c| !c.is_ascii_digit()) { u.push(d); }
        if n.len() > 4 { return None; }
        v.push((n.parse().ok()?, u));
    }
    Some(v)
}

/// Puts English times into the words the reader below knows: "in 20 min tea" becomes "20 phut nua tea".
fn english(line: &str) -> String {
    const WEEK: [(&str, &str); 7] = [("mon", "t2"), ("tue", "t3"), ("wed", "t4"), ("thu", "t5"), ("fri", "t6"), ("sat", "t7"), ("sun", "cn")];
    let w: Vec<&str> = line.split_whitespace().collect();
    let low: Vec<String> = w.iter().map(|w| w.to_lowercase().trim_end_matches([',', '.', ';']).to_string()).collect();
    let at = |i: usize| low.get(i).map_or("", String::as_str);
    let num = |i: usize| at(i).starts_with(|c: char| c.is_ascii_digit());
    let week = |s: &str| WEEK.iter().find(|(n, _)| s == *n || s.starts_with(n) && ["day", "sday", "nesday", "rsday", "urday", "s", "rs"].contains(&s[3..].trim_end_matches("days").trim_end_matches('s')) || s.starts_with(n) && s.trim_end_matches('s').ends_with("day")).map(|x| x.1);
    let half = |s: &str| s.len() > 2 && s.starts_with(|c: char| c.is_ascii_digit()) && (s.ends_with("am") || s.ends_with("pm"));
    let sure = (0..low.len()).any(|i| half(at(i)) || matches!(at(i), "every" | "daily" | "tomorrow" | "today" | "tonight" | "weekdays" | "weekends" | "noon" | "midnight" | "wake" | "remind" | "minutes" | "minute" | "mins" | "hours" | "hour") || num(i) && matches!(at(i + 1), "am" | "pm") || matches!(at(i), "in" | "at") && num(i + 1));
    if !crate::lang::en() && !sure { return line.into(); }
    let (mut o, mut i, mut later): (Vec<String>, usize, bool) = (vec![], 0, false);
    let clock = |s: &str, pm: bool| { let (h, m) = s.split_once(':').unwrap_or((s, "0")); let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?); ((1..=12).contains(&h) && m < 60).then(|| format!("{}:{m:02}", h % 12 + if pm { 12 } else { 0 })) };
    while i < w.len() {
        let next = at(i + 1);
        let (put, n): (String, usize) = match at(i) {
            "remind" if next == "me" => (String::new(), if at(i + 2) == "to" { 3 } else { 2 }),
            "every" | "each" if next == "day" => ("moi ngay".into(), 2),
            "every" | "each" if week(next).is_some() => (format!("moi {}", week(next).unwrap()), 2),
            "daily" | "everyday" => ("moi ngay".into(), 1),
            "every" if next == "morning" => ("moi ngay".into(), 2),
            "weekdays" => ("moi t2 moi t3 moi t4 moi t5 moi t6".into(), 1),
            "weekends" => ("moi t7 moi cn".into(), 1),
            "every" if matches!(next, "weekday" | "weekend") => (if next == "weekday" { "moi t2 moi t3 moi t4 moi t5 moi t6" } else { "moi t7 moi cn" }.into(), 2),
            "tomorrow" => ("mai".into(), 1),
            "today" => ("hom nay".into(), 1),
            "tonight" => ("toi nay".into(), 1),
            "noon" => ("12:00".into(), 1),
            "midnight" => ("0:00".into(), 1),
            "on" | "next" if week(next).is_some() => (String::new(), 1),
            "at" if matches!(next, "noon" | "midnight") => (String::new(), 1),
            "at" if num(i + 1) => if next.bytes().all(|b| b.is_ascii_digit()) && !matches!(at(i + 2), "am" | "pm") { (format!("{next}h"), 2) } else { (String::new(), 1) },
            "in" if at(i + 1) == "the" && matches!(at(i + 2), "morning" | "afternoon" | "evening") => (if at(i + 2) == "morning" { "sang" } else { "chieu" }.into(), 3),
            "in" if num(i + 1) || matches!(next, "an" | "half") => { later = true; (String::new(), 1) }
            "half" if next == "an" && at(i + 2) == "hour" => ("30 phut".into(), 3),
            "an" if next == "hour" => ("1 tieng".into(), 2),
            s if half(s) => (clock(&s[..s.len() - 2], s.ends_with("pm")).unwrap_or_else(|| w[i].into()), 1),
            s if num(i) && matches!(next, "am" | "pm") => (clock(s, next == "pm").unwrap_or_else(|| w[i].into()), 2),
            s if num(i) && matches!(next, "m" | "min" | "mins" | "minute" | "minutes") => (format!("{s} phut"), 2),
            s if num(i) && matches!(next, "h" | "hr" | "hrs" | "hour" | "hours") => (format!("{s} tieng"), 2),
            s if num(i) && matches!(next, "sec" | "secs" | "second" | "seconds") => (format!("{s} giay"), 2),
            s if later && num(i) && s.ends_with(['h', 'm']) => (format!("{} {}", &s[..s.len() - 1], if s.ends_with('h') { "tieng" } else { "phut" }), 1),
            s if week(s).is_some() => (week(s).unwrap().into(), 1),
            _ => (w[i].into(), 1),
        };
        if !put.is_empty() { o.push(put); }
        i += n;
    }
    o.join(" ")
}

/// Reads lines such as "7h30 dậy", "10 phút nữa lấy đồ", "mai 9h họp", "mỗi ngày 6h chạy bộ", "thứ 6 14h nộp bài", "25/12 8h".
pub fn parse(line: &str, now: i64) -> Option<Item> {
    let line = english(line);
    let orig: Vec<&str> = line.split_whitespace().collect();
    let low: Vec<String> = orig.iter().map(|w| fold(w).trim_end_matches([',', '.', ';']).to_string()).collect();
    let mut used = vec![false; orig.len()];
    let (mut clock, mut span, mut day_at, mut days, mut half): (Option<i64>, i64, Option<i64>, u8, Option<&str>) = (None, 0, None, 0, None);
    let is = |i: usize, l: &[&str]| low.get(i).is_some_and(|w| l.contains(&w.as_str()));
    let today = now / DAY;
    let mut i = 0;
    while i < low.len() {
        let from = i;
        let every = i > 0 && is(i - 1, &["moi", "hang"]);
        if is(i, &["moi", "hang"]) && is(i + 1, &["ngay", "sang", "toi", "trua", "chieu"]) { days = 127; used[i] = true; if is(i + 1, &["ngay"]) { used[i + 1] = true; i += 1; } i += 1; continue; }
        if is(i, &["moi", "hang"]) && is(i + 1, &["thu", "chu", "cn", "t2", "t3", "t4", "t5", "t6", "t7"]) { used[i] = true; i += 1; continue; }
        // days of the week
        let week = if is(i, &["thu"]) { low.get(i + 1).and_then(|w| match w.as_str() { "2" | "hai" => Some(0), "3" | "ba" => Some(1), "4" | "tu" => Some(2), "5" | "nam" => Some(3), "6" | "sau" => Some(4), "7" | "bay" => Some(5), _ => None }).map(|d| (d, 2)) }
            else if is(i, &["chu"]) && is(i + 1, &["nhat"]) { Some((6, 2)) } else if is(i, &["cn"]) { Some((6, 1)) }
            else { ["t2", "t3", "t4", "t5", "t6", "t7"].iter().position(|t| low[i] == *t).map(|d| (d as i64, 1)) };
        if let Some((d, n)) = week {
            // a second day, or "mỗi" before it, makes it a repeating one
            if every || days != 0 && days != 127 { days |= 1 << d; } else if let Some(p) = day_at.filter(|p| *p >= today) { days = 1 << (p % 7) | 1 << d; day_at = None; } else { day_at = Some(today + (d - today % 7).rem_euclid(7)); }
            for u in &mut used[i..i + n] { *u = true; }
            i += n;
            continue;
        }
        if is(i, &["mai"]) { day_at = Some(today + 1); used[i] = true; if i > 0 && is(i - 1, &["ngay", "sang", "trua", "chieu", "toi"]) { used[i - 1] = true; } i += 1; continue; }
        if orig[i].to_lowercase() == "mốt" { day_at = Some(today + 2); used[i] = true; i += 1; continue; } // vi
        if is(i, &["hom"]) && is(i + 1, &["nay"]) { day_at = Some(today); used[i] = true; used[i + 1] = true; i += 2; continue; }
        if is(i, &["sang", "trua", "chieu", "toi", "dem"]) && half.is_none() && (clock.is_some() && used[i - 1] || is(i + 1, &["mai", "nay"]) || every) {
            half = ["sang", "trua", "chieu", "toi", "dem"].iter().find(|h| low[i] == **h).copied();
            used[i] = true;
            if is(i + 1, &["nay"]) { used[i + 1] = true; i += 1; }
            i += 1;
            continue;
        }
        if let Some((d, m)) = low[i].split_once('/').and_then(|(d, m)| Some((d.parse::<i64>().ok()?, m.parse::<i64>().ok()?))).filter(|(d, m)| (1..=31).contains(d) && (1..=12).contains(m)) {
            let y = unsafe { GetLocalTime() }.wYear as i64;
            let j = [y, y + 1].into_iter().map(|y| jd(d, m, y)).find(|j| *j >= today).unwrap_or(today);
            if date(j) != (d, m) { return None; }
            day_at = Some(j);
            used[i] = true;
            if i > 0 && is(i - 1, &["ngay"]) { used[i - 1] = true; }
            i += 1;
            continue;
        }
        let Some(mut p) = pieces(&low[i]) else { i += 1; continue };
        i += 1;
        // the unit may be a word of its own, and minutes may follow it
        const UNITS: [&str; 12] = ["h", "g", "gio", "tieng", "p", "ph", "phut", "min", "s", "giay", "ruoi", "nua"];
        if p.last().unwrap().1.is_empty() && p.len() == 1 && is(i, &UNITS[..10]) { p[0].1 = low[i].clone(); i += 1; }
        let hour = matches!(p[0].1.as_str(), "h" | "g" | "gio" | "tieng" | ":");
        if hour && p.len() == 1 {
            if is(i, &["ruoi"]) { p.push((30, String::new())); i += 1; }
            else if let Some(q) = low.get(i).and_then(|w| pieces(w)).filter(|q| q.len() == 1 && q[0].0 < 60 && (matches!(q[0].1.as_str(), "p" | "ph" | "phut") || q[0].1.is_empty() && is(i + 1, &["phut", "p"]) || q[0].1.is_empty() && p[0].1 == "gio" && q[0].0 >= 10)) {
                p.push(q[0].clone());
                i += 1;
                if q[0].1.is_empty() && is(i, &["phut", "p"]) { p[1].1 = "phut".into(); i += 1; }
            }
        }
        let later = is(i, &["nua"]);
        let mins = p.get(1).map_or(0, |x| x.0);
        match p[0].1.as_str() {
            "tieng" => span += p[0].0 * 3600 + mins * 60,
            "h" | "g" | "gio" if later => span += p[0].0 * 3600 + mins * 60,
            "h" | "g" | "gio" | ":" if p[0].0 < 24 && mins < 60 && p.len() <= 2 => clock = Some(p[0].0 * 3600 + mins * 60),
            "p" | "ph" | "phut" | "min" => span += p[0].0 * 60,
            "s" | "giay" => span += p[0].0,
            _ => { i = from + 1; continue; }
        }
        if later { i += 1; }
        for u in &mut used[from..i] { *u = true; }
        if from > 0 && is(from - 1, &["luc", "vao", "sau"]) { used[from - 1] = true; }
    }
    let wake = low.windows(2).any(|w| w[0] == "bao" && w[1] == "thuc") || low.iter().any(|w| matches!(w.as_str(), "day" | "wake" | "alarm"));
    let mut words: Vec<&str> = orig.iter().zip(&used).filter(|x| !x.1).map(|x| *x.0).collect();
    loop {
        let f: Vec<String> = words.iter().take(2).map(|w| fold(w)).collect();
        let n = match (f.first().map(String::as_str), f.get(1).map(String::as_str)) { (Some("bao"), Some("thuc")) | (Some("nhac"), Some("toi" | "minh" | "tui" | "nho" | "hen")) | (Some("hen"), Some("gio")) | (Some("dem"), Some("gio" | "nguoc")) => 2, (Some("nhac" | "nho" | "luc" | "vao" | "hen" | "de"), _) => 1, _ => break };
        words.drain(..n);
    }
    let mut text = words.join(" ");
    if let Some(c) = text.chars().next() { text = c.to_uppercase().collect::<String>() + &text[c.len_utf8()..]; }
    if span > 0 && clock.is_none() {
        if span > 7 * DAY { return None; }
        return Some(Item { id: 0, kind: if text.is_empty() { Kind::Timer } else { Kind::Remind }, next: now + span, days: 0, on: true, span, text });
    }
    let mut t = clock?;
    match half { Some("trua") if t < 6 * 3600 => t += DAY / 2, Some("chieu" | "toi") if t < DAY / 2 => t += DAY / 2, Some("dem") if (6 * 3600..DAY / 2).contains(&t) => t += DAY / 2, Some("dem" | "toi") if t / 3600 == 12 => t -= DAY / 2, _ => {} }
    let next = match day_at { Some(d) if days == 0 => { let n = d * DAY + t; if n > now { n } else if d == today { return None } else { n + 7 * DAY } } _ => next_after(now, t, days) };
    // a weekday that is today but already over means next week
    Some(Item { id: 0, kind: if wake || text.is_empty() { Kind::Alarm } else { Kind::Remind }, next, days, on: true, span: 0, text })
}

/// Takes out what is due. Each comes with how late it is: the PC may have slept.
pub fn due(all: &mut Vec<Item>, now: i64) -> Vec<(Item, i64)> {
    let mut v = vec![];
    for a in all.iter_mut().filter(|a| a.on && a.next <= now) {
        v.push((a.clone(), now - a.next));
        if a.days != 0 { a.next = next_after(now, a.next % DAY, a.days); } else { a.on = false; }
    }
    // an alarm may be wanted again, a reminder or a repeat of one is done with
    all.retain(|a| a.on || a.kind == Kind::Alarm && a.span == 0);
    v
}

/// Plays one of the sounds that come with Windows. Test runs stay silent.
pub fn sound(name: &str, again: bool) {
    use windows::Win32::Media::Audio::*;
    if cfg!(debug_assertions) && std::env::var_os("LUMEN_DATA").is_some() && std::env::var_os("LUMEN_LOUD").is_none() { return; }
    let p = crate::sys::wide(&format!("{}\\Media\\{name}.wav", std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into())));
    unsafe { let _ = PlaySoundW(crate::sys::pw(&p), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT | if again { SND_LOOP } else { SND_FLAGS(0) }); }
}
pub fn hush() { unsafe { let _ = windows::Win32::Media::Audio::PlaySoundW(None, None, windows::Win32::Media::Audio::SND_FLAGS(0)); } }

/// Asks Windows to wake the PC in time, where the power settings allow that. `None` takes it back.
pub fn wake_at(at: Option<i64>) {
    use {std::cell::Cell, windows::Win32::{Foundation::HANDLE, System::Threading::*}};
    thread_local! { static T: Cell<HANDLE> = const { Cell::new(HANDLE(std::ptr::null_mut())) }; }
    unsafe {
        if T.get().is_invalid() { let Ok(h) = CreateWaitableTimerW(None, true, None) else { return }; T.set(h); }
        match at {
            // negative means from now on, in steps of 100 ns
            Some(t) => { let due = -((t - now()).max(1) * 10_000_000); let _ = SetWaitableTimer(T.get(), &due, 0, None, None, true); }
            None => { let _ = CancelWaitableTimer(T.get()); }
        }
    }
}

fn file() -> std::path::PathBuf { config::dir().join("alarms.txt") }
pub fn to_text(all: &[Item]) -> String {
    all.iter().map(|a| format!("{}|{}|{}|{}|{}|{}\n", match a.kind { Kind::Alarm => "alarm", Kind::Remind => "remind", Kind::Timer => "timer" }, a.next, a.days, a.on, a.span, a.text.replace(['\n', '\r'], " "))).collect()
}
pub fn from_text(t: &str) -> Vec<Item> {
    t.lines().filter_map(|l| {
        let p: Vec<&str> = l.splitn(6, '|').collect();
        if p.len() != 6 { return None; }
        Some(Item { id: 0, kind: match p[0] { "alarm" => Kind::Alarm, "remind" => Kind::Remind, "timer" => Kind::Timer, _ => return None }, next: p[1].parse().ok()?, days: p[2].parse::<u8>().ok()? & 127, on: p[3] == "true", span: p[4].parse().ok()?, text: p[5].into() })
    }).enumerate().map(|(n, a)| Item { id: n as u64 + 1, ..a }).collect()
}
pub fn load() -> Vec<Item> { std::fs::read_to_string(file()).map(|t| from_text(&t)).unwrap_or_default() }
pub fn save(all: &[Item]) {
    let _ = std::fs::create_dir_all(config::dir());
    let tmp = config::dir().join("alarms.tmp");
    if std::fs::write(&tmp, to_text(all)).is_ok() { let _ = std::fs::rename(tmp, file()); }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Wednesday 30 December 2026, 14:00
    fn at() -> i64 { jd(30, 12, 2026) * DAY + 14 * 3600 }
    fn p(s: &str) -> (Kind, i64, i64, u8, String) { let a = parse(s, at()).unwrap_or_else(|| panic!("{s}")); (a.kind, a.next / DAY - at() / DAY, a.next % DAY / 60, a.days, a.text) }
    #[test]
    fn dates_go_both_ways() {
        assert_eq!(at() / DAY % 7, 2);
        for j in at() / DAY - 800..at() / DAY + 800 { let (d, m) = date(j); assert!([2024, 2025, 2026, 2027, 2028, 2029].iter().any(|y| jd(d, m, *y) == j)); }
    }
    #[test]
    fn reads_times() {
        assert_eq!(p("7h30 dậy"), (Kind::Alarm, 1, 450, 0, "Dậy".into()));
        assert_eq!(p("15:30 họp nhóm"), (Kind::Remind, 0, 930, 0, "Họp nhóm".into()));
        assert_eq!(p("nhắc tôi lúc 3 giờ chiều gọi mẹ"), (Kind::Remind, 0, 900, 0, "Gọi mẹ".into()));
        assert_eq!(p("báo thức 6 giờ rưỡi"), (Kind::Alarm, 1, 390, 0, "".into()));
        assert_eq!(p("8h tối nay xem phim"), (Kind::Remind, 0, 1200, 0, "Xem phim".into()));
        assert_eq!(p("7 giờ 15 đi học"), (Kind::Remind, 1, 435, 0, "Đi học".into()));
    }
    #[test]
    fn reads_english() {
        assert_eq!(p("7:30am wake up"), (Kind::Alarm, 1, 450, 0, "Wake up".into()));
        assert_eq!(p("in 20 min tea"), (Kind::Remind, 0, 860, 0, "Tea".into()));
        assert_eq!(p("in an hour call mum"), (Kind::Remind, 0, 900, 0, "Call mum".into()));
        assert_eq!(p("tomorrow 9am meeting"), (Kind::Remind, 1, 540, 0, "Meeting".into()));
        assert_eq!(p("every day 6am run"), (Kind::Remind, 1, 360, 127, "Run".into()));
        assert_eq!(p("mon wed 6pm gym").3, 0b101);
        assert_eq!(p("every monday 8am standup"), (Kind::Remind, 5, 480, 1, "Standup".into()));
        assert_eq!(p("remind me to pay rent on friday at 5 pm"), (Kind::Remind, 2, 1020, 0, "Pay rent".into()));
        assert_eq!(p("weekdays 7am").3, 31);
        assert_eq!(p("in 2h laundry"), (Kind::Remind, 0, 960, 0, "Laundry".into()));
        // printing something is no English
        assert_eq!(p("mai 9h in bài"), (Kind::Remind, 1, 540, 0, "In bài".into()));
    }
    #[test]
    fn reads_days() {
        assert_eq!(p("mai 9h họp"), (Kind::Remind, 1, 540, 0, "Họp".into()));
        assert_eq!(p("sáng mai 9h họp"), (Kind::Remind, 1, 540, 0, "Họp".into()));
        assert_eq!(p("thứ 6 14h nộp bài"), (Kind::Remind, 2, 840, 0, "Nộp bài".into()));
        assert_eq!(p("mỗi ngày 6h chạy bộ"), (Kind::Remind, 1, 360, 127, "Chạy bộ".into()));
        assert_eq!(p("mỗi thứ 2 8h họp lớp"), (Kind::Remind, 5, 480, 1, "Họp lớp".into()));
        assert_eq!(p("t2 t4 18h tập gym"), (Kind::Remind, 0, 1080, 5, "Tập gym".into()));
    }
    #[test]
    fn reads_spans() {
        let s = |t: &str| { let a = parse(t, at()).unwrap(); (a.kind, a.next - at(), a.text) };
        assert_eq!(s("10p"), (Kind::Timer, 600, "".into()));
        assert_eq!(s("20 phút nữa lấy đồ"), (Kind::Remind, 1200, "Lấy đồ".into()));
        assert_eq!(s("2 tiếng 30 phút"), (Kind::Timer, 9000, "".into()));
        assert_eq!(s("1 giờ nữa uống thuốc"), (Kind::Remind, 3600, "Uống thuốc".into()));
        assert_eq!(s("90s"), (Kind::Timer, 90, "".into()));
    }
    #[test]
    fn refuses_what_has_no_time() {
        for t in ["", "họp nhóm", "mai", "25h", "hôm nay 9h", "7h75"] { assert!(parse(t, at()).is_none(), "{t}"); }
    }
    #[test]
    fn rings_once_or_again() {
        let mk = |kind, days, off: i64| Item { id: 1, kind, next: at() + off, days, on: true, span: 0, text: String::new() };
        let mut v = vec![mk(Kind::Alarm, 127, -5), mk(Kind::Remind, 0, -3600), mk(Kind::Timer, 0, 0), mk(Kind::Alarm, 0, 60)];
        assert_eq!(due(&mut v, at()).iter().map(|d| d.1).collect::<Vec<_>>(), [5, 3600, 0]);
        assert_eq!((v.len(), v[0].next, v[0].on), (2, at() - 5 + DAY, true));
        assert!(due(&mut v, at()).is_empty());
    }
    #[test]
    fn keeps_its_items() {
        let v: Vec<Item> = ["mai 9h họp | nhóm", "10p", "mỗi ngày 6h dậy"].iter().enumerate().map(|(n, t)| Item { id: n as u64 + 1, ..parse(t, at()).unwrap() }).collect();
        assert_eq!(from_text(&to_text(&v)), v);
        assert!(from_text("junk\nalarm|x|1|true|0|a").is_empty());
    }
}
