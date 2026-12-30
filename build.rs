use std::{env, path::Path, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets");
    let out = format!("{}/res.o", env::var("OUT_DIR").unwrap());
    if !Path::new("assets/lumen.ico").exists() { return; }
    let ok = Command::new("windres").args(["assets/lumen.rc", "-O", "coff", "-o", &out]).status();
    if ok.map(|s| s.success()).unwrap_or(false) { println!("cargo:rustc-link-arg-bins={out}"); }
    else { println!("cargo:warning=windres failed: no icon or manifest"); }
}
