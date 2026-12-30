//! The settings card. A page is a plain list of rows, each with one control; every change works at once.
use crate::{card::{Card, M}, config::{Config, Show}, gfx::*};
use std::collections::HashMap;
use windows::{core::*, UI::Composition::*, Win32::Foundation::HWND};

pub const W: f32 = 640.0;
pub const H: f32 = 470.0;
const SIDE: f32 = 176.0;
const LEFT: f32 = SIDE + 22.0;
const WIDE: f32 = W - LEFT - 20.0;
const ROWS: f32 = 62.0;
const ROW: f32 = 54.0;
const BLUE: Rgba = [0.20, 0.52, 1.0, 1.0];
const GREEN: Rgba = [0.2, 0.78, 0.4, 1.0];
const TRACK: f32 = 130.0;
pub const PAGES: [(&str, &str, Rgba); 7] = [("Dock", "\u{E90E}", [0.24, 0.55, 1.0, 1.0]), ("Thanh menu", "\u{E700}", [0.40, 0.44, 0.52, 1.0]), ("Hiệu ứng", "\u{E945}", [0.72, 0.38, 0.95, 1.0]),
    ("Bộ nhớ", "\u{E950}", [0.18, 0.70, 0.46, 1.0]), ("Clipboard", "\u{F0E3}", [0.95, 0.60, 0.18, 1.0]), ("Báo thức", "\u{EA8F}", [0.95, 0.36, 0.34, 1.0]), ("Chung", "\u{E713}", [0.45, 0.47, 0.52, 1.0])];
pub const RINGS: [&str; 5] = ["Alarm01", "Alarm02", "Alarm03", "Alarm05", "Alarm08"];
pub const KEEPS: [u32; 4] = [50, 100, 200, 400];
pub const SNOOZE: [u32; 4] = [5, 10, 15, 30];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key { Icon, Zoom, Magnify, Hide, Wait, Bar(u8), Genie, Pace, Auto, Limit, Pause, Lean, Forget, WinV, Pics, Keep, Wipe, Sound, Ring, Snooze, Bells, Start, Tray, File, Reset, Quit }
#[derive(Clone, PartialEq, Debug)]
pub enum Ctl { Switch(bool), Slide { v: f32, lo: f32, hi: f32, step: f32, show: String }, Pick(usize, Vec<String>), Button(&'static str) }
pub struct Row { pub key: Key, pub name: &'static str, pub about: String, pub ctl: Ctl }

pub fn rows(page: usize, c: &Config, start: bool) -> Vec<Row> {
    let r = |key, name, about: &str, ctl| Row { key, name, about: about.into(), ctl };
    let slide = |v: f32, lo, hi, step, show: String| Ctl::Slide { v, lo, hi, step, show };
    let pick = |at: Option<usize>, l: &[&str]| Ctl::Pick(at.unwrap_or(0), l.iter().map(|s| s.to_string()).collect());
    let bar = |s: Show, name, about| r(Key::Bar(s as u8), name, about, Ctl::Switch(c.shows(s)));
    match page {
        0 => vec![r(Key::Icon, "Cỡ icon", "Dock to hay nhỏ", slide(c.icon, 28.0, 64.0, 2.0, format!("{:.0}", c.icon))),
            r(Key::Magnify, "Phóng to khi rê chuột", "Icon nở ra dưới con trỏ", Ctl::Switch(c.magnify)),
            r(Key::Zoom, "Độ phóng to", "Icon nở tối đa bao nhiêu", slide(c.zoom, 1.1, 2.2, 0.1, format!("{:.1}×", c.zoom))),
            r(Key::Hide, "Tự ẩn dock", "Kéo chuột xuống đáy để hiện lại", Ctl::Switch(c.autohide)),
            r(Key::Wait, "Chờ trước khi ẩn", "Tính từ lúc chuột rời dock", slide(c.hide_ms as f32 / 1000.0, 0.1, 2.0, 0.1, format!("{:.1} giây", c.hide_ms as f32 / 1000.0)))],
        1 => vec![bar(Show::Title, "Tên cửa sổ", "Chữ mờ cạnh tên app"), bar(Show::Cpu, "CPU", "Bấm vào để mở trình quản lý tác vụ"), bar(Show::Ram, "RAM", "Bấm vào để xem và dọn"),
            bar(Show::Gb, "Số GB cạnh phần trăm RAM", "Tắt cho gọn hơn"), bar(Show::Clip, "Nút clipboard", "Win+V vẫn mở được khi tắt"), bar(Show::Bell, "Nút báo thức", "Hiện cả giờ sắp reo và đếm ngược"), bar(Show::Pct, "Phần trăm pin", "Tắt thì chỉ còn hình cục pin")],
        2 => vec![r(Key::Genie, "Bay vào dock khi thu nhỏ", "Và bay ra khi mở lại", Ctl::Switch(c.genie)),
            r(Key::Pace, "Nhịp chuyển động", "Áp dụng cho mọi hiệu ứng của Lumen", pick(Some(c.pace as usize), &["Êm", "Vừa", "Nhanh"]))],
        3 => vec![r(Key::Auto, "Tự dọn RAM", "Bỏ qua app đang mở và app đang chạy việc", Ctl::Switch(c.ram_auto)),
            r(Key::Limit, "Dọn khi RAM vượt", "Thấp quá thì dọn nhiều mà chẳng lợi", slide(c.ram_threshold as f32, 50.0, 95.0, 5.0, format!("{}%", c.ram_threshold))),
            r(Key::Pause, "Nghỉ giữa hai lần dọn", "Ít nhất chừng này", slide(c.ram_cooldown_s as f32 / 60.0, 5.0, 60.0, 5.0, format!("{} phút", c.ram_cooldown_s / 60))),
            r(Key::Lean, "Tắt tự chạy của app ít dùng", "App vẫn còn, chỉ chạy khi bạn mở", Ctl::Switch(c.lean)),
            r(Key::Forget, "App không bao giờ dọn", &if c.ram_keep.is_empty() { "Chưa chọn app nào".to_string() } else { c.ram_keep.iter().map(|k| k.trim_end_matches(".exe")).collect::<Vec<_>>().join(", ") }, Ctl::Button("Bỏ hết"))],
        4 => vec![r(Key::WinV, "Win+V mở clipboard Lumen", "Tắt để dùng bản của Windows", Ctl::Switch(c.win_v)), r(Key::Pics, "Nhớ cả ảnh", "Ảnh chụp màn hình và ảnh đã chép", Ctl::Switch(c.clip_pics)),
            r(Key::Keep, "Số mục giữ lại", "Mục đã ghim không tính", pick(KEEPS.iter().position(|k| *k == c.clip_keep), &["50", "100", "200", "400"])),
            r(Key::Wipe, "Xoá lịch sử", "Mục đã ghim vẫn còn", Ctl::Button("Xoá"))],
        5 => vec![r(Key::Sound, "Âm thanh", "Tắt thì chỉ hiện thông báo", Ctl::Switch(c.sound)), r(Key::Ring, "Chuông báo thức", "Bấm để nghe thử", pick(Some(c.ring as usize), &["1", "2", "3", "4", "5"])),
            r(Key::Snooze, "Nhắc lại sau", "Phút, khi bấm Nhắc lại", pick(SNOOZE.iter().position(|k| *k == c.snooze), &["5", "10", "15", "30"])), r(Key::Bells, "Báo thức của bạn", "Thêm, sửa, tắt bớt", Ctl::Button("Mở"))],
        _ => vec![r(Key::Start, "Chạy cùng Windows", "Lumen tự mở khi bật máy", Ctl::Switch(start)), r(Key::Tray, "Khay của Windows", "Hiện taskbar gốc trong chốc lát", Ctl::Button("Hiện")),
            r(Key::File, "File cài đặt", "Cho ai thích sửa tay", Ctl::Button("Mở")), r(Key::Reset, "Khôi phục mặc định", "Giữ nguyên các app trên dock", Ctl::Button("Khôi phục")), r(Key::Quit, "Thoát Lumen", "Taskbar của Windows hiện lại ngay", Ctl::Button("Thoát"))],
    }
}

/// Puts a value from a control into the settings. False when the key is no setting but something to do.
pub fn set(c: &mut Config, k: Key, v: f32) -> bool {
    let b = v != 0.0;
    match k {
        Key::Icon => c.icon = v, Key::Zoom => c.zoom = (v * 10.0).round() / 10.0, Key::Magnify => c.magnify = b, Key::Hide => c.autohide = b, Key::Wait => c.hide_ms = (v * 10.0).round() as u32 * 100,
        Key::Bar(m) => if b { c.bar |= m } else { c.bar &= !m },
        Key::Genie => c.genie = b, Key::Pace => c.pace = v as u8, Key::Auto => c.ram_auto = b, Key::Limit => c.ram_threshold = v as u32, Key::Pause => c.ram_cooldown_s = v as u64 * 60, Key::Lean => c.lean = b,
        Key::Forget => c.ram_keep.clear(), Key::WinV => c.win_v = b, Key::Pics => c.clip_pics = b, Key::Keep => c.clip_keep = KEEPS[(v as usize).min(3)],
        Key::Sound => c.sound = b, Key::Ring => c.ring = v as u8, Key::Snooze => c.snooze = SNOOZE[(v as usize).min(3)],
        Key::Reset => *c = Config { pins: c.pins.clone(), ..Config::default() },
        _ => return false,
    }
    true
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Page(usize), Set(Key, f32), Close }

pub struct Prefs { pub card: Card, page: usize, over: Option<Act>, pub dirty: bool, pub drag: Option<Key>, pub start: bool, face: SpriteVisual, sf: CompositionDrawingSurface, light: SpriteVisual, light_y: f32, knobs: HashMap<Key, f32>, come: f32, pub sure: Option<Key>, waking: bool }

impl Prefs {
    pub fn new(g: &Gfx, h: HWND, page: usize, start: bool) -> Result<Prefs> {
        let card = Card::sized(g, h, W, H, W / 2.0 + M)?;
        let sf = g.surface(WIDE + 8.0, H - 10.0, 1.0, |_| {})?;
        let face = g.comp.CreateSpriteVisual()?;
        face.SetSize(v2(WIDE + 8.0, H - 10.0))?;
        face.SetBrush(&g.comp.CreateSurfaceBrushWithSurface(&sf)?)?;
        let light = g.sprite(SIDE - 20.0, 38.0, |c| c.fill(0.0, 0.0, SIDE - 20.0, 38.0, 11.0, white(0.14)))?;
        card.body.Children()?.InsertAtTop(&face)?;
        card.body.Children()?.InsertBelow(&light, &card.face)?;
        Ok(Prefs { card, page, over: None, dirty: true, drag: None, start, face, sf, light, light_y: Self::tab_y(page), knobs: HashMap::new(), come: 0.0, sure: None, waking: true })
    }
    fn tab_y(n: usize) -> f32 { 56.0 + n as f32 * 42.0 }
    pub fn go(&mut self, n: usize) { let n = n.min(PAGES.len() - 1); if n != self.page { (self.page, self.come, self.dirty, self.sure, self.waking) = (n, 0.0, true, None, true); self.knobs.clear(); } }
    pub fn turn(&mut self, d: i32) { self.go((self.page as i32 + d).rem_euclid(PAGES.len() as i32) as usize); }
    pub fn point(&mut self, a: Option<Act>) { if self.over != a { (self.over, self.dirty) = (a, true); } }

    fn value(x: f32, lo: f32, hi: f32, step: f32) -> f32 { let p = ((x - (WIDE - TRACK)) / TRACK).clamp(0.0, 1.0); (lo + ((hi - lo) * p / step).round() * step).clamp(lo, hi) }
    pub fn hit(&self, x: f32, y: f32, c: &Config) -> Option<Act> {
        let (x, y) = (x - M, y - M);
        if (12.0..SIDE - 8.0).contains(&x) { let n = (y - Self::tab_y(0)) / 42.0; return (0.0..PAGES.len() as f32).contains(&n).then(|| Act::Page(n as usize)); }
        if x > W - 48.0 && y < 46.0 { return Some(Act::Close); }
        let n = (y - ROWS) / ROW;
        if n < 0.0 { return None; }
        let r = rows(self.page, c, self.start).into_iter().nth(n as usize)?;
        let x = x - LEFT;
        match r.ctl {
            Ctl::Switch(b) if (0.0..WIDE).contains(&x) => Some(Act::Set(r.key, !b as u8 as f32)),
            Ctl::Slide { lo, hi, step, .. } if x > WIDE - TRACK - 10.0 && x < WIDE + 10.0 => Some(Act::Set(r.key, Self::value(x, lo, hi, step))),
            Ctl::Pick(_, l) => { let w = Self::cell(l.len()); let at = (x - (WIDE - w * l.len() as f32)) / w; (at >= 0.0 && at < l.len() as f32).then(|| Act::Set(r.key, at.floor())) }
            Ctl::Button(_) if x > WIDE - 96.0 && x < WIDE => Some(Act::Set(r.key, 0.0)),
            _ => None,
        }
    }
    /// The value under the hand while a slider is held, wherever the hand went.
    pub fn pulled(&self, x: f32, c: &Config) -> Option<f32> {
        let r = rows(self.page, c, self.start).into_iter().find(|r| Some(r.key) == self.drag)?;
        if let Ctl::Slide { lo, hi, step, .. } = r.ctl { Some(Self::value(x - M - LEFT, lo, hi, step)) } else { None }
    }
    pub fn slides(&self, k: Key, c: &Config) -> bool { rows(self.page, c, self.start).iter().any(|r| r.key == k && matches!(r.ctl, Ctl::Slide { .. })) }
    fn cell(n: usize) -> f32 { if n == 3 { 62.0 } else if n == 5 { 36.0 } else { 46.0 } }

    pub fn step(&mut self, g: &Gfx, dt: f32, c: &Config) -> Option<bool> {
        let mut moving = self.card.slide(dt)?;
        if !self.dirty && !self.waking { return Some(moving); }
        let to = Self::tab_y(self.page);
        self.light_y = to + (self.light_y - to) * (-20.0 * dt).exp();
        if (self.light_y - to).abs() < 0.2 { self.light_y = to; }
        self.come = (self.come + dt / 0.26).min(1.0);
        let q = 1.0 - (1.0 - self.come).powi(3);
        let _ = self.light.SetOffset(v3(M + 10.0, M + self.light_y));
        let _ = self.face.SetOffset(v3(M + LEFT + 18.0 * (1.0 - q), M));
        let _ = self.face.SetOpacity(q);
        // switches and sliders glide to where they belong
        let l = rows(self.page, c, self.start);
        let mut glide = false;
        for r in &l {
            let to = match &r.ctl { Ctl::Switch(b) => *b as u8 as f32, Ctl::Slide { v, lo, hi, .. } => (v - lo) / (hi - lo), Ctl::Pick(n, _) => *n as f32, Ctl::Button(_) => continue };
            let k = self.knobs.entry(r.key).or_insert(to);
            if *k != to { *k = to + (*k - to) * (-22.0 * dt).exp(); if (*k - to).abs() < 0.004 { *k = to; } glide = true; }
        }
        if std::mem::take(&mut self.dirty) || glide { self.draw(g, &l); }
        self.waking = glide || self.come < 1.0 || self.light_y != to;
        moving |= self.waking;
        Some(moving)
    }

    fn draw(&self, g: &Gfx, l: &[Row]) {
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            c.fill(SIDE, 14.0, 0.8, H - 28.0, 0.0, white(0.10));
            crate::bar::sign(c, 18.0, 17.0, 22.0);
            c.text("Lumen", 48.0, 12.0, 110.0, 31.0, 16.0, 700, Align::Left, WHITE);
            for (n, (t, gl, k)) in PAGES.iter().enumerate() {
                let y = Self::tab_y(n);
                if self.over == Some(Act::Page(n)) && n != self.page { c.fill(10.0, y, SIDE - 20.0, 38.0, 11.0, white(0.06)); }
                c.fill(18.0, y + 6.5, 25.0, 25.0, 7.0, *k);
                c.glyph(gl, 18.0, y + 6.5, 25.0, 25.0, 13.0, WHITE);
                c.text(t, 53.0, y, 110.0, 37.0, 13.0, if n == self.page { 600 } else { 500 }, Align::Left, white(if n == self.page { 1.0 } else { 0.78 }));
            }
            c.text(concat!("Phiên bản ", env!("CARGO_PKG_VERSION")), 18.0, H - 34.0, 140.0, 20.0, 10.5, 400, Align::Left, white(0.38));
        });
        let _ = g.redraw(&self.sf, g.s, |c| {
            c.text(PAGES[self.page].0, 0.0, 12.0, 300.0, 34.0, 19.0, 700, Align::Left, WHITE);
            if self.over == Some(Act::Close) { c.fill(WIDE - 24.0, 14.0, 28.0, 28.0, 14.0, white(0.15)); }
            c.glyph("\u{E711}", WIDE - 24.0, 14.0, 28.0, 28.0, 11.0, white(0.75));
            for (n, r) in l.iter().enumerate() {
                let y = ROWS + n as f32 * ROW;
                if n > 0 { c.fill(0.0, y, WIDE, 0.8, 0.0, white(0.07)); }
                c.text(r.name, 0.0, y + 8.0, 230.0, 20.0, 13.0, 500, Align::Left, white(0.95));
                c.text(&r.about, 0.0, y + 27.0, 240.0, 18.0, 11.0, 400, Align::Left, white(0.48));
                let p = self.knobs.get(&r.key).copied().unwrap_or(0.0);
                let hot = matches!(self.over, Some(Act::Set(k, _)) if k == r.key);
                match &r.ctl {
                    Ctl::Switch(_) => {
                        c.fill(WIDE - 42.0, y + 15.0, 42.0, 24.0, 12.0, white(if hot { 0.26 } else { 0.2 }));
                        c.fill(WIDE - 42.0, y + 15.0, 42.0, 24.0, 12.0, [GREEN[0], GREEN[1], GREEN[2], p]);
                        c.fill(WIDE - 40.0 + 18.0 * p, y + 17.0, 20.0, 20.0, 10.0, WHITE);
                    }
                    Ctl::Slide { show, .. } => {
                        let x = WIDE - TRACK;
                        c.text(show, x - 78.0, y + 16.0, 66.0, 22.0, 12.0, 600, Align::Right, white(0.85));
                        c.fill(x, y + 25.0, TRACK, 4.0, 2.0, white(0.18));
                        c.fill(x, y + 25.0, TRACK * p, 4.0, 2.0, BLUE);
                        let d = if hot || self.drag == Some(r.key) { 19.0 } else { 16.0 };
                        c.fill(x + TRACK * p - d / 2.0, y + 27.0 - d / 2.0, d, d, d / 2.0, WHITE);
                    }
                    Ctl::Pick(at, l) => {
                        let w = Self::cell(l.len());
                        let x = WIDE - w * l.len() as f32;
                        c.fill(x, y + 12.0, w * l.len() as f32, 30.0, 10.0, white(0.10));
                        c.fill(x + p * w + 2.0, y + 14.0, w - 4.0, 26.0, 8.0, BLUE);
                        for (n, t) in l.iter().enumerate() { c.text(t, x + n as f32 * w, y + 12.0, w, 29.0, 12.0, 600, Align::Center, white(if n == *at { 1.0 } else { 0.7 })); }
                    }
                    Ctl::Button(t) => {
                        let sure = self.sure == Some(r.key);
                        c.fill(WIDE - 92.0, y + 12.0, 92.0, 30.0, 10.0, if sure { [0.85, 0.27, 0.24, 1.0] } else { white(if hot { 0.22 } else { 0.12 }) });
                        c.text(if sure { "Chắc chưa?" } else { t }, WIDE - 92.0, y + 12.0, 92.0, 29.0, 12.0, 600, Align::Center, WHITE);
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_control_reaches_its_setting() {
        for page in 0..PAGES.len() {
            for (n, r) in rows(page, &Config::default(), false).iter().enumerate() {
                assert!(ROWS + (n + 1) as f32 * ROW <= H, "{page} is too long");
                let mut c = Config::default();
                let v = match &r.ctl { Ctl::Switch(b) => !*b as u8 as f32, Ctl::Slide { v, lo, hi, .. } => if v == hi { *lo } else { *hi }, Ctl::Pick(at, l) => ((at + 1) % l.len()) as f32, Ctl::Button(_) => continue };
                if r.key == Key::Start { assert!(!set(&mut c, r.key, v)); continue; }
                assert!(set(&mut c, r.key, v));
                assert_ne!(c, Config::default(), "{:?}", r.key);
                assert_eq!(Config::parse(&c.to_text()), c, "{:?}", r.key);
                let now = rows(page, &c, false);
                match &now[n].ctl { Ctl::Switch(b) => assert_eq!(*b as u8 as f32, v), Ctl::Slide { v: w, .. } => assert!((w - v).abs() < 0.01), Ctl::Pick(at, _) => assert_eq!(*at as f32, v), _ => {} }
            }
        }
    }
}
