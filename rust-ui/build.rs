#![forbid(unsafe_code)]

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=assets/vaelis.ico");
    println!("cargo:rerun-if-changed=assets/vaelis.rc");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let assets_dir = manifest_dir.join("assets");
    let rc_file = assets_dir.join("vaelis.rc");
    let ico_file = assets_dir.join("vaelis.ico");
    assert!(
        rc_file.is_file(),
        "missing Windows resource script: {}",
        rc_file.display()
    );
    assert!(
        ico_file.is_file(),
        "missing Windows icon: {}",
        ico_file.display()
    );

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let obj = out_dir.join("vaelis-icon.o");
        let status = Command::new("windres")
            .arg("-I")
            .arg(&assets_dir)
            .arg(&rc_file)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&obj)
            .status()
            .expect("failed to execute windres for Windows icon resource");
        assert!(
            status.success() && obj.is_file(),
            "windres failed to compile vaelis.rc"
        );
        println!("cargo:rustc-link-arg-bin=vaelis-ui={}", obj.display());
    } else if target_env == "msvc" {
        let res = out_dir.join("vaelis-icon.res");
        let compiled = find_rc_exe()
            .and_then(|rc_exe| {
                let status = Command::new(&rc_exe)
                    .arg("/nologo")
                    .arg("/I")
                    .arg(&assets_dir)
                    .arg("/fo")
                    .arg(&res)
                    .arg(&rc_file)
                    .status()
                    .ok()?;
                (status.success() && res.is_file()).then_some(())
            })
            .is_some();

        if !compiled {
            // Pure-Rust fallback so MSVC builds always embed vaelis.ico even
            // when Windows SDK rc.exe is not on PATH or installed separately.
            let ico_bytes = fs::read(&ico_file).expect("failed to read assets/vaelis.ico");
            let res_bytes = build_win32_icon_res(&ico_bytes);
            fs::write(&res, res_bytes).expect("failed to write vaelis-icon.res");
        }
        assert!(res.is_file(), "failed to generate Windows icon resource");
        println!("cargo:rustc-link-arg-bin=vaelis-ui={}", res.display());
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    let probe = |exe: &Path| {
        Command::new(exe)
            .arg("/?")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok()
    };

    if probe(Path::new("rc.exe")) {
        return Some(PathBuf::from("rc.exe"));
    }

    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x64",
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    };

    let mut roots = Vec::new();
    if let Some(sdk) = env::var_os("WindowsSdkDir") {
        roots.push(PathBuf::from(sdk).join("bin"));
    }
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(pf) = env::var_os(env_key) {
            roots.push(
                PathBuf::from(pf)
                    .join("Windows Kits")
                    .join("10")
                    .join("bin"),
            );
        }
    }

    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        // Sort descending so the newest Windows 10/11 SDK is picked first.
        versions.sort();
        versions.reverse();
        for ver in versions {
            let candidate = ver.join(arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let direct = root.join(arch).join("rc.exe");
        if direct.is_file() {
            return Some(direct);
        }
    }

    None
}

/// Encodes a standard Win32 `.res` file containing `RT_ICON` entries (IDs 1..=N)
/// and one `RT_GROUP_ICON` entry (ID 1) directly from an `.ico` file.
fn build_win32_icon_res(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6, "invalid ICO header");
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let kind = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    assert!(
        reserved == 0 && kind == 1 && count > 0,
        "unsupported ICO format"
    );
    let dir_end = 6 + usize::from(count) * 16;
    assert!(ico.len() >= dir_end, "truncated ICO directory");

    let mut out = Vec::with_capacity(ico.len() + 512);
    // 32-byte Win32 .res sentinel header
    out.extend_from_slice(&0u32.to_le_bytes()); // DataSize
    out.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    out.extend_from_slice(&[0xFF, 0xFF, 0x00, 0x00]); // TYPE = 0
    out.extend_from_slice(&[0xFF, 0xFF, 0x00, 0x00]); // NAME = 0
    out.extend_from_slice(&[0u8; 16]);

    let mut group = Vec::with_capacity(6 + usize::from(count) * 14);
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&count.to_le_bytes());

    for i in 0..usize::from(count) {
        let entry = &ico[6 + i * 16..6 + (i + 1) * 16];
        let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        let end = offset.checked_add(size).expect("ICO entry overflow");
        assert!(end <= ico.len(), "ICO image slice out of bounds");

        let icon_id = u16::try_from(i + 1).expect("too many ICO frames");
        push_res_entry(&mut out, 3 /* RT_ICON */, icon_id, &ico[offset..end]);

        group.extend_from_slice(&entry[0..12]);
        group.extend_from_slice(&icon_id.to_le_bytes());
    }

    push_res_entry(&mut out, 14 /* RT_GROUP_ICON */, 1, &group);
    out
}

fn push_res_entry(out: &mut Vec<u8>, res_type: u16, res_id: u16, data: &[u8]) {
    let data_size = u32::try_from(data.len()).expect("resource too large");
    out.extend_from_slice(&data_size.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize (numeric TYPE + numeric NAME)
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_type.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&res_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&0x1030u16.to_le_bytes()); // MOVEABLE | PURE | DISCARDABLE
    out.extend_from_slice(&0x0409u16.to_le_bytes()); // LanguageId (en-US)
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(data);
    let pad = (4 - (out.len() & 3)) & 3;
    out.resize(out.len() + pad, 0);
}
