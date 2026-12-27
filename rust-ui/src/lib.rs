//! State, protocol and desktop views of Vaelis.
#![forbid(unsafe_code)]
mod app;
pub use app::run;
pub mod app_icon;
pub mod core_client;
pub mod design;
pub mod files;
pub mod forms;
pub mod i18n;
pub mod journal;
pub mod model;
pub mod platform;
pub mod preferences;
pub mod routes;
pub mod search;
pub mod server_label;
pub mod state;
pub mod updater;
pub mod validation;
