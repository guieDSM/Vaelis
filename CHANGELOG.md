# Changelog

All notable changes to **Vaelis** are documented in this file.

## [0.3.7] — 2026-12-29

### Fixed & Improved
- **Speedtest Direct Download Reliability & Adaptive Upload:** replaced built-in OVH and Hetzner download providers (which stalled during TLS handshakes on direct connections) with an ordered **CacheFly (8 MiB Range) → Cloudflare (`bytes=8388608`) → Vultr (4 MiB Range)** chain sharing a `12 s` deadline with explicit connect (`2.5 s`), header (`2 s`), and per-read (`2 s`) timeouts, safe `403`/`429` provider skipping, strict partial-sample validation, metric-specific error messages, and adaptive **2 MiB → 256 KiB** uploads so slower VPN routes complete reliably.
- **Complete Xray Subscription Preservation & Reconciliation:** fixed `vaelis-storage` deduplication collapsing differently named full `XrayConfig` profiles that share identical settings (`(kind, settings, name)` identity), normalized compatible provider `inbounds`/`log`/`routing`/`observatory` and validated `dialerProxy` chains, rejected linked relay flattening into standalone nodes when banner text appears, preserved prior throughput/exit-IP metrics across probe timeouts, surfaced clear subscription compatibility errors (`Issue::Subscription`), preserved provider titles/flags on `XrayConfig` entries, and automatically selected effective `URL` Ping for batches containing composite configurations without direct endpoints.
- **Phosphor Icon System (`egui-phosphor 0.11.0`):** replaced all 86 hand-drawn pictograms with Crisp Phosphor Regular, Bold (high contrast), and Fill (`STAR`) fonts in isolated named families (`design/icons.rs`), optically centered via `Galley::mesh_bounds` with true centered `SPINNER_GAP` rotation, plus updated icons for Ping (`CELL_SIGNAL_FULL`), System Proxy (`MONITOR`), TUN (`NETWORK`), Connected (`CHECK_CIRCLE`), and Speedtest (`GAUGE`), bundled with `THIRD_PARTY_NOTICES.md`.
- **Hidden Vertical Scrollbars & Responsive Catalog Geometry:** hid distracting bright scrollbars across all 31 UI scroll views via `vertical_scroll()` (`ScrollBarVisibility::AlwaysHidden`) and muted fallback `ScrollStyle`, measured theme card footer badges (`ТЁМНАЯ`/`СВЕТЛАЯ`) dynamically without clipping, hardened fixed-width controls across Settings/Dialogs/Navigation/Tray, kept subscription counts alongside the refresh icon, prevented right-edge `Подключить` clipping, and switched the subscription sidebar to the top selector on cramped `880×600` (`130%`) viewports.
- **Interactive Visual Accent Color Picker & Guaranteed Contrast:** added a live HSV 2D gradient + hue slider popup (`Choose color`) with zero disk writes while dragging, atomic `Apply`/`Reset`, Escape/Cancel rollback, and pure `#000000`/`#FFFFFF` fallback contrast (`≥ 4.58:1`) in `best_on_color()` across all RGB shades including mid-grays.
- **Friendly Duplicate-Instance Handling (`AlreadyRunning`):** exited `vaelis-core serve` with dedicated code `75` on `StateDir::open` ownership contention, skipped the redundant Windows UAC prompt before startup when `owner.lock` is already held, suppressed preference persistence on blocked duplicate windows, and displayed a clear **Vaelis is already running** notice with **Close** / **Retry**.

## [0.3.6] — 2026-12-29

### Added
- **Bespoke Vaelis Vector Icon System:** replaced all bundled `egui-phosphor` font glyphs across the desktop client, tray popup, and category badges with original pixel-aligned vector pictograms in `design/icons.rs`, and removed `egui-phosphor` and `icon_font()`.
- **Configurable Default Group Ping (`TCP` / `URL`):** restored `TCP` as the default one-click subscription Ping method and added an immediately persisted **Default ping method** toggle under **Settings → General**, plus a `TCP`/`URL` mode pill alongside the advanced `…` dialog.
- **Persistent Window Geometry:** saved and restored normal window dimensions and maximized state (`window` in `ui.json`), ignoring hidden/minimized/popup viewports and clamping restored sizes cleanly to active displays.
- **Redesigned Chrome Route Capture Extension & Version-Aware Onboarding:** restyled the popup in the Obsidian palette with full RU/EN localization, PNG icons, structured errors, native extension bundle discovery (`tools/chrome-route-capture`) inside portable/installer/Linux archives, multi-browser URL selector (`Chrome`, `Edge`, `Brave`, `Yandex`), and version-aware collapsible instructions (`extension_setup_version`) that remain reopenable indefinitely and auto-complete on setup confirmation or first captured domain response.

### Changed & Fixed
- **Direct Speedtest Download Reliability & Error Clarity:** diversified built-in download to `proof.ovh.net` (`5 s` primary) with an automatic Hetzner (`fsn1-speed.hetzner.com`, `Range: bytes=0-1048575`) fallback inside a deterministic supervising budget, capped per-request connection time at `3 s`, surfaced short-sample indicators (`Короткий замер` / `Short sample`) when <= `1 MiB` and suppressed mismatched direct-to-VPN percentages, separated remote operation timeouts (`Issue::OperationTimeout`) from core IPC timeouts, and suppressed the generic `"Готово"` completion toast after `SpeedCompare`.
- **Home Redesign & Optical Header Alignment:** separated the Hero status header using measured glyph `mesh_bounds` optical centering with an inline tabular session timer and a larger `hero_action` Connect/Disconnect button, redesigned the Server/Plan and Mode cards with generous spacing (`HomeMetrics`), a non-clickable latency badge, enlarged server title typography, narrow-width status reflow, and CI clippy cleanups.

## [0.3.5] — 2026-12-28

### Fixed
- **Hidden Window & System Tray Reopen Wake (Windows):** replaced the fragile `ControlFlow::Poll`-only check in `event_loop.rs` with an explicit `HiddenWake` latch and `EventLoopProxy<eframe::UserEvent::RequestRepaint>` wakeup (`RootWake`) wired through tray clicks, global hotkeys, IPC replies, popup reveals/closes, `show_window()`, and shutdown `Window::Close`. Confirmed the root window ID on the visible → hidden transition so child popup events can never replace it, reset open/measuring tray popups on close-to-tray, started the `600 ms` focus fallback only after the visible popup frame requests focus with a scheduled wake, and kept idle hidden CPU at zero (`Wait` with no polling loop).
- **Speedtest Endpoints & Fallback Hardening:** replaced Cloudflare download/latency endpoints that return `HTTP 403` (`Cf-Mitigated: challenge`) with verified challenge-free public endpoints (`https://proof.ovh.net/files/10Mb.dat` for download with a bounded `1 MiB` fresh-agent retry on eligible early/empty transport errors, and `https://www.gstatic.com/generate_204` for warm-up and latency), rejected `cf-mitigated` and `text/html` download responses without retrying challenges, retried timed-out built-in `1 MiB` uploads on a fresh agent bound to the ephemeral probe proxy, and updated UI hints and mock byte sizes (`10 MiB` / `4 MiB`) neutrally.
- **Inline Speedtest Card on Home:** moved dual speed comparison out of the modal dialog (`Dialog::SpeedTest`) into an inline card placed between **Add exception** and **Quick access / Traffic** with one-click launch, one-time scroll-into-view, responsive two-column/stacked layout (`520 pt` threshold), dismiss `×` that keeps running jobs alive, preserved pending cancellation before `job_id` arrives, and reset on core reconnect.
- **TUN & System Proxy Mode Descriptions:** clarified both the `i` info popovers and hover tooltips in RU/EN so they explain that **TUN** routes all computer internet traffic (including browsers) even when **System proxy** is off, and that **System proxy** is usually unnecessary when **TUN** is enabled.

## [0.3.4] — 2026-12-28

### Fixed
- **Production Xray Outbound Binding Under `TUN`:** extracted `bind_xray_outbounds()` from probe setup and applied it in production `vaelis-engine` when `TUN` is active so bridged Xray / `XrayConfig` WAN dials bind directly to the physical adapter instead of looping back into sing-box `TUN`.
- **Timeout Attribution, Silent Refresh & Stale Telemetry:** reserved the core-health IPC timeout message (`Issue::Timeout`) for actual IPC deadline expiration, separated non-IPC command/job timeouts (`Issue::OperationTimeout`), stopped promoting unknown automatic background subscription-refresh failures to the global banner, rescheduled core monitoring relative to completion with bounded backoff (`1–8 s`), and marked stale traffic rates in **Home**.
- **Speedtest Resilience & Error Placement:** switched `ProbePlan::speed()` to independent per-metric budgets (`warm-up 2 s`, `latency 5 s`, `download 9 s`, `upload 12 s`), fixed wrapped `ureq::Error::Timeout` classification via `io::Error::downcast`, added one fresh-agent `1,000,000`-byte retry for eligible early/empty built-in download failures (never retrying `403`, `429`, TLS, auth, cancel, or custom URLs) plus a `1 MiB` built-in upload timeout fallback, and moved the phase warning box below all three metrics listing missing measurements.
- **Persistent Connection Modes:** added backwards-compatible `tun`, `system_proxy`, and `system_dns` fields to `ui.json`, saved immediately on disconnected toggles and confirmed connected starts without overwriting saved intent when elevation is declined, cleared them when **Remember server, route, and connection modes** is disabled, and guarded unattended auto-connect if saved `TUN`/`DNS` requirements are unavailable.
- **System Tray Popup Lifecycle:** switched the popup to `Closed → MeasuringHidden → Visible → Closed` with constant `with_active(false)` so Windows never flashes or recreates the viewport during measurement, ignored duplicate clicks inside the `200 ms` debounce window, and stopped right-clicking the tray icon from revealing the hidden main window when a dialog is open.
- **Inline Advanced Tests:** removed automatic navigation to **Diagnostics** when submitting tests from `…` / profile context menus so results appear inline on **Profiles**.

## [0.3.3] — 2026-12-28

### Fixed
- **Full `XrayConfig` Remote Subscriptions:** stopped `parse_remote()` from rejecting and flattening full Xray JSON configs into raw internal relay outbounds; preserved `remarks`, `routing.balancers` (`leastLoad`, `leastPing`, `random`, `roundRobin`), `routing.rules` (`balancerTag`, `protocol`), `burstObservatory`, `streamSettings.method`, and extra `xhttpSettings` fields while stripping app-owned `dns`/`meta` and enforcing strict remote-host, `ext:`/`ext-`, URL, and `bind_interface` checks.
- **One-Click Real Proxy Ping (`TestKind::Url`):** switched the subscription header **Ping** button (and test dialog default) from raw TCP handshake (`1–3 ms` relay/entry latency) to full HTTPS URL latency testing through each server (`settings.test_url`), updated live inline result rendering for both `TCP` and `URL`, raised `URL` test concurrency cap from `4` to `8`, and removed the trailing `·` in the inspector when a full-config profile has no single endpoint.
- **Dual Speedtest Accuracy & Download Limit:** raised `ureq`'s default `10 MiB` body limit explicitly to `download_limit` (`32 MiB`) for `16 MiB` download speed tests, added a `7 s` time-box preserving measured throughput on slower links (`>= 64 KiB`), preserved timeout errors instead of masking them as generic network failures, and reused a warmed keep-alive TLS client across latency, download, and a larger `4 MiB` upload so cold DNS/TCP/TLS handshake time no longer drags down measured speed and RTT.
- **Silent In-Place Auto-Update (Windows):** switched installer updates from launching the interactive setup wizard to silent in-place upgrades (`/SILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS /DIR=... /relaunch=1`) with automatic relaunch right back into the updated app.
- **System Tray Popup Polish:** rendered all action icons with the bundled Phosphor font (fixing missing glyphs), widened the popup to `336 pt`, shortened **Add exception** to **Exception** to prevent overflow, centered the primary connect button label, aligned the status indicator dot to the left (`● Disconnected`), and fixed right-edge clipping of the Quit icon.

## [0.3.2] — 2026-12-28

### Added
- **Pre-Window UAC Auto-Elevation (Windows):** checks the current token mandatory level via `whoami /groups` (zero `unsafe`) and prompts UAC via `RunAs` before creating the main window or spawning `vaelis-core` when **Request administrator access on startup (for TUN)** is enabled (`prefer_admin` now defaults to `true`, honoring explicit `false`). Skipped safely for `--mock`, `--empty`, `--preview-dir`, `--no-tray`, `--no-save`, and `--elevated-attempt`; declining UAC opens Vaelis normally in non-elevated `Proxy` mode.
- **Custom Theme-Matched System Tray Popup:** replaced the raw Win32 context menu with a frameless, always-on-top **Vaelis** popup card anchored to the tray icon (DPI-, zoom-, taskbar-edge-, and multi-monitor-aware) featuring the studio logo, live status pill, active/selected server card with offline full-color PNG flags and category icons, quick **`Proxy` / `TUN` / `DNS`** toggle tiles, unique non-archived **Favorites** and **Recent** lists, quick actions (**Switch server…**, **Route**, **Exception**), and footer controls (**Open Vaelis**, **Settings**, **Restart core**, **Quit**).

### Fixed
- **Elevated Relaunch Argument Quoting:** preserved spaces in forwarded `--core` / `--engine-dir` / `--data-dir` paths when passing `-ArgumentList` to PowerShell `Start-Process -Verb RunAs`.

## [0.3.1] — 2026-12-28

### Added
- **One-Click Dual Speed Test (`Without VPN` vs `With VPN`):** added IPC `speed_compare` / `speed` event with built-in **Cloudflare Speed Test** defaults (no manual URL input needed; custom HTTPS URL available under a collapsed expander), measuring latency, download, and upload directly via the physical interface (bypassing active TUN) and then through the selected server in a side-by-side `Mbps` comparison modal with live progress bars, percentage retained, and ping delta.
- **Application Menu & Restart Controls:** added a clickable **Vaelis** menu at the top-left of the sidebar and an **Application** card in **Settings → General** with **Restart core**, **Restart Vaelis**, and **Quit**.
- **Mode Info Popovers (`i`):** added clean theme-matched popup cards explaining **TUN**, **System proxy**, and **System DNS** in plain RU/EN.

### Fixed
- **Full-Color Flags in Diagnostics → Tests:** replaced raw profile names in `activity.rs::tests()` (and audited `dialogs.rs`, `editors.rs`, `traffic.rs`, `transfer.rs`, `home.rs`) with `server_identity()` / `short_label` using the offline PNG flag atlas and category icons so regional-indicator/emoji glyphs no longer render as tofu boxes.
- **Toast Notification Wrapping & Styling:** fixed `toast()` anchoring and max width so notices render cleanly on a single line in a calm theme-matched card (`panel` + `1px outline` + soft shadow) instead of a narrow inverted white box.
- **Home Cleanup & Sidebar Polish:** removed the `Local proxy · 127.0.0.1:...` copy-link from the Home server card, moved the **System DNS** switch from Home to **Settings → DNS**, shortened the narrow rail label to **Proxy**, and gave all modal dialogs generous padding, clearer vertical spacing, and a stronger backdrop dim.

## [0.3.0] — 2026-12-28

### Added
- **Direct (Non-VPN) Probes:** snapshots and refreshes the default physical network interface before each probe wave (excluding virtual tunnel adapters), binds direct TCP checks via `IP_UNICAST_IF` / `IPV6_UNICAST_IF` (Windows, with IPv4-mapped IPv6 canonicalization) and `SO_BINDTODEVICE` (Linux), and resolves probe hostnames through an isolated interface-bound direct DNS resolver while rejecting synthetic FakeIP answers and sharing a single timeout budget across startup, DNS, and connect.
- **One-Click Inline Ping & Speed Test:** added an immediate **Ping** action in the subscription header that updates latencies live in-place with progress and cancellation (advanced tests stay available under `…`), plus a **Speed test** shortcut on Home (`Спидтест — скорость загрузки` / `Speed test — download speed`).
- **Visual App & Process Picker:** added a non-blocking, zero-`unsafe` picker (`installed.ps1` embedded via `include_str!`) to browse **running processes**, **installed apps & Steam libraries** (both modern `"path"` and legacy numeric-key `libraryfolders.vdf`), or pick an executable via the native file dialog — no manual path typing required.
- **Auto-Connect Last Server on Startup:** optional `auto_connect_on_start` preference in **Settings → General** (off by default; guarded against demo mode, recovery, archived profiles, and duplicate starts).
- **Chrome Route Capture Polish:** improved domain normalization, deduplication, delivery timeouts, redirect/credential handling, explicit HTTP `204` verification, core length validation, and added setup instructions, copyable path, status, and domain import directly inside **Routing**.

### Improved
- **Direct-Exception Survivability:** made TUN `route_exclude_address` and `bypass_private` checks strictly first-match-aware (respecting process-specific proxy/reject rules, destination `override_address`/`override_port`, and `Action::RouteOptions`), fixed FakeIP DNS rule ordering, and isolated routed DNS caching.
- **Favorites & Routing UX:** replaced the outlined favorite indicator with a crisp filled vector star (amber on normal themes, theme-aware on mono/HC), made rule names optional with automatic human-readable defaults, simplified action labels, fixed vertical clipping of the subscription name in mixed scopes (`All`/`Favorites`/`Recent`) across all densities and font scales (`85/100/130%`), and clarified the **System DNS** description in plain RU/EN.

## [0.2.1] — 2026-12-28

### Fixed
- **Clean Studio App Logo:** removed the synthetic rounded plate, border, and monochrome wash from `logo_rgba()` so the selected studio icon (or custom image) renders crisply across all 14 themes with its native silhouette and colors.
- **Redesigned Subscription Sidebar & Server Rows:** replaced centered selectable buttons with left-aligned rows, monogram badges, right-aligned counts, inline refresh-all and per-subscription refresh controls (works directly from `Profiles`), drag-resizable persisted width (`sources_width` in `ui.json`), proper margins on both sides of the divider, and compact single-line server rows (`flag + name + inline tags`, subtle group line only in mixed views) with intrinsic height on `Home`.
- **Subscription `expire=0` Handling:** treated `expires_at <= 0` as no expiration date in both `vaelis-model` header parsing and UI quota summaries instead of displaying **Expired**.
- **Accessible TUN & UAC Elevation:** added quick **`TUN` / `Proxy`** toggles at the bottom of the left navigation rail (accessible from every page), a one-click **Relaunch as administrator** button on `Home` and in `Settings → TUN`, and an optional **Request administrator access on startup (for TUN)** preference (`prefer_admin`, remembered after elevating, guarded by `--elevated-attempt` to avoid UAC loops, zero `unsafe`).
- **Russian Theme Naming:** renamed the Russian display label for `rose-pine` to **Пыльная роза** in both UI and MCP (14/14 parity maintained).

## [0.2.0] — 2026-12-28

### Added
- **Redesigned Server Catalog & Inspector:** persistent left subscription sidebar (`All`, `Favorites`, `Recent`, subscriptions with quota/expiry summaries, `Local`), adaptive top switcher below `720 pt`, exact provider ordering by default (optional manual sorting), clean server rows with explicit **Connect** button, and click-to-open detail inspector (protocol, endpoint, traffic, sanitized raw name, UTC freshness, test series kind, masked exit IP, speeds).
- **Offline Full-Color Flag Atlas & Category Icons:** embedded PNG flag atlas (21 countries/EU + neutral slot, ~11.5 KiB) and Phosphor Regular category icons (`Globe`, `Bypass`, `Gaming`, `Video`, `Rocket`, `Bolt`, `Ai`) eliminating missing emoji glyphs on Windows; full-color flags preserved even in monochrome themes, with mandatory text code and label in High Contrast.
- **Smart Server Parsing (`server_label`):** safe linear-time RU/EN parser handling regional/category emojis (including VS16), tags (`Optimal`, `Bypass`, `Gaming`, `4K`, `AI`, `ULTRA`, `VIP`), multipliers, trailing numbers/ranges, chains, conflicts, and bidi/ZWJ/ANSI trust boundaries without mutating stored profile names.
- **Quick Selection, Recents & Tray Menu:** session-homogeneous **Best now** recommendation (5 min freshness window), context-aware `Ctrl+K` picker separating **Connect** from **Select only**, capped recent profiles (`24`) and symmetric favorites limit (`10,000`), and tray menu showing up to 5 favorites + 5 recents + **Switch server…** with mnemonic/control escaping and private tooltip.
- **Adaptive Chrome & Complete Theme Parity:** native Windows titlebar sync via `ViewportCommand::SetTheme`, adaptive theme variants for the active app icon across sidebar/window/tray, **14/14 UI↔MCP palette parity**, and fixed contrast ratios on `pressed`/`track`/`knob` states (`nord-frost`, `solarized-light`, `catppuccin-mocha`, `high-contrast-light`, `obsidian-mono`).

### Improved
- **Subscriptions, Routing & Diagnostics Clarity:** explicit quota/expiry edge cases (partial counters, missing limit, `< 24 h`, expired, overrun), sequential `Ctrl+U` queue, archived group exclusion from catalog/bulk checks, local default target for manual imports, honest `Test shown (N)` / `Test selected (N)` labels, clear `exact host → parent domain` exception warnings, local `Explain` notice, distinct `SRS` statuses, pause counter + UTC error summary + IPv4/IPv6 scrubbing in logs, protocol-switch draft protection, migration archive label, backup restore summary, hotkey conflict checks, and idle quick-access Home view.
- **Demo Mode & MCP Hardening:** realistic anonymized demo dataset (`Durev`, `monkvpn`, `Local`, archived test group) with visible Demo badge; Unicode case-insensitive search and cross-group offset pagination in `vaelis-mcp`; `ui_prefs_update` preserves adjacent private fields.

### Fixed
- **Safety:** blocked active `profile_test` calls with `ids` in MCP `read-only` and `themes` modes; disabled automatic `prune_tested` profile deletion during URL latency tests; enforced URL validation and mock/core parity for all 5 test types; fixed theme save error handling and preview rollback (`--no-save` reports temporary status).

## [0.1.0] — 2026-12-26

### Added
- **Standalone Rust Architecture (`GPL-3.0-only`):** cleanly separated single-owner core daemon (`vaelis-core`), native desktop client (`vaelis-ui`), and on-demand stdio MCP server (`vaelis-mcp`), supporting **sing-box** and **Xray** engines.
- **14 Curated WCAG 2.1 AA/AAA Themes + Full UI Customization:** including pure OLED monochrome **Obsidian** (`obsidian-mono`) and **Alabaster** (`alabaster-mono`), custom accent `#RRGGBB`, density, font scale (`85–130%`), corner radius styles, compact sidebar, speed graph toggle, built-in JSON theme editor with live WCAG contrast badges, and zero-idle-CPU live hot-reload.
- **5 Switchable Studio App Icons + Custom Icon Upload:** **Möbius Vortex** (default, embedded multi-size `vaelis.ico` 16–256 px), **Obsidian Veil**, **Hidden Alcove**, **Titanium Shutter**, **Obsidian Weave**, plus custom PNG/JPG upload with live window/sidebar/tray switching and connected emerald tray status badge.
- **Verified Auto-Updater:** checks `guieDSM/Vaelis` GitHub Releases (stable & optional beta channels) with strict SHA-256 verification and safe in-place installer/portable updates.
- **Native Stdio MCP Server (`vaelis-mcp`):** 26 tools, 6 resources, 3 prompts, 3 access modes (`read-only`, `themes`, `full`), multi-layer secret redaction, and `0%` background overhead.
- **Full Idiomatic RU / EN Localization:** natural Russian and English UI preserving standard networking terms (`VLESS`, `Reality`, `WireGuard`, `DNS`, `TUN`, `SNI`, `TLS`, `SRS`, `OTP`, `MCP`).
- **Routing, Exceptions & Chrome Route Capture:** structured & raw routes, `.srs` rule-sets, one-click direct exceptions, `Explain` decision inspector, AutoSelector, proxy chains, and bundled `tools/chrome-route-capture/` extension.
- **Windows & Linux Packaging + CI/CD:** automatic double-click core discovery, portable Windows x64 ZIP with `SHA256SUMS.txt`, Inno Setup 6 Windows installer (`installer.iss`), and automated GitHub Actions CI & Release workflows.
