# Changelog

All notable changes to **Vaelis** are documented in this file.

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
