#![forbid(unsafe_code)]

use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/vaelis.ico");
    println!("cargo:rerun-if-changed=assets/vaelis.rc");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = match env::var_os("CARGO_MANIFEST_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => return,
    };
    let out_dir = match env::var_os("OUT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => return,
    };
    let rc_file = manifest_dir.join("assets").join("vaelis.rc");
    let ico_file = manifest_dir.join("assets").join("vaelis.ico");
    if !rc_file.is_file() || !ico_file.is_file() {
        return;
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let obj = out_dir.join("vaelis-icon.o");
        let status = Command::new("windres")
            .arg("-I")
            .arg(manifest_dir.join("assets"))
            .arg(&rc_file)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&obj)
            .status();
        if matches!(status, Ok(s) if s.success()) && obj.is_file() {
            println!("cargo:rustc-link-arg-bin=vaelis-ui={}", obj.display());
        }
    } else if target_env == "msvc" {
        let res = out_dir.join("vaelis-icon.res");
        let status = Command::new("rc.exe")
            .arg("/nologo")
            .arg("/I")
            .arg(manifest_dir.join("assets"))
            .arg("/fo")
            .arg(&res)
            .arg(&rc_file)
            .status();
        if matches!(status, Ok(s) if s.success()) && res.is_file() {
            println!("cargo:rustc-link-arg-bin=vaelis-ui={}", res.display());
        }
    }
}
