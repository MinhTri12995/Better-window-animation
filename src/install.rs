//! `--install` copies this program to the user's programs; `--uninstall` takes everything back out.
use crate::{lang::tr, say};
use crate::{config, quit_running, sys};
use std::{fs, os::windows::process::CommandExt, path::PathBuf, process::Command};
use windows::{core::*, Win32::{System::Registry::*, UI::WindowsAndMessaging::*}};

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Lumen");

fn home() -> PathBuf { PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\Lumen") }
fn link() -> PathBuf { PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs\Lumen.lnk") }

/// Also "Lumen-Setup (1).exe", as a browser names a second download.
pub fn is_setup(exe: &std::path::Path) -> bool { exe.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("lumen-setup")) }

pub fn install() {
    quit_running();
    let to = home().join("lumen.exe");
    let done = std::env::current_exe().and_then(|me| {
        fs::create_dir_all(home())?;
        // the watcher of the old copy may need a moment to let go of the file
        for _ in 0..20 { if me == to || fs::copy(&me, &to).is_ok() { return Ok(()); } std::thread::sleep(std::time::Duration::from_millis(150)); }
        fs::copy(&me, &to).map(|_| ())
    });
    if let Err(e) = done {
        unsafe { MessageBoxW(None, sys::pw(&sys::wide(&say!("Không cài được Lumen: {e}", "Could not install Lumen: {e}"))), w!("Lumen"), MB_ICONERROR); }
        std::process::exit(1);
    }
    let exe = to.to_string_lossy().to_string();
    let _ = sys::shortcut(&link(), &exe);
    for (n, v) in [(w!("DisplayName"), "Lumen".to_string()), (w!("DisplayVersion"), env!("CARGO_PKG_VERSION").into()), (w!("Publisher"), "Lumen".into()),
        (w!("DisplayIcon"), exe.clone()), (w!("InstallLocation"), home().to_string_lossy().to_string()), (w!("UninstallString"), format!("\"{exe}\" --uninstall"))] { sys::reg_str(KEY, n, &v); }
    sys::reg_str(w!(r"Software\Microsoft\Windows\CurrentVersion\Run"), w!("Lumen"), &format!("\"{exe}\""));
    // through Explorer, so that it does not end together with the terminal it was installed from
    let _ = Command::new("explorer.exe").arg(&exe).spawn();
}

pub fn uninstall(quiet: bool) {
    if !quiet && unsafe { MessageBoxW(None, sys::pw(&sys::wide(tr("Gỡ Lumen khỏi máy này?", "Remove Lumen from this PC?"))), w!("Lumen"), MB_OKCANCEL | MB_ICONQUESTION) } != IDOK { return; }
    quit_running();
    sys::set_autostart(false);
    unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, KEY); }
    let _ = fs::remove_file(link());
    let _ = fs::remove_dir_all(config::dir());
    // the program cannot delete itself while it runs
    let h = home();
    let _ = Command::new("cmd").raw_arg(format!("/C ping -n 4 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"", h.join("lumen.exe").display(), h.display())).creation_flags(0x0800_0000).spawn();
}

#[cfg(test)]
mod tests {
    #[test]
    fn knows_the_download_by_its_name() {
        let is = |p: &str| super::is_setup(std::path::Path::new(p));
        assert!(is(r"C:\d\Lumen-Setup.exe") && is(r"C:\d\lumen-setup (1).exe"));
        assert!(!is(r"C:\d\lumen.exe") && !is(r"C:\Lumen-Setup\lumen.exe"));
    }
}
