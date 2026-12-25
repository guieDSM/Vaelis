## Summary

- What changed and why?

## Verification

- [ ] `cargo fmt --all -- --check` (`rust-core` & `rust-ui`)
- [ ] `cargo clippy --locked --workspace --all-targets -- -D warnings`
- [ ] `cargo test --locked` (`rust-core` & `rust-ui`)
- [ ] Updated IPC schemas if commands/events changed (`schema --check ../docs/contracts`)
- [ ] Preserved `#![forbid(unsafe_code)]`, RU/EN localization, and zero idle CPU in tray
