//! System integration with recoverable ownership of network settings.

mod files;
mod network;
mod probe;
mod process;
mod sockets;
pub use probe::ProbeInterface;
pub use sockets::{owns_listener, owns_listeners};

#[cfg(windows)]
#[path = "windows/mod.rs"]
mod os;
#[cfg(unix)]
#[path = "unix.rs"]
mod os;

pub use files::{
    RunDir, StateDir, check_dir, checked_database, checked_file, default_base, read_endpoint,
};
pub use network::{Network, NetworkPlan, Recovery};
pub use os::{default_interface, device_info, dns_supported, privileged, proxy_supported};
pub use process::{ProcessGroup, Usage, configure_command, require_pipes, usage};

/// Stable local device metadata used only when a subscription explicitly opts
/// into HWID or requests it via `x-hwid-not-supported: true`.
#[derive(Clone)]
pub struct DeviceInfo {
    pub hwid: vaelis_model::Secret,
    pub os: String,
    pub os_version: String,
    pub model: String,
}
