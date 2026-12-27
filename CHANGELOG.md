# Changelog

All notable changes to **Vaelis** are documented in this file.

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
