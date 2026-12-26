# Vaelis Roadmap

Tracked post-`v0.1.0` polish and feature backlog.

## UI & Desktop Integration

- **Dark / themed Windows system tray menu:** Replace or style the default light Win32 `muda` context menu so the system tray popup matches Windows 11 dark mode and Vaelis themes (including `obsidian-mono`), with crisp typography, icons, and hover states.
- **Full-size taskbar icon updates on runtime icon switch:** Investigate updating both `ICON_SMALL` and `ICON_BIG` on Windows when switching icons in Settings → Appearance without restarting.
- **Tray quick-picker polish:** Show latency badges and active profile highlight directly inside the tray quick menu.

## Subscriptions & Routing

- **Configurable Subscription User-Agent & Proxy Option:** Allow optional custom `User-Agent` and "update subscriptions via active proxy" toggle in Core settings for providers behind regional blocks.
- **Detailed Refresh Diagnostics:** Surface specific failure reasons (HTTP status, redirect host, parser line count / skipped banner count) in the Activity log while keeping URLs and credentials strictly redacted.

## MCP & Automation

- **Live MCP Subscription & Route Management Tools:** Expose `group_refresh`, `profile_import`, and `route_rule_add` tools in `vaelis-mcp --mode full` over the live desktop attach channel.
