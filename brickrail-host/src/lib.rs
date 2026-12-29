//! The native host library: performs the I/O the core asks for. See "Core
//! and hosts" in `docs/design/architecture.md`.

pub mod ble;
pub mod daemon;
pub mod hardware;
pub mod layout_host;
pub mod record;
pub mod server;
pub mod store;
pub mod web_ui;
