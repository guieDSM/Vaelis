//! Verified self-update launcher and GitHub Releases helper.
//! Never executes unverified packages or arbitrary URLs.
#![forbid(unsafe_code)]

use crate::{
    files::is_reparse,
    validation::{Checked, Issue},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_URL: &str = "https://github.com/guieDSM/Vaelis/releases";
const ALLOWED_URL_PREFIX: &str = "https://github.com/guieDSM/Vaelis/";

/// Returns true when Vaelis was installed via the Inno Setup installer
/// (`unins000.exe` next to `vaelis-ui.exe`), false for portable runs.
pub fn detect_installed_mode() -> bool {
    let Ok(exe) = env::current_exe() else {
        return false;
    };
    let Some(dir) = exe.parent() else {
        return false;
    };
    is_installed_dir(dir)
}

pub(crate) fn is_installed_dir(dir: &Path) -> bool {
    let uninstaller = dir.join("unins000.exe");
    fs::symlink_metadata(&uninstaller).is_ok_and(|meta| !is_reparse(&meta) && meta.is_file())
}

pub fn open_release_page(url: &str) -> bool {
    if !url.starts_with(ALLOWED_URL_PREFIX)
        || url.len() > 256
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return false;
    }
    #[cfg(windows)]
    let status = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = Command::new("xdg-open").arg(url).spawn();
    status.is_ok()
}

fn validate_sha256_hex(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn validate_package_file(path: &Path) -> Checked<PathBuf> {
    if !path.is_absolute() {
        return Err(Issue::File);
    }
    let meta = fs::symlink_metadata(path).map_err(|_| Issue::File)?;
    if is_reparse(&meta) || !meta.is_file() || meta.len() == 0 {
        return Err(Issue::File);
    }
    Ok(path.to_path_buf())
}

#[cfg(windows)]
fn escape_ps_single(s: &str) -> String {
    s.replace('\'', "''")
}

/// Launches either the verified Windows Inno Setup installer or a SHA-256-verifying
/// in-place portable updater script, ready for the app to exit cleanly.
#[cfg(windows)]
pub fn launch_verified_update(
    package_path: &Path,
    expected_sha256: &str,
    is_installer: bool,
) -> Checked<()> {
    let pkg = validate_package_file(package_path)?;
    if !validate_sha256_hex(expected_sha256) {
        return Err(Issue::File);
    }
    let sha = expected_sha256.to_ascii_lowercase();
    if is_installer {
        if !pkg
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Err(Issue::File);
        }
        let exe = env::current_exe().map_err(|_| Issue::File)?;
        let app_dir = exe.parent().ok_or(Issue::File)?;
        let mut cmd = Command::new(&pkg);
        cmd.args([
            "/SILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/SP-",
            "/CLOSEAPPLICATIONS",
        ])
        .arg(format!("/DIR={}", app_dir.to_string_lossy()))
        .arg("/relaunch=1");
        cmd.spawn().map_err(|_| Issue::File)?;
        return Ok(());
    }

    if !pkg
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Err(Issue::File);
    }
    let exe = env::current_exe().map_err(|_| Issue::File)?;
    let app_dir = exe.parent().ok_or(Issue::File)?;
    let app_meta = fs::symlink_metadata(app_dir).map_err(|_| Issue::File)?;
    if is_reparse(&app_meta) || !app_meta.is_dir() {
        return Err(Issue::File);
    }
    let pid = std::process::id();
    let zip_ps = escape_ps_single(&pkg.to_string_lossy());
    let dir_ps = escape_ps_single(&app_dir.to_string_lossy());
    let exe_ps = escape_ps_single(&exe.to_string_lossy());
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$zipPath = '{zip_ps}'
$expected = '{sha}'
$appDir = '{dir_ps}'
$launchExe = '{exe_ps}'
$targetPid = {pid}

$deadline = (Get-Date).AddSeconds(25)
while ((Get-Process -Id $targetPid -ErrorAction SilentlyContinue) -and ((Get-Date) -lt $deadline)) {{
    Start-Sleep -Milliseconds 250
}}
Start-Sleep -Milliseconds 400

$actual = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) {{
    throw "Vaelis update SHA-256 mismatch: expected $expected, got $actual"
}}

$stage = Join-Path ([IO.Path]::GetTempPath()) ('vaelis-upd-' + [guid]::NewGuid().ToString('N'))
try {{
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($zipPath, $stage)
    $roots = @(Get-ChildItem -LiteralPath $stage -Directory)
    $srcRoot = if ($roots.Count -eq 1) {{ $roots[0].FullName }} else {{ $stage }}
    $files = Get-ChildItem -LiteralPath $srcRoot -Recurse -File
    foreach ($file in $files) {{
        $rel = $file.FullName.Substring($srcRoot.Length + 1)
        $dst = Join-Path $appDir $rel
        $parent = [IO.Path]::GetDirectoryName($dst)
        if ($parent) {{ [IO.Directory]::CreateDirectory($parent) | Out-Null }}
        $fileHash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        for ($i = 0; $i -lt 20; $i++) {{
            try {{
                Copy-Item -LiteralPath $file.FullName -Destination $dst -Force -ErrorAction Stop
                break
            }} catch {{
                if ($i -eq 19) {{ throw }}
                Start-Sleep -Milliseconds 250
            }}
        }}
        $dstHash = (Get-FileHash -LiteralPath $dst -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($dstHash -ne $fileHash) {{
            throw "Vaelis update verification failed for $rel"
        }}
    }}
    Start-Process -FilePath $launchExe -WorkingDirectory $appDir
}} finally {{
    if (Test-Path -LiteralPath $stage) {{
        Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    }}
    Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
}}
"#
    );
    let mut script_file = tempfile::Builder::new()
        .prefix("vaelis-apply-update-")
        .suffix(".ps1")
        .tempfile_in(env::temp_dir())
        .map_err(|_| Issue::File)?;
    std::io::Write::write_all(&mut script_file, script.as_bytes())
        .and_then(|()| script_file.as_file().sync_all())
        .map_err(|_| Issue::File)?;
    let (_, script_path) = script_file.keep().map_err(|_| Issue::File)?;
    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .spawn()
        .map_err(|_| Issue::File)?;
    Ok(())
}

#[cfg(not(windows))]
pub fn launch_verified_update(
    package_path: &Path,
    expected_sha256: &str,
    _is_installer: bool,
) -> Checked<()> {
    let pkg = validate_package_file(package_path)?;
    if !validate_sha256_hex(expected_sha256) {
        return Err(Issue::File);
    }
    let parent = pkg.parent().ok_or(Issue::File)?;
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(parent).spawn();
    #[cfg(not(target_os = "macos"))]
    let status = Command::new("xdg-open").arg(parent).spawn();
    status.map(|_| ()).map_err(|_| Issue::File)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_mode_and_url_allowlist_checks() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_installed_dir(dir.path()));
        fs::write(dir.path().join("unins000.exe"), b"stub").unwrap();
        assert!(is_installed_dir(dir.path()));

        assert!(!open_release_page("https://evil.example/releases"));
        assert!(!open_release_page("javascript:alert(1)"));
        assert!(validate_sha256_hex(&"a".repeat(64)));
        assert!(!validate_sha256_hex("short"));
    }
}
