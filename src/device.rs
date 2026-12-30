//! Radios, brightness, dark mode and the playing song. Some of these calls take long, so a worker makes them.
use crate::{control::{Song, State}, gfx::Image, net, sys::{self, pw, wide}};
use windows::{
    core::*, Devices::Radios::*, Media::Control::*,
    Win32::{
        Devices::Display::*, Foundation::*, Graphics::Imaging::*, Storage::FileSystem::*,
        System::{Com::*, IO::DeviceIoControl, Registry::*, WinRT::CreateStreamOverRandomAccessStream}, UI::WindowsAndMessaging::*,
    },
};

#[derive(Clone, PartialEq, Debug)]
pub enum Ask { Nets { look: bool }, Join(String), Devices, Read, Wifi(bool), Bt(bool), Bright(u8), Dark(bool), Prev, Play, Next }

fn radio(k: RadioKind) -> Option<Radio> { Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind() == Ok(k)) }
fn radio_on(k: RadioKind) -> Option<bool> { Some(radio(k)?.State().ok()? == RadioState::On) }
fn set_radio(k: RadioKind, on: bool) -> Option<()> {
    if Radio::RequestAccessAsync().ok()?.join().ok()? != RadioAccessStatus::Allowed { return None; }
    radio(k)?.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).ok()?.join().ok()?;
    Some(())
}

/// The built-in screen; an external monitor has no such device.
fn lcd<T>(f: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let h = CreateFileW(w!(r"\\.\LCD"), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let r = f(h);
        let _ = CloseHandle(h);
        r
    }
}
pub fn brightness() -> Option<u8> {
    lcd(|h| unsafe {
        let (mut b, mut n) = ([0u8; 3], 0u32);
        DeviceIoControl(h, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS, None, 0, Some(b.as_mut_ptr() as _), 3, Some(&mut n), None).ok()?;
        // policy 1: on mains, 2: on battery, 3: both
        (n == 3).then_some(if b[0] == 2 { b[2] } else { b[1] }.min(100))
    })
}
pub fn set_brightness(v: u8) -> bool {
    lcd(|h| unsafe { let b = [3u8, v, v]; DeviceIoControl(h, IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS, Some(b.as_ptr() as _), 3, None, 0, None, None).ok() }).is_some()
}

const THEME: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
pub fn dark() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    unsafe { let _ = RegGetValueW(HKEY_CURRENT_USER, THEME, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)); }
    v == 0
}
fn set_dark(on: bool) {
    let v = !on as u32;
    let t = wide("ImmersiveColorSet");
    unsafe {
        for n in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, THEME, n, REG_DWORD.0, Some(&v as *const _ as _), 4); }
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(pw(&t).0 as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}

fn session() -> Option<GlobalSystemMediaTransportControlsSession> { GlobalSystemMediaTransportControlsSessionManager::RequestAsync().ok()?.join().ok()?.GetCurrentSession().ok() }

pub fn playing(s: &GlobalSystemMediaTransportControlsSession) -> bool { s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing) }

/// The song, and its cover if the song is another one than `was`.
pub fn song(from: Option<GlobalSystemMediaTransportControlsSession>, was: &Option<Song>) -> (Option<Song>, Option<Option<Image>>) {
    let get = || {
        let s = from?;
        let p = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let playing = playing(&s);
        let n = Song { title: p.Title().ok()?.to_string_lossy(), artist: p.Artist().unwrap_or_default().to_string_lossy(), playing };
        if n.title.is_empty() { return None; }
        let same = was.as_ref().is_some_and(|w| w.title == n.title && w.artist == n.artist);
        Some((n, if same { None } else { Some(cover(&p)) }))
    };
    get().map_or((None, Some(None)), |(s, c)| (Some(s), c))
}

fn cover(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Option<Image> {
    unsafe {
        let s = p.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
        let s: IStream = CreateStreamOverRandomAccessStream(&s).ok()?;
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let i = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        i.GetSize(&mut w, &mut h).ok()?;
        // the square in the middle, small: it is shown at 56 points
        let q = w.min(h);
        if q == 0 { return None; }
        let c = f.CreateBitmapClipper().ok()?;
        c.Initialize(&i, &WICRect { X: ((w - q) / 2) as i32, Y: ((h - q) / 2) as i32, Width: q as i32, Height: q as i32 }).ok()?;
        const N: u32 = 112;
        let z = f.CreateBitmapScaler().ok()?;
        z.Initialize(&c, N, N, WICBitmapInterpolationModeFant).ok()?;
        let v = f.CreateFormatConverter().ok()?;
        v.Initialize(&z, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        let mut px = vec![0u8; (N * N * 4) as usize];
        v.CopyPixels(std::ptr::null(), N * 4, &mut px).ok()?;
        Some(Image { w: N, h: N, px })
    }
}

/// Does what is asked, then reports how things stand. `was` is the last song known.
pub fn run(a: Ask, was: &Option<Song>) -> (State, Option<Option<Image>>) {
    let (mut nets, mut refused, mut devs) = (None, false, None);
    match a {
        Ask::Read => {}
        Ask::Nets { look } => { if look { net::scan(); } nets = net::networks(); refused = nets.is_none(); }
        Ask::Join(p) => { net::join(&p); }
        Ask::Devices => devs = Some(net::devices()),
        Ask::Wifi(on) => { set_radio(RadioKind::WiFi, on); }
        Ask::Bt(on) => { set_radio(RadioKind::Bluetooth, on); }
        Ask::Bright(v) => { set_brightness(v); }
        Ask::Dark(on) => set_dark(on),
        Ask::Prev | Ask::Play | Ask::Next => if let Some(s) = session() {
            let _ = match a { Ask::Prev => s.TrySkipPreviousAsync(), Ask::Next => s.TrySkipNextAsync(), _ => s.TryTogglePlayPauseAsync() }.and_then(|o| o.join());
            // the player needs a moment before it reports the change
            std::thread::sleep(std::time::Duration::from_millis(250));
        },
    }
    let (song, cover) = song(session(), was);
    let name = sys::wifi().unwrap_or_default();
    (State { wifi: radio_on(RadioKind::WiFi), bt: radio_on(RadioKind::Bluetooth), net: name, bright: brightness(), dark: dark(), song, nets, refused, devs }, cover)
}
