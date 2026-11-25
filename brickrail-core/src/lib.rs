//! The brickrail core: pure components with no I/O, no clock and no async,
//! embedded by hosts (daemon, desktop app, browser). See `docs/design/`.

pub mod driver;
pub mod layout;
pub mod leg_graph;
pub mod primitives;
pub mod route;
pub mod simulation;
pub mod testing;
pub mod time;
pub mod train_position;
pub mod virtual_driver;
