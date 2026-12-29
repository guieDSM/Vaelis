#![forbid(unsafe_code)]

use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};
use vaelis_core::{Service, backup, observe, restore, serve};
use vaelis_engine::Engines;
use vaelis_model::{BackupPart, Error, Result};
use vaelis_storage::Store;
use vaelis_sys::{Network, StateDir, checked_database, default_base};

const HELP: &str = "Vaelis Core
  vaelis-core serve [--data-dir DIR] [--engine-dir DIR]
  vaelis-core migrate LEGACY_DB [--stats STATS_DB] [--data-dir DIR]
  vaelis-core backup [--data-dir DIR]
  vaelis-core backups [--data-dir DIR]
  vaelis-core restore TIMESTAMP [--only profiles,routes,settings,traffic,otp] [--data-dir DIR]
  vaelis-core recover [--data-dir DIR]

Use absolute paths. The data directory contains a private core-v1 folder.
The default engine directory is engines beside the executable.
Serve speaks framed JSON on stdin and stdout. See docs/contracts/core-ui-contract.md.";

#[derive(Default)]
struct Options {
    mode: String,
    base: Option<PathBuf>,
    engines: Option<PathBuf>,
    source: Option<PathBuf>,
    stats: Option<PathBuf>,
    snapshot: Option<i64>,
    parts: Vec<BackupPart>,
}
fn absolute(p: Option<OsString>) -> Result<PathBuf> {
    let p = PathBuf::from(p.ok_or(Error::InvalidInput)?);
    if !p.is_absolute() {
        return Err(Error::InvalidInput);
    }
    Ok(p)
}
impl Options {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Self> {
        let mode = args
            .next()
            .unwrap_or_else(|| "--help".into())
            .into_string()
            .map_err(|_| Error::InvalidInput)?;
        let mut o = Options {
            mode,
            ..Options::default()
        };
        if o.mode == "migrate" {
            o.source = Some(absolute(args.next())?);
        }
        if o.mode == "restore" {
            let at = args
                .next()
                .and_then(|s| s.to_str()?.parse::<i64>().ok())
                .filter(|n| *n >= 0)
                .ok_or(Error::InvalidInput)?;
            o.snapshot = Some(at);
        }
        while let Some(arg) = args.next() {
            if arg == "--data-dir" && o.base.is_none() {
                o.base = Some(absolute(args.next())?);
            } else if arg == "--engine-dir" && o.mode == "serve" && o.engines.is_none() {
                o.engines = Some(absolute(args.next())?);
            } else if arg == "--stats" && o.mode == "migrate" && o.stats.is_none() {
                o.stats = Some(absolute(args.next())?);
            } else if arg == "--only" && o.mode == "restore" && o.parts.is_empty() {
                let arg = args.next().ok_or(Error::InvalidInput)?;
                for field in arg.to_str().ok_or(Error::InvalidInput)?.split(',') {
                    let part = match field {
                        "profiles" => BackupPart::Profiles,
                        "routes" => BackupPart::Routes,
                        "settings" => BackupPart::Settings,
                        "traffic" => BackupPart::Traffic,
                        "otp" => BackupPart::Otp,
                        _ => return Err(Error::InvalidInput),
                    };
                    if o.parts.contains(&part) {
                        return Err(Error::InvalidInput);
                    }
                    o.parts.push(part);
                }
            } else {
                return Err(Error::InvalidInput);
            }
        }
        Ok(o)
    }
}

pub const EXIT_ALREADY_RUNNING: i32 = 75;

fn open_state(mode: &str, base: &std::path::Path, status: &mut ExitCode) -> Result<StateDir> {
    StateDir::open(base).inspect_err(|err| {
        if mode == "serve" && *err == Error::Busy {
            *status = ExitCode::from(EXIT_ALREADY_RUNNING as u8);
        }
    })
}

fn run(status: &mut ExitCode) -> Result<()> {
    let opts = Options::parse(env::args_os().skip(1))?;
    match opts.mode.as_str() {
        "-h" | "--help" => {
            println!("{HELP}");
            return Ok(());
        }
        "--version" => {
            println!(
                "vaelis-core {} IPC {}",
                env!("CARGO_PKG_VERSION"),
                vaelis_ipc::VERSION
            );
            return Ok(());
        }
        "watch" if opts.base.is_some() => {
            vaelis_sys::require_pipes()?;
            return observe(
                &opts.base.ok_or(Error::InvalidInput)?,
                &mut std::io::stdin(),
                &mut std::io::stdout(),
            );
        }
        "serve" => vaelis_sys::require_pipes()?,
        "migrate" | "backup" | "backups" | "restore" | "recover" => (),
        _ => return Err(Error::InvalidInput),
    }
    let base = opts.base.map_or_else(default_base, Ok)?;
    let dir = open_state(&opts.mode, &base, status)?;
    match opts.mode.as_str() {
        "serve" => {
            let path = match opts.engines {
                Some(p) => p,
                None => env::current_exe()
                    .map_err(|_| Error::Io)?
                    .with_file_name("engines"),
            };
            let service = Service::open(dir, Engines::new(&path)?)?;
            serve(service, std::io::stdin(), std::io::stdout())
        }
        "recover" => {
            let report = Network::new(dir).recover()?;
            println!(
                "restored={} preserved={}",
                report.restored, report.preserved
            );
            Ok(())
        }
        "backup" => {
            let db = Store::open(&dir.database(), dir.vault())?;
            let timestamp = backup(&dir, &db)?.at;
            println!("core-v1/copy-{timestamp}.db");
            Ok(())
        }
        "backups" => {
            println!(
                "{}",
                serde_json::to_string(&dir.backups()?).map_err(|_| Error::Internal)?
            );
            Ok(())
        }
        "restore" => {
            let db = Store::open(&dir.database(), dir.vault())?;
            let parts = if opts.parts.is_empty() {
                BackupPart::ALL.as_slice()
            } else {
                opts.parts.as_slice()
            };
            let before = restore(&dir, &db, opts.snapshot.ok_or(Error::InvalidInput)?, parts)?;
            db.checkpoint()?;
            println!("undo=core-v1/copy-{}.db", before.at);
            Ok(())
        }
        "migrate" => {
            let main = opts.source.ok_or(Error::InvalidInput)?;
            checked_database(&main)?;
            if let Some(stats) = opts.stats.as_ref() {
                checked_database(stats)?;
            }
            let db = Store::open(&dir.database(), dir.vault())?;
            let result = db.migrate(&main, opts.stats.as_deref())?;
            db.checkpoint()?;
            println!(
                "{}",
                serde_json::to_string(&result).map_err(|_| Error::Internal)?
            );
            Ok(())
        }
        _ => Err(Error::InvalidInput),
    }
}
fn main() -> ExitCode {
    std::panic::set_hook(Box::new(|_| eprintln!("internal")));
    let mut status = ExitCode::FAILURE;
    match run(&mut status) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!(
                "{}",
                serde_json::to_string(&e).unwrap_or_else(|_| "internal".into())
            );
            status
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_serve_owner_contention_sets_exit_75() {
        let base = tempfile::tempdir().unwrap();
        let owner = StateDir::open(base.path()).unwrap();
        for mode in ["backup", "serve"] {
            let mut status = ExitCode::FAILURE;
            assert!(matches!(
                open_state(mode, base.path(), &mut status),
                Err(Error::Busy)
            ));
            assert_eq!(status, ExitCode::from(if mode == "serve" { 75 } else { 1 }));
        }
        drop(owner);
        let mut status = ExitCode::FAILURE;
        assert!(open_state("serve", base.path(), &mut status).is_ok());
        assert_eq!(status, ExitCode::FAILURE);
    }

    #[test]
    fn rejects_relative_unknown_and_duplicate_arguments() {
        for args in [
            vec!["serve", "--engine-dir", "relative"],
            vec!["serve", "--program", "arbitrary"],
            vec!["watch", "--engine-dir", "."],
            vec!["migrate", "../throne.db"],
            vec!["serve", "--data-dir"],
            vec!["restore", "-1"],
            vec!["restore", "../"],
            vec!["restore", "1", "--only", "unknown"],
            vec!["restore", "1", "--only", "otp,otp"],
        ] {
            assert!(Options::parse(args.into_iter().map(OsString::from)).is_err());
        }
        let base = env::current_dir().unwrap().into_os_string();
        assert!(
            Options::parse(
                [
                    "serve".into(),
                    "--data-dir".into(),
                    base.clone(),
                    "--data-dir".into(),
                    base
                ]
                .into_iter()
            )
            .is_err()
        );
    }
}
