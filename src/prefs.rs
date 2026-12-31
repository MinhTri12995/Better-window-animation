//! The settings card. A page is a plain list of rows, each with one control; every change works at once.
use crate::{ai::has_key, lang::tr, say};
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
pub fn pages() -> [(&'static str, &'static str, Rgba); 9] { [("Dock", "\u{E90E}", [0.24, 0.55, 1.0, 1.0]), (tr("Thanh menu", "Menu bar"), "\u{E700}", [0.40, 0.44, 0.52, 1.0]), (tr("Hiệu ứng", "Effects"), "\u{E945}", [0.72, 0.38, 0.95, 1.0]),
    (tr("Bộ nhớ", "Memory"), "\u{E950}", [0.18, 0.70, 0.46, 1.0]), ("Clipboard", "\u{F0E3}", [0.95, 0.60, 0.18, 1.0]), (tr("Báo thức", "Alarm"), "\u{EA8F}", [0.95, 0.36, 0.34, 1.0]), (tr("Sắp xếp app", "Sorting apps"), "\u{E8CB}", [0.16, 0.66, 0.80, 1.0]), (tr("Chế độ", "Modes"), "\u{E8B2}", [0.90, 0.30, 0.36, 1.0]), (tr("Chung", "General"), "\u{E713}", [0.45, 0.47, 0.52, 1.0])] }
const COUNT: usize = 9;
pub const RINGS: [&str; 5] = ["Alarm01", "Alarm02", "Alarm03", "Alarm05", "Alarm08"];
pub const KEEPS: [u32; 4] = [50, 100, 200, 400];
pub const SNOOZE: [u32; 4] = [5, 10, 15, 30];
pub const FOCUS: [u32; 4] = [15, 30, 45, 60];
const STUDY: [u32; 2] = [25, 50];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key { Icon, Zoom, Magnify, Hide, Wait, Bar(u8), Genie, Pace, Auto, Limit, Pause, Lean, Forget, WinV, Pics, Keep, Wipe, Sound, Ring, Snooze, Bells, Order, Habits, Secret, Ai, Unlearn, Bye, Island, Focus, Study, Switching, Sense, Helper, WinTab, Tidy, Color, Start, Lang, Tray, File, Reset, Quit }
#[derive(Clone, PartialEq, Debug)]
pub enum Ctl { Switch(bool), Slide { v: f32, lo: f32, hi: f32, step: f32, show: String }, Pick(usize, Vec<String>), Button(&'static str) }
pub struct Row { pub key: Key, pub name: &'static str, pub about: String, pub ctl: Ctl }

pub fn rows(page: usize, c: &Config, start: bool) -> Vec<Row> {
    let r = |key, name, about: &str, ctl| Row { key, name, about: about.into(), ctl };
    let slide = |v: f32, lo, hi, step, show: String| Ctl::Slide { v, lo, hi, step, show };
    let pick = |at: Option<usize>, l: &[&str]| Ctl::Pick(at.unwrap_or(0), l.iter().map(|s| s.to_string()).collect());
    let bar = |s: Show, name, about| r(Key::Bar(s as u8), name, about, Ctl::Switch(c.shows(s)));
    match page {
        0 => vec![r(Key::Icon, tr("Cỡ icon", "Icon size"), tr("Dock to hay nhỏ", "How large the dock is"), slide(c.icon, 28.0, 64.0, 2.0, format!("{:.0}", c.icon))),
            r(Key::Magnify, tr("Phóng to khi rê chuột", "Magnify under the cursor"), tr("Icon nở ra dưới con trỏ", "Icons grow as you point at them"), Ctl::Switch(c.magnify)),
            r(Key::Zoom, tr("Độ phóng to", "Magnification"), tr("Icon nở tối đa bao nhiêu", "How far icons grow"), slide(c.zoom, 1.1, 2.2, 0.1, format!("{:.1}×", c.zoom))),
            r(Key::Hide, tr("Tự ẩn dock", "Hide the dock"), tr("Kéo chuột xuống đáy để hiện lại", "Move the mouse to the bottom to show it"), Ctl::Switch(c.autohide)),
            r(Key::Wait, tr("Chờ trước khi ẩn", "Wait before hiding"), tr("Tính từ lúc chuột rời dock", "After the mouse leaves the dock"), slide(c.hide_ms as f32 / 1000.0, 0.1, 2.0, 0.1, say!("{:.1} giây", "{:.1} s", c.hide_ms as f32 / 1000.0)))],
        1 => vec![bar(Show::Title, tr("Tên cửa sổ", "Window title"), tr("Chữ mờ cạnh tên app", "The dim text beside the app name")), bar(Show::Cpu, "CPU", tr("Bấm vào để mở trình quản lý tác vụ", "Click it for the task manager")), bar(Show::Ram, "RAM", tr("Bấm vào để xem và dọn", "Click it to look and clean")),
            bar(Show::Gb, tr("Số GB cạnh phần trăm RAM", "Gigabytes beside the RAM percentage"), tr("Tắt cho gọn hơn", "Turn off for a tidier bar")), bar(Show::Clip, tr("Nút clipboard", "Clipboard button"), tr("Win+V vẫn mở được khi tắt", "Win+V works without it")), bar(Show::Bell, tr("Nút báo thức", "Alarm button"), tr("Hiện cả giờ sắp reo và đếm ngược", "Shows the next alarm and running timer")), bar(Show::Pct, tr("Phần trăm pin", "Battery percentage"), tr("Tắt thì chỉ còn hình cục pin", "Off leaves just the battery icon"))],
        2 => vec![r(Key::Genie, tr("Bay vào dock khi thu nhỏ", "Fly into the dock when minimized"), tr("Và bay ra khi mở lại", "And back out when restored"), Ctl::Switch(c.genie)),
            r(Key::Bye, tr("Tắt app chậm và êm", "Slow, soft closing"), tr("Cửa sổ thu lại rồi tan dần khi bấm nút X", "A window sinks back and dissolves when you click its X"), Ctl::Switch(c.bye)),
            r(Key::WinTab, tr("Win+Tab mở toàn cảnh cửa sổ", "Win+Tab shows all windows"), tr("Tắt để dùng bản của Windows", "Turn off to use the one of Windows"), Ctl::Switch(c.win_tab)),
            r(Key::Island, "Dynamic Island", tr("Hiện ở giữa thanh menu khi có nhạc", "In the middle of the menu bar while music plays"), Ctl::Switch(c.island)),
            r(Key::Pace, tr("Nhịp chuyển động", "Pace"), tr("Áp dụng cho mọi hiệu ứng của Lumen", "For everything that moves in Lumen"), pick(Some(c.pace as usize), &[tr("Êm", "Calm"), tr("Vừa", "Normal"), tr("Nhanh", "Quick")]))],
        3 => vec![r(Key::Auto, tr("Tự dọn RAM", "Clean memory automatically"), tr("Bỏ qua app đang mở và app đang chạy việc", "Skips the app in front and busy ones"), Ctl::Switch(c.ram_auto)),
            r(Key::Limit, tr("Dọn khi RAM vượt", "Clean when memory is above"), tr("Thấp quá thì dọn nhiều mà chẳng lợi", "Too low means more work for no gain"), slide(c.ram_threshold as f32, 50.0, 95.0, 5.0, format!("{}%", c.ram_threshold))),
            r(Key::Pause, tr("Nghỉ giữa hai lần dọn", "Pause between cleanings"), tr("Ít nhất chừng này", "At least this long"), slide(c.ram_cooldown_s as f32 / 60.0, 5.0, 60.0, 5.0, say!("{} phút", "{} min", c.ram_cooldown_s / 60))),
            r(Key::Lean, tr("Tắt tự chạy của app ít dùng", "Stop unused apps from starting"), tr("App vẫn còn, chỉ chạy khi bạn mở", "They stay installed, run when opened"), Ctl::Switch(c.lean)),
            r(Key::Forget, tr("App không bao giờ dọn", "Apps never cleaned"), &if c.ram_keep.is_empty() { tr("Chưa chọn app nào", "None chosen").to_string() } else { c.ram_keep.iter().map(|k| k.trim_end_matches(".exe")).collect::<Vec<_>>().join(", ") }, Ctl::Button(tr("Bỏ hết", "Clear")))],
        4 => vec![r(Key::WinV, tr("Win+V mở clipboard Lumen", "Win+V opens Lumen's clipboard"), tr("Tắt để dùng bản của Windows", "Turn off to use the one of Windows"), Ctl::Switch(c.win_v)), r(Key::Pics, tr("Nhớ cả ảnh", "Keep images too"), tr("Ảnh chụp màn hình và ảnh đã chép", "Screenshots and copied images"), Ctl::Switch(c.clip_pics)),
            r(Key::Keep, tr("Số mục giữ lại", "Items to keep"), tr("Mục đã ghim không tính", "Pinned ones do not count"), pick(KEEPS.iter().position(|k| *k == c.clip_keep), &["50", "100", "200", "400"])),
            r(Key::Wipe, tr("Xoá lịch sử", "Clear history"), tr("Mục đã ghim vẫn còn", "Pinned items stay"), Ctl::Button(tr("Xoá", "Clear")))],
        5 => vec![r(Key::Sound, tr("Âm thanh", "Sound"), tr("Tắt thì chỉ hiện thông báo", "Off shows the banner only"), Ctl::Switch(c.sound)), r(Key::Ring, tr("Chuông báo thức", "Alarm sound"), tr("Bấm để nghe thử", "Click to listen"), pick(Some(c.ring as usize), &["1", "2", "3", "4", "5"])),
            r(Key::Snooze, tr("Nhắc lại sau", "Snooze for"), tr("Phút, khi bấm Nhắc lại", "Minutes, when you press Snooze"), pick(SNOOZE.iter().position(|k| *k == c.snooze), &["5", "10", "15", "30"])), r(Key::Bells, tr("Báo thức của bạn", "Your alarms"), tr("Thêm, sửa, tắt bớt", "Add, change, turn off"), Ctl::Button(tr("Mở", "Open")))],
        6 => vec![r(Key::Order, tr("Thứ tự trong màn hình app", "Order in Launchpad"), tr("Đổi được ngay cạnh ô tìm app", "Also beside its search field"), pick(Some(c.order as usize), &[tr("Dùng", "Use"), tr("Nhóm", "Group"), "A-Z"])),
            r(Key::Habits, tr("Ghi nhận app hay dùng", "Learn which apps you use"), tr("Đếm và lưu ngay trên máy này", "Counted and kept on this PC"), Ctl::Switch(c.habits)),
            r(Key::Secret, tr("Key xKiro", "xKiro key"), if has_key() { tr("Đã lưu, chỉ mở được trên máy này", "Saved, only this PC can open it") } else { tr("Chép key rồi bấm Dán", "Copy your key, then press Paste") }, Ctl::Button(if has_key() { tr("Xoá", "Remove") } else { tr("Dán", "Paste") })),
            r(Key::Helper, tr("Trợ lý trong ô tìm kiếm", "Assistant in the search field"), tr("Chỉ gửi cho xKiro khi bạn bấm Hỏi", "Sends to xKiro only when you ask"), Ctl::Switch(c.helper)),
            r(Key::Ai, tr("Nhờ AI chia nhóm", "Let the AI make groups"), &crate::ai::line(), Ctl::Button(tr("Phân tích", "Sort"))),
            r(Key::Unlearn, tr("Xoá số liệu đã ghi", "Forget what was learned"), tr("Cả số lần dùng lẫn các nhóm", "The counts and the groups"), Ctl::Button(tr("Xoá", "Clear")))],
        7 => vec![r(Key::Switching, tr("Tự bật chế độ", "Switch modes by itself"), tr("Khi mở game hoặc xem phim toàn màn hình", "When a game opens or a film fills the screen"), Ctl::Switch(c.auto)),
            r(Key::Sense, tr("Nhờ AI nhận diện", "Let the AI recognise"), tr("Gửi tên app và tên phim cho xKiro", "Sends names of apps and films to xKiro"), Ctl::Switch(c.sense)),
            r(Key::Tidy, tr("Đóng app thừa khi chơi game", "Close extras for a game"), tr("Thoát game thì mở lại", "They open again afterwards"), Ctl::Switch(c.tidy)),
            r(Key::Color, tr("Màu điện ảnh khi xem phim", "Cinema colours for films"), tr("Hết phim thì trả lại màu cũ", "The old colours return afterwards"), Ctl::Switch(c.color)),
            r(Key::Focus, tr("Tập trung trong", "Focus for"), tr("Phút, Windows không hiện thông báo", "Minutes without notifications of Windows"), pick(FOCUS.iter().position(|k| *k == c.focus), &["15", "30", "45", "60"])),
            r(Key::Study, tr("Một hiệp học", "One round of study"), tr("Phút học và phút nghỉ", "Minutes of study and of rest"), pick(STUDY.iter().position(|k| *k == c.study), &["25 + 5", "50 + 10"]))],
        _ => vec![r(Key::Start, tr("Chạy cùng Windows", "Start with Windows"), tr("Lumen tự mở khi bật máy", "Lumen opens when the PC starts"), Ctl::Switch(start)),
            r(Key::Lang, tr("Ngôn ngữ", "Language"), tr("Đổi ngay, không cần mở lại", "Changes at once"), pick(Some(match c.lang.as_str() { "vi" => 0, "en" => 1, _ => crate::lang::en() as usize }), &["Việt", "English"])), // vi
            r(Key::Tray, tr("Khay của Windows", "Windows tray"), tr("Hiện taskbar gốc trong chốc lát", "Shows the original taskbar for a moment"), Ctl::Button(tr("Hiện", "Show"))),
            r(Key::File, tr("File cài đặt", "Settings file"), tr("Cho ai thích sửa tay", "For those who like to edit by hand"), Ctl::Button(tr("Mở", "Open"))), r(Key::Reset, tr("Khôi phục mặc định", "Restore defaults"), tr("Giữ nguyên các app trên dock", "Keeps the apps in your dock"), Ctl::Button(tr("Khôi phục", "Restore"))), r(Key::Quit, tr("Thoát Lumen", "Quit Lumen"), tr("Taskbar của Windows hiện lại ngay", "The Windows taskbar returns at once"), Ctl::Button(tr("Thoát", "Quit")))],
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
        Key::Order => c.order = (v as u8).min(2), Key::Habits => c.habits = b, Key::Bye => c.bye = b, Key::Island => c.island = b, Key::Switching => c.auto = b, Key::Sense => c.sense = b, Key::Helper => c.helper = b, Key::WinTab => c.win_tab = b, Key::Tidy => c.tidy = b, Key::Color => c.color = b, Key::Study => c.study = STUDY[(v as usize).min(1)], Key::Focus => c.focus = FOCUS[(v as usize).min(3)],
        Key::Sound => c.sound = b, Key::Ring => c.ring = v as u8, Key::Snooze => c.snooze = SNOOZE[(v as usize).min(3)],
        Key::Lang => c.lang = if b { "en" } else { "vi" }.into(),
        Key::Reset => *c = Config { ai_url: c.ai_url.clone(), ai_model: c.ai_model.clone(), lang: c.lang.clone(), pins: c.pins.clone(), ..Config::default() },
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
    pub fn go(&mut self, n: usize) { let n = n.min(COUNT - 1); if n != self.page { (self.page, self.come, self.dirty, self.sure, self.waking) = (n, 0.0, true, None, true); self.knobs.clear(); } }
    pub fn turn(&mut self, d: i32) { self.go((self.page as i32 + d).rem_euclid(COUNT as i32) as usize); }
    pub fn point(&mut self, a: Option<Act>) { if self.over != a { (self.over, self.dirty) = (a, true); } }

    fn value(x: f32, lo: f32, hi: f32, step: f32) -> f32 { let p = ((x - (WIDE - TRACK)) / TRACK).clamp(0.0, 1.0); (lo + ((hi - lo) * p / step).round() * step).clamp(lo, hi) }
    pub fn hit(&self, x: f32, y: f32, c: &Config) -> Option<Act> {
        let (x, y) = (x - M, y - M);
        if (12.0..SIDE - 8.0).contains(&x) { let n = (y - Self::tab_y(0)) / 42.0; return (0.0..COUNT as f32).contains(&n).then_some(Act::Page(n as usize)); }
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
    fn cell(n: usize) -> f32 { if n < 4 { 62.0 } else if n == 5 { 36.0 } else { 46.0 } }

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
            for (n, (t, gl, k)) in pages().iter().enumerate() {
                let y = Self::tab_y(n);
                if self.over == Some(Act::Page(n)) && n != self.page { c.fill(10.0, y, SIDE - 20.0, 38.0, 11.0, white(0.06)); }
                c.fill(18.0, y + 6.5, 25.0, 25.0, 7.0, *k);
                c.glyph(gl, 18.0, y + 6.5, 25.0, 25.0, 13.0, WHITE);
                c.text(t, 53.0, y, 110.0, 37.0, 13.0, if n == self.page { 600 } else { 500 }, Align::Left, white(if n == self.page { 1.0 } else { 0.78 }));
            }
            c.text(&say!("Phiên bản {}", "Version {}", env!("CARGO_PKG_VERSION")), 18.0, H - 34.0, 140.0, 20.0, 10.5, 400, Align::Left, white(0.38));
        });
        let _ = g.redraw(&self.sf, g.s, |c| {
            c.text(pages()[self.page].0, 0.0, 12.0, 300.0, 34.0, 19.0, 700, Align::Left, WHITE);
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
                        c.text(if sure { tr("Chắc chưa?", "Sure?") } else { t }, WIDE - 92.0, y + 12.0, 92.0, 29.0, 12.0, 600, Align::Center, WHITE);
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
        for page in 0..COUNT {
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
