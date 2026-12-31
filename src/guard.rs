//! Apps for money and security: banks, wallets, trading, antivirus, VPNs, password managers, authenticators.
//! Lumen neither closes nor trims them, keeps no picture of their windows and nothing copied from them, and their names go to no AI.
//! Most are known by name, right here on the PC. The person can add or free any app from its menu in the dock.
use crate::sys::{self, App};
use std::{collections::HashMap, sync::RwLock};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetWindowDisplayAffinity};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What { Money, Shield }
use What::*;

/// Whole words only: they are short, or part of others.
const WORDS: &[(What, &[&str])] = &[
    (Money, &["wallet", "paypal", "momo", "vnpay", "acb", "vcb", "bidv", "vib", "shb", "ocb", "msb", "scb", "tcbs", "dnse", "vndirect", "iboard", "exness", "mt4", "mt5", "okx", "bybit", "misa", "htkk", "etax"]),
    (Shield, &["vpn", "warp", "otp", "2fa", "totp", "eset", "ekrn", "avg", "avp", "bkav", "cmc", "norton", "mcafee", "okta", "duo", "authy", "winauth", "vneid", "tor", "security", "firewall", "antivirus", "defender", "sechealthui"]),
];
/// Anywhere in the name.
const PARTS: &[(What, &[&str])] = &[
    (Money, &["bank", "ngan hang", "chung khoan", "zalopay", "shopeepay", "viettelmoney", "viettel money", "smartone", "tradingview", "metatrader", "binance", "coinbase", "metamask", "trezor", "ledger live", "electrum", "quicken", "quickbooks"]),
    (Shield, &["bao mat", "kaspersky", "bitdefender", "avast", "malwarebytes", "windowsdefender", "nordvpn", "protonvpn", "openvpn", "expressvpn", "surfshark", "wireguard", "tailscale", "zerotier", "nordpass", "protonpass", "1password", "bitwarden", "keepass",
        "lastpass", "dashlane", "enpass", "roboform", "authenticator", "yubikey", "veracrypt", "password"]),
];
/// In the title of a browser window. Only names that hardly mean anything else: a film about a bank is still a film.
const TITLES: &[&str] = &["vietcombank", "techcombank", "vietinbank", "agribank", "sacombank", "vpbank", "tpbank", "mbbank", "bidv", "hdbank", "eximbank", "seabank", "internet banking", "ebanking", "e-banking", "ibanking", "digibank", "ngan hang so",
    "paypal", "vnpay", "zalopay", "binance", "coinbase", "bitwarden", "1password", "lastpass", "password manager", "trinh quan ly mat khau"];

/// What the person or the AI said, by the key of the app; it counts more than the name.
static SAID: RwLock<Option<HashMap<String, bool>>> = RwLock::new(None);
pub fn teach(l: HashMap<String, bool>) { *SAID.write().unwrap() = Some(l); }
fn said(key: &str) -> Option<bool> { SAID.read().unwrap().as_ref()?.get(&key.to_lowercase()).copied() }

/// Judged by the name alone.
pub fn named(what: &str) -> Option<What> {
    let t = sys::fold(what);
    let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).collect();
    WORDS.iter().find(|x| x.1.iter().any(|n| w.contains(n))).or_else(|| PARTS.iter().find(|x| x.1.iter().any(|n| t.contains(n)))).map(|x| x.0)
}
fn what(a: &App) -> Option<What> { named(&a.name).or_else(|| named(&a.key)) }
pub fn is(a: &App) -> bool { said(&a.key).unwrap_or_else(|| what(a).is_some()) }
/// `file` is the name of a program, such as bitwarden.exe.
pub fn program(file: &str) -> bool { said(&format!("exe:{file}")).unwrap_or_else(|| named(file).is_some()) }
fn titled(t: &str) -> bool { let t = sys::fold(t); TITLES.iter().any(|n| t.contains(n)) }

/// Nothing of this window may be kept or sent. A window that forbids being filmed says so itself.
pub fn window(h: HWND) -> bool { shown(h) || sys::app_of(h).is_some_and(|a| is(&a)) }
/// The quick part of it: what the window itself and the name of its program tell.
pub fn shown(h: HWND) -> bool {
    let mut a = 0;
    if unsafe { GetWindowDisplayAffinity(h, &mut a) }.is_ok() && a != 0 { return true; }
    owner(h) || titled(&sys::title_of(h))
}
/// The program a window belongs to; for whatever put something on the clipboard.
pub fn owner(h: HWND) -> bool { !h.is_invalid() && sys::proc_path(sys::pid_of(h)).is_some_and(|p| program(&sys::file_name(&p))) }

/// The protected apps that a question asks for. They are found here, as the AI does not know of them.
pub fn wanted(q: &str, apps: &[App]) -> Vec<String> {
    let q = sys::fold(q);
    let has = |l: &[&str]| l.iter().any(|w| q.contains(w));
    let money = has(&["ngan hang", "bank", "chuyen khoan", "chuyen tien", "thanh toan", "chung khoan", "co phieu", "vi dien tu", "wallet", "payment", "transfer money", "stocks", "trading", "crypto"]);
    let shield = has(&["vpn", "virus", "bao mat", "mat khau", "xac thuc", "password", "security", "authenticat", "2fa", "otp"]);
    if !money && !shield { return vec![]; }
    apps.iter().filter(|a| is(a) && what(a).is_none_or(|w| if w == Money { money } else { shield })).map(|a| a.key.clone()).take(6).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(n: &str, k: &str) -> App { App { name: n.into(), launch: k.into(), key: k.into() } }
    #[test]
    fn money_and_security_are_recognised() {
        for n in ["Vietcombank", "VCB Digibank", "MoMo", "Ví ZaloPay", "ACB ONE", "Chứng khoán SSI", "MetaTrader 5", "Binance"] { assert_eq!(named(n), Some(Money), "{n}"); } // vi
        for n in ["Windows Security", "NordVPN", "Surfshark", "KeePassXC.exe", "Bitwarden", "Microsoft Authenticator", "ESET Security", "Cloudflare WARP"] { assert_eq!(named(n), Some(Shield), "{n}"); }
        for n in ["Zalo", "Google Chrome", "Reset Tool", "Lunar Client", "Visual Studio Code", "Spotify", "Editor", "Claude", "Memory", "Phone Link", "Snipping Tool", "Roblox"] { assert_eq!(named(n), None, "{n}"); }
    }
    #[test]
    fn titles_are_judged_strictly() {
        assert!(titled("VCB Digibank - Google Chrome") && titled("Techcombank | Đăng nhập")); // vi
        assert!(!titled("Money Heist: the bank robbery - YouTube") && !titled("How a VPN works"));
    }
    #[test]
    fn they_are_neither_closed_nor_trimmed_nor_mixed_with_others() {
        use crate::{ai::Groups, ram, sense};
        let (bank, chat) = (app("Vietcombank", "app:g1"), app("Zalo", "exe:g3.exe"));
        assert!(!sense::may_close(&bank, &[]) && sense::may_close(&chat, &[]));
        assert_eq!(sense::Kinds::default().of(&bank, ""), Some(sense::Kind::Safe));
        assert!(!ram::may_trim("bitwarden.exe", 1 << 30, 0, "", None, false) && ram::may_trim("zalo.exe", 1 << 30, 0, "", None, false));
        let mut g = Groups { names: vec!["Chat".into()], ..Default::default() };
        g.of = [(bank.key.clone(), 0), (chat.key.clone(), 0)].into();
        let g = g.shield(&[bank, chat]);
        assert_eq!((g.names.len(), g.of["app:g1"], g.of["exe:g3.exe"]), (2, 1, 0));
    }
    #[test]
    fn questions_find_them_on_the_pc() {
        let l = [app("Vietcombank", "app:g1"), app("NordVPN", "exe:nordvpn.exe"), app("Zalo", "exe:g3.exe")];
        assert_eq!(wanted("mở app ngân hàng", &l), ["app:g1"]); // vi
        assert_eq!(wanted("turn on the VPN", &l), ["exe:nordvpn.exe"]);
        assert!(wanted("nghe nhạc", &l).is_empty()); // vi
    }
}
