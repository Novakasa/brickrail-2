//! The brickrail core: pure components with no I/O, no clock and no async,
//! embedded by hosts (daemon, desktop app, browser). See `docs/design/`.

pub mod client_protocol;
pub mod control_view;
pub mod driver;
pub mod editing;
pub mod geometry;
pub mod hardware;
pub mod interaction;
pub mod layout;
pub mod leg_graph;
pub mod leg_progress;
pub mod persistent;
pub mod primitives;
pub mod route;
pub mod session;
pub mod simulation;
pub mod stored;
pub mod testing;
pub mod time;
pub mod virtual_driver;
