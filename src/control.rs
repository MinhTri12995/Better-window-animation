//! The control center: network, look, music, brightness, sound and battery in one card.
//! Wi-Fi and Bluetooth open into a sheet of their own: the tile grows over the card and its round button travels along.
use crate::{lang::tr, say};
use crate::{card::{Card, M, W}, gfx::*, motion::Spring, net::{Device, Net}};
use std::rc::Rc;
use windows::{core::*, UI::Composition::*, Win32::Foundation::HWND};

pub const H: f32 = 420.0;
const X: f32 = 16.0;
const IN: f32 = W - 2.0 * X;
const HALF: f32 = 150.0;
const RIGHT: f32 = W - X - HALF;
const BLUE: Rgba = [0.20, 0.52, 1.0, 1.0];
const TILE: f32 = 0.085;

/// What the worker found out. None: this PC has no such thing.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct State { pub wifi: Option<bool>, pub bt: Option<bool>, pub net: String, pub bright: Option<u8>, pub dark: bool, pub song: Option<Song>, pub nets: Option<Vec<Net>>, pub refused: bool, pub devs: Option<Vec<Device>> }
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Song { pub title: String, pub artist: String, pub playing: bool }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act { Wifi, Bt, WifiPage, BtPage, Dark, Night, Prev, Play, Next, Bright, Volume, Battery, Snip, Lock, Settings, Windows, Back, Flip, Row(usize), Foot }

pub struct Control { pub card: Card, pub st: State, pub cover: Option<Rc<Image>>, pub over: Option<Act>, pub drag: Option<Act>, pub vol: Option<u8>, pub bat: Option<(u8, bool)>, pub left: Option<u32>, pub dirty: bool, since: f32, sheet: Option<Sheet>, pub joining: Option<String> }

const BAR: f32 = 26.0;
const Y_MEDIA: f32 = 132.0;
const Y_BRIGHT: f32 = 218.0;
const Y_VOL: f32 = 288.0;
const Y_LAST: f32 = 358.0;

/// Where on a slider the cursor is, 0 to 100.
pub fn level(x: f32) -> u8 { (((x - M - X - 14.0 - BAR / 2.0) / (IN - 28.0 - BAR)).clamp(0.0, 1.0) * 100.0).round() as u8 }

pub fn hit(x: f32, y: f32) -> Option<Act> {
    let (x, y) = (x - M, y - M);
    let at = |x0: f32, y0: f32, w: f32, h: f32| (x0..x0 + w).contains(&x) && (y0..y0 + h).contains(&y);
    if at(X, 16.0, HALF, 54.0) { return Some(if x < X + 48.0 { Act::Wifi } else { Act::WifiPage }); }
    if at(X, 70.0, HALF, 54.0) { return Some(if x < X + 48.0 { Act::Bt } else { Act::BtPage }); }
    if at(RIGHT, 16.0, HALF, 50.0) { return Some(Act::Dark); }
    if at(RIGHT, 74.0, HALF, 50.0) { return Some(Act::Night); }
    for (n, a) in [Act::Prev, Act::Play, Act::Next].into_iter().enumerate() { if at(W - X - 112.0 + n as f32 * 34.0, Y_MEDIA + 20.0, 34.0, 38.0) { return Some(a); } }
    if at(X, Y_BRIGHT + 24.0, IN, 38.0) { return Some(Act::Bright); }
    if at(X, Y_VOL + 24.0, IN, 38.0) { return Some(Act::Volume); }
    if at(X, Y_LAST, HALF, 46.0) { return Some(Act::Battery); }
    for (n, a) in [Act::Snip, Act::Lock, Act::Settings, Act::Windows].into_iter().enumerate() { if at(RIGHT + n as f32 * 38.0, Y_LAST + 4.0, 36.0, 38.0) { return Some(a); } }
    None
}

impl Control {
    pub fn new(g: &Gfx, h: HWND, x: f32) -> Result<Control> {
        Ok(Control { card: Card::new(g, h, H, x)?, st: State::default(), cover: None, over: None, drag: None, vol: None, bat: None, left: None, dirty: true, since: 1.0, sheet: None, joining: None })
    }

    pub fn step(&mut self, g: &Gfx, dt: f32) -> Option<bool> {
        let moving = self.card.slide(dt)?;
        self.since += dt;
        // sliders follow the hand at 60 pictures a second; more would only heat the CPU
        if self.dirty && self.since > 0.015 {
            (self.dirty, self.since) = (false, 0.0);
            // hidden behind the open sheet it need not be drawn
            if self.sheet.as_ref().is_none_or(|s| s.closing) { self.draw(g); }
            if let Some(s) = &mut self.sheet { let _ = s.fill(g, &self.st, self.joining.as_deref()); }
        }
        let mut busy = moving || self.dirty;
        if let Some(s) = &mut self.sheet {
            busy |= s.work(g);
            busy |= s.step(dt, &self.card);
            if s.closing && s.t.x <= 0.02 { let _ = self.card.body.Children().and_then(|c| c.Remove(&s.root)); let _ = self.card.face.SetOpacity(1.0); let _ = self.card.face.SetScale(windows_numerics::Vector3 { x: 1.0, y: 1.0, z: 1.0 }); self.sheet = None; }
        }
        Some(busy)
    }

    pub fn page(&self) -> Option<Page> { self.sheet.as_ref().filter(|s| !s.closing).map(|s| s.page) }
    pub fn open(&mut self, g: &Gfx, page: Page) {
        if self.sheet.is_some() { return; }
        self.over = None;
        if let Ok(mut s) = Sheet::new(g, &self.card, page) { let _ = s.fill(g, &self.st, None); self.sheet = Some(s); }
        self.dirty = true;
    }
    pub fn close_page(&mut self) { if let Some(s) = &mut self.sheet { s.closing = true; self.dirty = true; } }
    pub fn at(&self, x: f32, y: f32) -> Option<Act> { match &self.sheet { Some(s) => s.hit(x, y), None => hit(x, y) } }
    pub fn point(&mut self, a: Option<Act>) {
        if self.over == a { return; }
        self.over = a;
        match &mut self.sheet { Some(s) => s.point(a), None => self.dirty = true }
    }
    pub fn wheel(&mut self, up: bool) { if let Some(s) = &mut self.sheet { s.to = (s.to + if up { -92.0 } else { 92.0 }).clamp(0.0, s.max()); } }

    fn draw(&self, g: &Gfx) {
        let s = &self.st;
        let _ = g.redraw(&self.card.sf, g.s, |c| {
            let tile = |x: f32, y: f32, w: f32, h: f32, hot: bool| {
                c.fill(x, y, w, h, 14.0, white(if hot { TILE + 0.06 } else { TILE }));
                c.stroke(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 13.5, 1.0, white(0.06));
            };
            // a round button that lights up while its feature is on
            let knob = |x: f32, y: f32, gl: &str, on: bool, hot: bool, k: Rgba| {
                c.fill(x, y, 32.0, 32.0, 16.0, if on { k } else { white(if hot { 0.28 } else { 0.17 }) });
                if on && hot { c.fill(x, y, 32.0, 32.0, 16.0, white(0.14)); }
                c.glyph(gl, x, y, 32.0, 32.0, 15.0, WHITE);
            };
            let label = |x: f32, y: f32, w: f32, a: &str, b: &str| {
                c.text(a, x, y, w, 18.0, 12.5, 600, Align::Left, white(0.95));
                c.text(b, x, y + 16.0, w, 16.0, 11.0, 400, Align::Left, white(0.55));
            };
            let word = |s: Option<bool>| match s { Some(true) => tr("Đang bật", "On"), Some(false) => tr("Đang tắt", "Off"), None => tr("Không có", "None") };

            tile(X, 16.0, HALF, 108.0, false);
            for (y, a, page, name, gl, on, sub) in [
                (16.0, Act::Wifi, Act::WifiPage, "Wi-Fi", "\u{E701}", s.wifi, if s.wifi == Some(true) && !s.net.is_empty() { s.net.as_str() } else { word(s.wifi) }),
                (70.0, Act::Bt, Act::BtPage, "Bluetooth", "\u{E702}", s.bt, word(s.bt))] {
                if self.over == Some(page) { c.fill(X + 46.0, y + 6.0, HALF - 52.0, 42.0, 9.0, white(0.07)); }
                knob(X + 10.0, y + 11.0, gl, on == Some(true), self.over == Some(a), BLUE);
                label(X + 52.0, y + 10.0, HALF - 60.0, name, sub);
            }
            tile(RIGHT, 16.0, HALF, 50.0, self.over == Some(Act::Dark));
            knob(RIGHT + 9.0, 25.0, "\u{E708}", s.dark, false, [0.48, 0.38, 0.95, 1.0]);
            label(RIGHT + 50.0, 24.0, HALF - 56.0, tr("Nền tối", "Dark mode"), word(Some(s.dark)));
            tile(RIGHT, 74.0, HALF, 50.0, self.over == Some(Act::Night));
            knob(RIGHT + 9.0, 83.0, "\u{E793}", false, false, BLUE);
            label(RIGHT + 50.0, 82.0, HALF - 56.0, tr("Ánh sáng đêm", "Night light"), tr("Mở cài đặt", "Open settings"));

            tile(X, Y_MEDIA, IN, 78.0, false);
            match (&self.cover, &s.song) {
                (Some(im), Some(_)) => c.round_image(im, X + 11.0, Y_MEDIA + 11.0, 56.0, 56.0, 9.0),
                _ => { c.fill(X + 11.0, Y_MEDIA + 11.0, 56.0, 56.0, 9.0, [0.98, 0.30, 0.42, if s.song.is_some() { 0.9 } else { 0.35 }]); c.glyph("\u{E8D6}", X + 11.0, Y_MEDIA + 11.0, 56.0, 56.0, 22.0, white(0.9)); }
            }
            if let Some(m) = &s.song {
                label(X + 78.0, Y_MEDIA + 22.0, IN - 78.0 - 118.0, &m.title, &m.artist);
                for (n, (a, gl)) in [(Act::Prev, "\u{E892}"), (Act::Play, if m.playing { "\u{E769}" } else { "\u{E768}" }), (Act::Next, "\u{E893}")].into_iter().enumerate() {
                    let x = W - X - 112.0 + n as f32 * 34.0;
                    if self.over == Some(a) { c.fill(x, Y_MEDIA + 22.0, 34.0, 34.0, 17.0, white(0.14)); }
                    c.glyph(gl, x, Y_MEDIA + 22.0, 34.0, 34.0, if a == Act::Play { 18.0 } else { 14.0 }, WHITE);
                }
            } else { label(X + 78.0, Y_MEDIA + 22.0, IN - 90.0, tr("Không có gì đang phát", "Nothing is playing"), tr("Mở nhạc hoặc video để điều khiển ở đây", "Play music or a video to control it here")); }

            for (y, a, name, gl, v) in [(Y_BRIGHT, Act::Bright, tr("Độ sáng", "Brightness"), "\u{E706}", s.bright), (Y_VOL, Act::Volume, tr("Âm lượng", "Volume"), match self.vol { None | Some(0) => "\u{E74F}", Some(1..=50) => "\u{E993}", _ => "\u{E995}" }, self.vol)] {
                tile(X, y, IN, 62.0, false);
                c.text(name, X + 14.0, y + 6.0, 150.0, 18.0, 12.0, 600, Align::Left, white(0.9));
                c.text(&v.map_or(tr("Không chỉnh được", "Not available").into(), |v| format!("{v}%")), W - X - 134.0, y + 6.0, 120.0, 18.0, 12.0, 500, Align::Right, white(0.6));
                let (x, w) = (X + 14.0, IN - 28.0);
                c.fill(x, y + 28.0, w, BAR, BAR / 2.0, white(if self.over == Some(a) || self.drag == Some(a) { 0.2 } else { 0.14 }));
                let f = v.unwrap_or(0) as f32 / 100.0;
                c.fill(x, y + 28.0, BAR + (w - BAR) * f, BAR, BAR / 2.0, white(if v.is_some() { 0.95 } else { 0.2 }));
                c.fill(x + (w - BAR) * f + 0.5, y + 28.5, BAR - 1.0, BAR - 1.0, BAR / 2.0 - 0.5, WHITE);
                c.stroke(x + (w - BAR) * f + 0.5, y + 28.5, BAR - 1.0, BAR - 1.0, BAR / 2.0 - 0.5, 1.0, black(0.14));
                // the knob covers the symbol when the bar is nearly empty, so there it moves with it
                c.glyph(gl, x + 1.0, y + 28.0, BAR, BAR, 13.0, [0.25, 0.25, 0.3, 1.0]);
            }

            tile(X, Y_LAST, HALF, 46.0, self.over == Some(Act::Battery));
            match self.bat {
                Some((p, on)) => {
                    let k = if on { [0.2, 0.78, 0.4, 1.0] } else if p <= 20 { [1.0, 0.42, 0.36, 1.0] } else { white(0.92) };
                    c.stroke(X + 13.5, Y_LAST + 16.5, 27.0, 13.0, 4.0, 1.3, white(0.55));
                    c.fill(X + 42.0, Y_LAST + 20.5, 2.0, 5.0, 1.0, white(0.55));
                    c.fill(X + 15.5, Y_LAST + 18.5, 23.0 * p as f32 / 100.0, 9.0, 2.2, k);
                    let sub = match (on, self.left) { (true, _) => tr("Đang cắm sạc", "Plugged in").to_string(), (_, Some(m)) => say!("Còn {} giờ {:02}", "{} h {:02} left", m / 60, m % 60), _ => tr("Đang dùng pin", "On battery").into() };
                    label(X + 54.0, Y_LAST + 6.0, HALF - 58.0, &format!("{p}%"), &sub);
                }
                None => label(X + 14.0, Y_LAST + 6.0, HALF - 20.0, tr("Nguồn điện", "Power"), tr("Máy không có pin", "No battery")),
            }
            for (n, (a, gl)) in [(Act::Snip, "\u{E722}"), (Act::Lock, "\u{E72E}"), (Act::Settings, "\u{E713}"), (Act::Windows, "\u{E712}")].into_iter().enumerate() {
                let x = RIGHT + n as f32 * 38.0;
                c.fill(x, Y_LAST + 5.0, 36.0, 36.0, 18.0, white(if self.over == Some(a) { 0.24 } else { 0.11 }));
                c.glyph(gl, x, Y_LAST + 5.0, 36.0, 36.0, 15.0, white(0.93));
            }
        });
    }
}

// ---- the sheet a tile opens into ----

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page { Wifi, Bt }

const LIST: f32 = 66.0;
const LINE: f32 = 46.0;
const VIEW: f32 = 294.0;
const FOOT: f32 = 370.0;

struct Sheet {
    page: Page, root: ContainerVisual, clip: RectangleClip, knob: SpriteVisual, head: SpriteVisual, foot: SpriteVisual, list: ContainerVisual, light: SpriteVisual,
    /// The drawn rows and what is on them; `shown` is what they are to become.
    rows: Vec<(Line, SpriteVisual)>, shown: Option<(Option<bool>, Vec<Line>, String)>, moved: bool, t: Spring, closing: bool, scroll: f32, to: f32, fresh: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Line { pub glyph: &'static str, pub name: String, pub sub: String, pub on: bool, pub locked: bool }

/// The rows of a page, or the sentence that explains why there are none.
pub fn lines(page: Page, s: &State, joining: Option<&str>) -> (Vec<Line>, String) {
    match page {
        Page::Wifi => match (&s.wifi, &s.nets) {
            (None, _) => (vec![], tr("Máy này không có Wi-Fi", "This PC has no Wi-Fi").into()),
            (Some(false), _) => (vec![], tr("Wi-Fi đang tắt", "Wi-Fi is off").into()),
            _ if s.refused => (vec![], tr("Windows chỉ cho xem mạng khi bật quyền Vị trí", "Windows shows networks only with Location on").into()),
            (_, None) => (vec![], tr("Đang tìm mạng…", "Looking for networks…").into()),
            (_, Some(v)) => (v.iter().map(|n| Line {
                glyph: ["\u{E872}", "\u{E873}", "\u{E874}", "\u{E701}"][(n.bars.clamp(1, 4) - 1) as usize], name: n.name.clone(), on: n.on, locked: n.locked,
                sub: if n.on { tr("Đã kết nối", "Connected") } else if joining == Some(&n.name) { tr("Đang kết nối…", "Connecting…") } else if !n.profile.is_empty() { tr("Đã lưu, bấm để kết nối", "Saved, click to connect") } else if n.locked { tr("Cần mật khẩu", "Needs a password") } else { tr("Mạng mở, không mật khẩu", "Open network") }.into(),
            }).collect(), if v.is_empty() { tr("Không thấy mạng nào", "No networks found").into() } else { String::new() }),
        },
        Page::Bt => match (&s.bt, &s.devs) {
            (None, _) => (vec![], tr("Máy này không có Bluetooth", "This PC has no Bluetooth").into()),
            (Some(false), _) => (vec![], tr("Bluetooth đang tắt", "Bluetooth is off").into()),
            (_, None) => (vec![], tr("Đang tìm thiết bị…", "Looking for devices…").into()),
            (_, Some(v)) => (v.iter().map(|d| Line {
                glyph: match d.kind { 1 => "\u{E7F6}", 2 => "\u{E8EA}", 3 => "\u{E962}", 4 => "\u{E7F8}", _ => "\u{E702}" }, name: d.name.clone(), on: d.on, locked: false,
                sub: if d.on { tr("Đã kết nối", "Connected") } else { tr("Đã ghép đôi", "Paired") }.into(),
            }).collect(), if v.is_empty() { tr("Chưa ghép đôi thiết bị nào", "No paired devices").into() } else { String::new() }),
        },
    }
}

/// The tile a sheet grows from: x, y, w, h.
fn tile_of(p: Page) -> (f32, f32, f32, f32) { (X, if p == Page::Wifi { 16.0 } else { 70.0 }, HALF, 54.0) }

fn row(g: &Gfx, n: &Line) -> Result<SpriteVisual> {
    if n.glyph.is_empty() { return g.sprite(W, 60.0, |c| c.text(&n.name, X, 10.0, IN, 40.0, 12.5, 500, Align::Center, white(0.6))); }
    g.sprite(W, LINE, |c| {
        c.fill(X, 7.0, 32.0, 32.0, 16.0, if n.on { BLUE } else { white(0.1) });
        c.glyph(n.glyph, X, 7.0, 32.0, 32.0, 14.0, white(0.95));
        c.text(&n.name, X + 44.0, 5.0, IN - 80.0, 20.0, 13.0, if n.on { 700 } else { 500 }, Align::Left, white(0.96));
        c.text(&n.sub, X + 44.0, 23.0, IN - 80.0, 16.0, 11.0, 400, Align::Left, if n.on { [0.5, 0.75, 1.0, 1.0] } else { white(0.5) });
        if n.on { c.glyph("\u{E73E}", W - X - 26.0, 7.0, 22.0, 32.0, 13.0, [0.5, 0.75, 1.0, 1.0]); }
        else if n.locked { c.glyph("\u{E72E}", W - X - 26.0, 7.0, 22.0, 32.0, 11.0, white(0.45)); }
    })
}

impl Sheet {
    fn new(g: &Gfx, card: &Card, page: Page) -> Result<Sheet> {
        let c = &g.comp;
        let (root, list) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        root.SetSize(v2(W, H))?;
        root.SetOffset(v3(M, M))?;
        let (x, y, w, h) = tile_of(page);
        let r = v2(14.0, 14.0);
        let clip = c.CreateRectangleClipWithSidesAndRadius(x, y, x + w, y + h, r, r, r, r)?;
        root.SetClip(&clip)?;
        let back = g.sprite(W, H, |c| c.fill(0.0, 0.0, W, H, 0.0, white(TILE)))?;
        let (knob, head, light) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, g.sprite(W - 16.0, LINE - 2.0, |c| c.fill(0.0, 0.0, W - 16.0, LINE - 2.0, 11.0, white(0.09)))?);
        let foot = g.sprite(IN, 36.0, |c| {
            c.fill(0.0, 0.0, IN, 36.0, 12.0, white(0.11));
            c.text(if page == Page::Wifi { tr("Cài đặt Wi-Fi", "Wi-Fi settings") } else { tr("Thêm thiết bị, cài đặt Bluetooth", "Add a device, Bluetooth settings") }, 0.0, 0.0, IN, 35.0, 12.5, 600, Align::Center, white(0.95));
        })?;
        foot.SetOffset(v3(X, FOOT))?;
        list.SetSize(v2(W, VIEW))?;
        list.SetOffset(v3(0.0, LIST))?;
        list.SetClip(&c.CreateInsetClip()?)?;
        light.SetOpacity(0.0)?;
        list.Children()?.InsertAtTop(&light)?;
        for v in [&back, &head, &foot] { root.Children()?.InsertAtTop(v)?; }
        root.Children()?.InsertAtTop(&list)?;
        root.Children()?.InsertAtTop(&knob)?;
        card.body.Children()?.InsertAtTop(&root)?;
        Ok(Sheet { page, root, clip, knob, head, foot, list, light, rows: vec![], shown: None, moved: true, t: Spring::new(0.0, 21.0, 0.84), closing: false, scroll: 0.0, to: 0.0, fresh: 0.0 })
    }

    fn max(&self) -> f32 { (self.shown.as_ref().map_or(0, |s| s.1.len()) as f32 * LINE - VIEW).max(0.0) }

    /// Draws what changed since the last time; the movement itself needs no drawing at all.
    fn fill(&mut self, g: &Gfx, s: &State, joining: Option<&str>) -> Result<()> {
        let on = if self.page == Page::Wifi { s.wifi } else { s.bt };
        let (l, why) = lines(self.page, s, joining);
        let was = self.shown.take();
        if was.as_ref().is_none_or(|w| w.0 != on) {
            g.paint(&self.knob, 32.0, 32.0, 1.2, |c| {
                c.fill(0.0, 0.0, 32.0, 32.0, 16.0, if on == Some(true) { BLUE } else { white(0.17) });
                c.glyph(if self.page == Page::Wifi { "\u{E701}" } else { "\u{E702}" }, 0.0, 0.0, 32.0, 32.0, 15.0, WHITE);
            })?;
            g.paint(&self.head, W, 60.0, 1.0, |c| {
                c.glyph("\u{E76B}", 10.0, 14.0, 30.0, 32.0, 13.0, white(0.9));
                c.text(if self.page == Page::Wifi { "Wi-Fi" } else { "Bluetooth" }, 88.0, 13.0, 150.0, 34.0, 17.0, 700, Align::Left, WHITE);
                if let Some(on) = on {
                    c.fill(W - X - 46.0, 17.0, 46.0, 26.0, 13.0, if on { BLUE } else { white(0.2) });
                    c.fill(W - X - if on { 23.0 } else { 43.0 }, 20.0, 20.0, 20.0, 10.0, WHITE);
                }
                c.fill(X, 59.0, IN, 1.0, 0.0, white(0.09));
            })?;
        }
        if was.as_ref().is_none_or(|w| w.1 != l || w.2 != why) {
            let first = was.as_ref().is_none_or(|w| w.1.is_empty() || l.is_empty());
            if first { for r in self.rows.drain(..) { self.list.Children()?.Remove(&r.1)?; } }
            if first { self.fresh = 0.0; }
        }
        self.shown = Some((on, l, why));
        self.to = self.to.min(self.max());
        Ok(())
    }

    /// Draws two rows at most: a whole list at once would hold up the movement. True while there is more to do.
    fn work(&mut self, g: &Gfx) -> bool {
        let Some((_, l, why)) = &self.shown else { return false };
        let word = [Line { glyph: "", name: why.clone(), sub: String::new(), on: false, locked: false }];
        let want = if l.is_empty() { &word[..] } else { &l[..] };
        // touching the visuals, even just asking for them, wakes the message loop again: without this it would never sleep
        if self.rows.len() == want.len() && self.rows.iter().zip(want).all(|(r, w)| r.0 == *w) { return false; }
        let Ok(all) = self.list.Children() else { return false };
        while self.rows.len() > want.len() { if let Some(r) = self.rows.pop() { let _ = all.Remove(&r.1); } }
        let mut n = 0;
        for (i, w) in want.iter().enumerate() {
            if self.rows.get(i).is_some_and(|r| r.0 == *w) { continue; }
            if n == 2 { return true; }
            n += 1;
            self.moved = true;
            let Ok(v) = row(g, w) else { return false };
            let _ = v.SetOpacity(0.0);
            let _ = all.InsertAtTop(&v);
            if i < self.rows.len() { let _ = all.Remove(&self.rows[i].1); self.rows[i] = (w.clone(), v); } else { self.rows.push((w.clone(), v)); }
        }
        n > 0
    }

    fn step(&mut self, dt: f32, card: &Card) -> bool {
        let mut moving = self.t.step(!self.closing as u8 as f32, dt) | std::mem::take(&mut self.moved);
        if self.fresh < 1.0 { self.fresh = (self.fresh + dt / 0.42).min(1.0); moving = true; }
        if self.scroll != self.to { self.scroll = self.to + (self.scroll - self.to) * (-20.0 * dt).exp(); if (self.scroll - self.to).abs() < 0.2 { self.scroll = self.to; } moving = true; }
        if !moving { return false; }
        let p = self.t.x;
        let mix = |a: f32, b: f32| a + (b - a) * p;
        let (x, y, w, h) = tile_of(self.page);
        let _ = self.place(p, [mix(x, 0.0), mix(y, 0.0), mix(x + w, W), mix(y + h, H)], mix(14.0, 18.0), (mix(x + 10.0, 46.0), mix(y + 11.0, 14.0)));
        // the other tiles step back
        let _ = card.face.SetOpacity((1.0 - p * 2.2).clamp(0.0, 1.0));
        let k = 1.0 - 0.05 * p.clamp(0.0, 1.0);
        let _ = card.face.SetCenterPoint(v3(W / 2.0, H / 2.0));
        let _ = card.face.SetScale(windows_numerics::Vector3 { x: k, y: k, z: 1.0 });
        moving
    }

    fn place(&self, p: f32, r: [f32; 4], round: f32, knob: (f32, f32)) -> Result<()> {
        self.clip.SetLeft(r[0])?; self.clip.SetTop(r[1])?; self.clip.SetRight(r[2])?; self.clip.SetBottom(r[3])?;
        let q = v2(round, round);
        self.clip.SetTopLeftRadius(q)?; self.clip.SetTopRightRadius(q)?; self.clip.SetBottomLeftRadius(q)?; self.clip.SetBottomRightRadius(q)?;
        self.knob.SetOffset(v3(knob.0, knob.1))?;
        let late = ((p - 0.35) / 0.65).clamp(0.0, 1.0);
        self.head.SetOpacity(late)?;
        self.head.SetOffset(v3(-14.0 * (1.0 - p), 0.0))?;
        self.foot.SetOpacity(late)?;
        self.foot.SetOffset(v3(X, FOOT + 30.0 * (1.0 - p)))?;
        for (n, (_, v)) in self.rows.iter().enumerate() {
            // one after the other, the way cards are dealt
            let q = ((self.fresh * 1.6 - n.min(6) as f32 * 0.1).clamp(0.0, 1.0) - 1.0).powi(3) + 1.0;
            v.SetOpacity(q * late)?;
            v.SetOffset(v3(0.0, n as f32 * LINE - self.scroll + 26.0 * (1.0 - q)))?;
        }
        Ok(())
    }

    fn hit(&self, x: f32, y: f32) -> Option<Act> {
        let (x, y) = (x - M, y - M);
        if self.closing || !(0.0..W).contains(&x) { return None; }
        if (4.0..58.0).contains(&y) { return Some(if x > W - X - 60.0 { Act::Flip } else { Act::Back }); }
        if (LIST..LIST + VIEW).contains(&y) { let n = ((y - LIST + self.scroll) / LINE) as usize; return (n < self.shown.as_ref().map_or(0, |s| s.1.len())).then_some(Act::Row(n)); }
        ((FOOT..FOOT + 36.0).contains(&y) && (X..W - X).contains(&x)).then_some(Act::Foot)
    }
    fn point(&self, a: Option<Act>) {
        if let Some(Act::Row(n)) = a { let _ = self.light.SetOffset(v3(8.0, n as f32 * LINE - self.scroll + 1.0)); }
        let _ = self.light.SetOpacity(matches!(a, Some(Act::Row(_))) as u8 as f32);
        let _ = self.foot.SetOpacity(if a == Some(Act::Foot) { 0.75 } else { 1.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_empty_list_says_why() {
        let mut s = State { wifi: Some(false), bt: Some(true), ..Default::default() };
        assert_eq!(lines(Page::Wifi, &s, None).1, "Wi-Fi đang tắt");
        s.wifi = Some(true);
        assert_eq!(lines(Page::Wifi, &s, None).1, "Đang tìm mạng…");
        s.nets = Some(vec![Net { name: "Nhà".into(), bars: 3, locked: true, on: false, profile: "Nhà".into() }]);
        assert_eq!(lines(Page::Wifi, &s, Some("Nhà")).0[0].sub, "Đang kết nối…");
        assert_eq!(lines(Page::Wifi, &s, None).0[0].sub, "Đã lưu, bấm để kết nối");
        s.devs = Some(vec![]);
        assert_eq!(lines(Page::Bt, &s, None).1, "Chưa ghép đôi thiết bị nào");
    }
    #[test]
    fn buttons_are_where_they_are_drawn() {
        let at = |x: f32, y: f32| hit(x + M, y + M);
        assert_eq!((at(40.0, 40.0), at(120.0, 40.0)), (Some(Act::Wifi), Some(Act::WifiPage)));
        assert_eq!((at(40.0, 95.0), at(200.0, 40.0), at(200.0, 100.0)), (Some(Act::Bt), Some(Act::Dark), Some(Act::Night)));
        assert_eq!((at(228.0, 170.0), at(262.0, 170.0), at(296.0, 170.0)), (Some(Act::Prev), Some(Act::Play), Some(Act::Next)));
        assert_eq!((at(100.0, 258.0), at(100.0, 328.0)), (Some(Act::Bright), Some(Act::Volume)));
        assert_eq!((at(190.0, 380.0), at(310.0, 380.0)), (Some(Act::Snip), Some(Act::Windows)));
        assert_eq!(at(5.0, 5.0), None);
    }
    #[test]
    fn slider_reaches_both_ends() {
        assert_eq!((level(0.0), level(W + M), level(M + W / 2.0)), (0, 100, 50));
    }
}
