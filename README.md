# brickrail-2

Train control software, aimed at LEGO PoweredUp hubs running [pybricks](https://pybricks.com) firmware.

## History and relationship to previous iterations

The project initially started with [brickrail](https://github.com/Novakasa/brickrail) in March of 2021, based on a godot app that talked to the pybricks hubs through a python ble-server. Version 1.0 releaed in January of 2023.

In August of 2023, a rewrite of brickrail was started at [brickrail-rs](https://github.com/Novakasa/brickrail-rs), completely written in rust with a custom rust implementation of the pybricks protocol. The app was ran in the bevy game engine.

This project grew out of brickrail-rs in May 2026 with a new approach for the general architecture of the software, to allow for a client model with remote views/control of the central autoritative daemon. Initially started still using bevy, but dropped relatively quickly in favor of a think react wrapper of a central pure rust core.
This third iterations profits from a clear view of the full set of requirements from the beginning, allowing for a quite robust domain model that is built for complex features like shared switch motors between multiple switches, multiple hubs per train, broadcast-based transport and a much smarter planner. The project also aims to be much more user-friendly with much care taken for UX concerns.

### Added features compared to brickrail 1.0
- Much more flexible train control with a new `Strategies` and `Destinations` concept
- Smart global planner for trains that avoids deadlocks wherever possible and penalizes individual trains' detours globally
- Modular architecture with multiple forms of deployment:
  - standalone browser application (web bluetooth might be added later)
  - headless daemon that hosts a web interface
  - single tauri app with gui window and daemon in one binary, still hosts the daemon for additional clients
- Switch motors are individually locked, allowing for shared motors between multiple switches with arbitrary mapping while avoiding train conflicts
- Highly improved general UX for creating and controlling the layout
  - reimagined track building UX with more intuitive user feedback
  - unified control scheme that works well with mouse, touchpad and touch-screen.
  - perfect Undo/Redo
  - layout switcher
  - layout inventory with useful overviews
  - better visualization of detailed train state and intentions
  - simpler block concept that merges direction-dependence for the user
  - reverse entry marker concept gone. Train orientation complexity automatically handled based on the markers that are available.
  - simpler model for defining train speeds during legs with block passthrough speeds. Automatically considers train orientation.
- Much improved code architecture robustness using pure components that are testable without side-effects
- More robust transport protocols to hub programs
- Robust testing at multiple boundaries
