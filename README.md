# brickrail-2

Train control software, aimed at LEGO PoweredUp hubs running [pybricks](https://pybricks.com) firmware.

## History and relationship to previous iterations

The project initially started with [brickrail](https://github.com/Novakasa/brickrail) in March of 2021, based on a godot app that talked to the pybricks hubs through a python ble-server. Version 1.0 releaed in January of 2023.

In August of 2023, a rewrite of brickrail was started at [brickrail-rs](https://github.com/Novakasa/brickrail-rs), completely written in rust with a custom rust implementation of the pybricks protocol. The app was ran in the bevy game engine.

This project grew out of brickrail-rs in May 2026 with a new approach for the general architecture of the software, to allow for a client model with remote views/control of the central autoritative daemon. Initially started still using bevy, but dropped relatively quickly in favor of a think react wrapper of a central pure rust core.
This third iterations profits from a clear view of the full set of requirements from the beginning, allowing for a quite robust domain model that is built for complex features like shared switch motors between multiple switches, multiple hubs per train, broadcast-based transport and a much smarter planner. The project also aims to be much more user-friendly with much care taken for UX concerns.
