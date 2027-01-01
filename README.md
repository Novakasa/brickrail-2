# Brickrail 2

## Overview
Train control software, aimed at LEGO PoweredUp hubs running [Pybricks](https://pybricks.com) firmware.

The control model involving dedicated blocks is inspired by [Rocrail](https://www.rocrail-wiki.net/).

Colored markers on the tracks delimit blocks and mark other milestones along a train's leg.
The markers are detected by LEGO color sensors mounted on the trains.
Brickrail can then safely determine the location of each train and avoid collisions.

Brickrail provides mechanisms to set high-level strategies for trains, like schedules or random destination selection.
A global planner then smartly avoids collisions and deadlocks, optimizing for each train's travel duration, including time spent waiting for shared tracks to be free.

The Brickrail app allows users to intuitively mirror their physical layout and control their trains and switches.
Multiple devices can edit or control a shared layout concurrently.

## Minimal hardware requirements
To operate a minimal layout with motorized switches, you'll need:
- One system with a Bluetooth radio (BLE) capable of running the Brickrail daemon
- A modern web browser
- For each train
  - one LEGO Bluetooth hub (e.g. 88009 City hub, comes with motorized train sets)
  - one PoweredUp-compatible motor (e.g. 88011 Train motor, comes with motorized train sets)
  - one PoweredUp-compatible color sensor (e.g. 88007 Color & Distance Sensor, or 45605 SPIKE/Education Color sensor)
- For each motorized switch point
  - one PoweredUp-compatible motor (e.g. Technic Large Motor 88013)
- At least one stationary hub to plug the switch motors into (e.g. 88012 Technic hub, or 88009 City hub)
  - The number of stationary hubs needed depends on the number of switches, the number of ports on your hubs, and the distances between switches (limited cable lengths)

## History and relationship to previous iterations

### Original project
The project initially started with [brickrail](https://github.com/Novakasa/brickrail) in March of 2021, based on a Godot app that talked to the Pybricks hubs through a python BLE server. Version 1.0 was released in January of 2023.

### Rust rewrite
In August of 2023, a rewrite of brickrail was started at [brickrail-rs](https://github.com/Novakasa/brickrail-rs), completely written in Rust with a custom Rust implementation of the Pybricks protocol. The used the Bevy game engine.

### Brickrail 2
This iteration grew out of brickrail-rs in May 2026 with a new approach for the general architecture of the software, to allow for a client model with remote views/control of the central authoritative daemon. Initially used Bevy. Bevy was dropped relatively quickly in favor of a thin React wrapper over a central pure Rust core.
This third iteration benefits from a clear view of the full set of requirements from the beginning, allowing for a quite robust domain model that is built for complex features like shared switch motors between multiple switches, multiple hubs per train, broadcast-based transport and a much smarter planner. The project also aims to be much more user-friendly with much care taken over UX concerns.

### Added features compared to Brickrail 1.0
- Much more flexible train control with a new `Strategies` and `Destinations` concept
- Smart global planner for trains that avoids deadlocks wherever possible and penalizes individual trains' detours globally
- Modular architecture with multiple forms of deployment:
  - standalone browser application (Web Bluetooth might be added later)
  - headless daemon that hosts a web interface
  - single Tauri app with GUI window and daemon in one binary, still hosts the daemon for additional clients
- One layout can be edited and controlled from multiple devices simultaneously
- Switch motors are individually locked, allowing for shared motors between multiple switches with arbitrary mapping while avoiding train conflicts
- Highly improved general UX for creating and controlling the layout
  - reimagined track building UX with more intuitive user feedback
  - unified control scheme that works well with mouse, touchpad and touchscreen.
  - perfect Undo/Redo
  - layout switcher
  - layout inventory with useful overviews
  - better visualization of detailed train state and intentions
  - simpler block concept that merges direction-dependence for the user
  - reverse entry marker concept is gone. Train orientation complexity automatically handled based on the markers that are available.
  - simpler model for defining train speeds during legs with block passthrough speeds. Automatically considers train orientation.
- Much improved code architecture robustness using pure components that are testable without side-effects
- More robust transport protocols to hub programs
- Robust testing at multiple boundaries
