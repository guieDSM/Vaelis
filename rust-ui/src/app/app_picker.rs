use super::*;
use std::sync::mpsc;

struct Entry {
    title: String,
    path: String,
    search: String,
}

fn entries(raw: &str) -> Vec<Entry> {
    let mut seen = BTreeSet::new();
    let mut list = raw
        .lines()
        .take(4096)
        .filter_map(|line| {
            let (name, path) = line.split_once('\t')?;
            let path = validation::application(path).ok()?;
            let key = if path.starts_with('/') {
                path.clone()
            } else {
                path.to_lowercase()
            };
            if !seen.insert(key) {
                return None;
            }
            let exe = path.rsplit(['\\', '/']).next()?;
            let name = validation::name(name).ok().filter(|n| !n.is_empty());
            let title = match name {
                Some(n) if !n.eq_ignore_ascii_case(exe) => format!("{n} · {exe}"),
                _ => exe.to_owned(),
            };
            let search = format!("{title} {path}").to_lowercase();
            Some(Entry {
                title,
                path,
                search,
            })
        })
        .collect::<Vec<_>>();
    list.sort_by(|a, b| a.search.cmp(&b.search));
    list
}

#[cfg(windows)]
fn discover(installed: bool) -> String {
    let script = if installed {
        include_str!("installed.ps1")
    } else {
        r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new()
 Get-Process -ErrorAction SilentlyContinue | Where-Object Path | Sort-Object Path -Unique | Select-Object -First 2048 | ForEach-Object { "$($_.ProcessName)`t$($_.Path)" }"#
    };
    run_discovery(script)
}

#[cfg(windows)]
fn run_discovery(script: &str) -> String {
    use std::{
        io::Read,
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let Some(shell) = std::env::var_os("SystemRoot").map(|root| {
        std::path::PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
    }) else {
        return String::new();
    };
    let Ok(mut child) = Command::new(shell)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return String::new();
    };
    std::thread::scope(|scope| {
        let pipe = child.stdout.take();
        let reader = scope.spawn(move || {
            let mut data = Vec::new();
            if let Some(out) = pipe {
                let _ = out.take(2 * 1024 * 1024).read_to_end(&mut data);
            }
            String::from_utf8_lossy(&data).into_owned()
        });
        let deadline = Instant::now() + Duration::from_secs(15);
        while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = child.kill();
        let _ = child.wait();
        reader.join().unwrap_or_default()
    })
}

#[cfg(windows)]
#[test]
fn steam_libraries_accept_modern_and_legacy_paths() {
    let fixture = r#"
function Get-ItemProperty { [pscustomobject]@{SteamPath='Z:\Steam'} }
function Get-Content($LiteralPath, $Encoding, $TotalCount) {
    if ($TotalCount -ne 2048) { throw 'Unexpected scan budget' }
    '"path" "Z:\\Modern Library"'
    '"12" "Z:\\Legacy"'
    '"123" "456"'
    '"label" "Z:\\Unrelated"'
}
function Get-ChildItem($LiteralPath) {
    if ($LiteralPath -like 'Z:\*\steamapps\common') {
        [pscustomobject]@{Attributes=0;PSIsContainer=$false;Extension='.exe';BaseName='Game';FullName="$LiteralPath\Game.exe"}
    }
}
"#;
    let raw = run_discovery(&format!("{fixture}\n{}", include_str!("installed.ps1")));
    let paths = entries(&raw)
        .into_iter()
        .map(|e| e.path)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        paths,
        ["Steam", "Modern Library", "Legacy"]
            .map(|dir| format!(r"Z:\{dir}\steamapps\common\Game.exe"))
            .into()
    );
}

#[cfg(not(windows))]
fn discover(installed: bool) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mut raw = String::new();
    for dir in if installed {
        &["/usr/bin", "/usr/local/bin", "/opt/bin"][..]
    } else {
        &["/proc"][..]
    } {
        for file in std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .take(4096)
            .flatten()
        {
            let path = if installed {
                if !file
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                {
                    continue;
                }
                file.path()
            } else {
                let Ok(path) = std::fs::read_link(file.path().join("exe")) else {
                    continue;
                };
                path
            };
            if let Some(path) = path.to_str().filter(|s| !s.chars().any(char::is_control)) {
                raw.push_str(&format!("\t{path}\n"));
            }
        }
    }
    raw
}

#[derive(Default)]
struct Tab {
    items: Option<Vec<Entry>>,
    pending: Option<mpsc::Receiver<Vec<Entry>>>,
}

#[derive(Default)]
pub(super) struct Picker {
    installed: bool,
    tabs: [Tab; 2],
    query: String,
}

impl Picker {
    pub(super) fn show(&mut self, ui: &mut Ui, l: Lang) -> Option<String> {
        let mut refresh = false;
        ui.horizontal_wrapped(|ui| {
            c::choice(
                ui,
                &mut self.installed,
                false,
                l.t("Запущенные процессы", "Running processes"),
            );
            c::choice(
                ui,
                &mut self.installed,
                true,
                l.t("Приложения и игры", "Installed apps & games"),
            );
            refresh = c::quiet(ui, l.t("Обновить", "Refresh")).clicked();
        });
        let installed = self.installed;
        let tab = &mut self.tabs[usize::from(installed)];
        if let Some(rx) = &tab.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                result => {
                    tab.items = Some(result.unwrap_or_default());
                    tab.pending = None;
                }
            }
        }
        if tab.pending.is_none() && (refresh || tab.items.is_none()) {
            let (tx, rx) = mpsc::channel();
            tab.pending = Some(rx);
            let ctx = ui.ctx().clone();
            let _ = std::thread::Builder::new()
                .name("app-list".into())
                .spawn(move || {
                    let _ = tx.send(entries(&discover(installed)));
                    ctx.request_repaint();
                });
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .desired_width(f32::INFINITY)
                .hint_text(l.t("Поиск по названию или пути", "Search by name or path")),
        );
        if tab.pending.is_some() {
            ui.spinner();
            return None;
        }
        let query = self.query.trim().to_lowercase();
        let list = tab
            .items
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|entry| entry.search.contains(&query))
            .collect::<Vec<_>>();
        if list.is_empty() {
            c::caption(
                ui,
                l.t(
                    "Ничего не найдено. Выберите файл вручную.",
                    "No matches. Choose a file manually.",
                ),
            );
        }
        let mut selected = None;
        let rt = ThemeRuntime::get(ui.ctx());
        let height = rt.pair_height();
        ScrollArea::vertical()
            .id_salt(("app-list", installed))
            .max_height(3. * height)
            .show_rows(ui, height, list.len(), |ui, range| {
                for i in range {
                    let e = list[i];
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
                    if response.hovered() {
                        ui.painter()
                            .rect_filled(rect, rt.radius, Palette::get(ui).hovered);
                    }
                    c::pair(ui, rect.shrink2(vec2(6., 0.)), &e.title, &e.path, false);
                    c::focus(ui, &response, rt.radius);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            ui.is_enabled(),
                            &e.title,
                        )
                    });
                    if response
                        .on_hover_text(&e.path)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        selected = Some(e.path.clone());
                    }
                }
            });
        selected
    }
}

#[test]
fn parses_local_apps_and_deduplicates_processes() {
    let list = entries(
        "Steam\tC:\\Games\\steam.exe\nsteam\tc:\\games\\STEAM.exe\nbad\tfile.txt\nИгра\tD:\\Игры\\game.exe\n\t/usr/bin/foo",
    );
    assert_eq!(list.len(), 3);
    assert!(list.iter().any(|e| e.title == "Игра · game.exe"));
    assert!(list.iter().any(|e| e.title == "foo"));
}
