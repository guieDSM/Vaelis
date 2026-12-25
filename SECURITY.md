# Security Policy

## Supported Versions

Security fixes are released on the latest minor version of **Vaelis** (`main` branch).

## Security Architecture

Vaelis is built with defense-in-depth across its Rust core, desktop UI, and MCP server:

- **Memory safety:** `#![forbid(unsafe_code)]` across `vaelis-ui` and 11 of 12 `rust-core` crates (`vaelis-sys` isolates minimal OS FFI with `unsafe_op_in_unsafe_fn = "deny"` and `undocumented_unsafe_blocks = "deny"`).
- **Encrypted local vault:** profile secrets and OTP keys are encrypted with `ChaCha20-Poly1305` and protected with OS-level DPAPI (Windows) / strict `0600`/`0700` permissions (Unix).
- **Symlink & reparse-point defenses:** private files and directories are validated against symlinks and Windows NTFS reparse points (`FILE_FLAG_OPEN_REPARSE_POINT` / `O_NOFOLLOW`), with full Windows long-path (`\\?\`) support.
- **Zero secret exposure over MCP:** `vaelis-mcp` strips passwords, UUIDs, private keys, subscription tokens, and OTP secrets through a recursive final redaction pass.
- **Verified updates:** automatic updates query only the pinned `guieDSM/Vaelis` GitHub repository over HTTPS (with anti-SSRF IP validation) and verify full SHA-256 digests before launching any installer or applying files.

Formal audit reports are published in [docs/security/](docs/security/).

## Reporting a Vulnerability

Please **do not** open a public issue for security vulnerabilities.
Use GitHub Security Advisories (**Security → Advisories → Report a vulnerability**) on [`guieDSM/Vaelis`](https://github.com/guieDSM/Vaelis/security/advisories/new) with reproduction steps and affected version.
