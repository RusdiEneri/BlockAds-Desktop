//! BlockAds Desktop, Rust core.
//!
//! The crate is split so every subsystem stays testable without a window:
//! `dns` talks wire format, `filter` decides, `upstream` resolves, `storage`
//! persists, `app` wires them together for the Tauri layer.

pub mod app;
pub mod app_lookup;
pub mod catalog;
pub mod dns;
pub mod filter;
pub mod firewall;
pub mod platform;
pub mod storage;
pub mod upstream;
pub mod util;
pub mod wintun_vpn;

/// Errors that can travel to the UI. Kept as `String` on purpose: the frontend
/// renders the message verbatim and never branches on error codes.
pub type Result<T> = std::result::Result<T, String>;
