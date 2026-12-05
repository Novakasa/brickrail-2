<!-- driftless v5 -->
# Project Status

Canonical, current source of truth for the state of each topic. **Consult it
when planning; capture new todos and ideas in the Inbox, not in agent memory.**
It's meant to churn; keeping it current is its whole job.

**Topics:** one row per topic in play. `Now` is one present-tense sentence,
rewritten on every touch; `Updated` is stamped today on every touch.
Statuses: `active` · `blocked` · `deferred` · `idea` — a topic that ships or
resolves leaves the table.
**Inbox:** append-only — a row is appended, promoted (to a topic row or a
draft RFC), or removed, never edited. Links point at the design
(`docs/design/`) and the frozen RFCs and ADRs; how-to guides stay in `docs/`.
Full rules: the `driftless:conventions` skill.
<!-- /driftless -->

## Topics

### Now

| Topic | Status | Updated | Now | Links |
|---|---|---|---|---|
| Tech stack reset | active | 2026-11-25 | The core's simulation, state mirror, planner, strategies and virtual driver exist with tests; the hosts and the UI are rebuilt from the design next. | [RFC-0001](rfc/0001-tech-stack-reset.md), [architecture](design/architecture.md) |

### Core

| Topic | Status | Updated | Now | Links |
|---|---|---|---|---|
| Layout model and layout commands | active | 2026-12-05 | Layout changes, command resolution, the editor with its history and a mirror-checking harness land in the core; the catalogue stays at what the design names. | [editing](design/editing.md), [layout](design/layout.md) |
| Editor geometry queries | deferred | 2026-11-24 | Snapping, picking, sections and position interpolation as core queries. | [architecture](design/architecture.md) |
| Simulation (leg queue, position, state events) | active | 2026-11-25 | A pure component takes control commands and marker hits and emits state events and driver instructions; the in-crate harness replays the events into a mirror and checks it. | [train simulation](design/train-simulation.md) |
| Locking and planner | active | 2026-12-04 | The planner acquires a leg's whole footprint before committing it, commits a train's next leg once it has reached Approaching on its front leg, and releases on completion. | [train simulation](design/train-simulation.md) |
| Plans, destinations, strategies | active | 2026-11-25 | Plans are remaining-cost maps over the leg graph; schedule and random strategies assign the next destination after a dwell via the wake deadline. | [train simulation](design/train-simulation.md) |
| Virtual driver | active | 2026-11-25 | Advances a continuous position along a leg's markers at profile speeds, slows before a stop and skips reversal legs. | [train simulation](design/train-simulation.md) |
| Layout and persistent-state files | deferred | 2026-11-24 | Versioned JSON layout file with a sibling state file, owned by the simulation's host. | [architecture](design/architecture.md) |
| Property-based testing | deferred | 2026-11-25 | Hand-built fixtures and an in-memory harness with invariant checks exist; proptest generators go on top of them. | [property-testing](property-testing.md) |

### Hosts and UI

| Topic | Status | Updated | Now | Links |
|---|---|---|---|---|
| Host library and daemon | deferred | 2026-11-24 | Routing, timers, WebSocket, file I/O and UI serving over the core. | [architecture](design/architecture.md) |
| BLE driver | deferred | 2026-11-24 | Pybricks codec in the core, btleplug transport in the host library. | [train simulation](design/train-simulation.md) |
| Desktop app | deferred | 2026-11-24 | Tauri shell with the host library in-process; the first deployment target. | [architecture](design/architecture.md) |
| Web UI | deferred | 2026-11-24 | TypeScript UI over the wasm core: Canvas2D layout, React panels. | [architecture](design/architecture.md) |
| wasm wrapper | deferred | 2026-11-24 | A cdylib exposing mirror, geometry and layout commands with generated TypeScript types. | [architecture](design/architecture.md) |
| Dev shell | deferred | 2026-11-24 | Rust with the wasm32 target and Node are in; wasm-bindgen-cli and Tauri build deps follow their crates. | |

## Inbox

| Captured | Item | Topic |
|---|---|---|
| 2026-10-10 | Exact scope of persistent state: just train block positions, or more? | Layout and persistent-state files |
| 2026-10-10 | Controlled time mode for pause, slow-mo, stepping, and deterministic replay | Host library and daemon |
| 2026-10-10 | Evaluate the handwritten Rust Pybricks protocol implementation from the previous rewrite: reuse or redo? | BLE driver |
| 2026-11-24 | Event recording switch: dump state events to a file for replay and debugging | Host library and daemon |
| 2026-11-24 | Ordered maps or a fixed hasher in the core so replays are deterministic | Simulation (leg queue, position, state events) |
| 2026-11-24 | Native app as a remote client of a daemon | Desktop app |
| 2026-11-24 | Daemon discovery by mDNS, or a printed URL and QR code at startup | Host library and daemon |
| 2026-11-25 | The planner commits any free leg that reduces the remaining cost, so it may reverse in place rather than wait for a held direct route; a cost bound for alternatives and the fixed reversal cost of ten tracks are open | Plans, destinations, strategies |
| 2026-11-25 | Two trains with mutually blocked destinations deadlock head to head; detection and re-planning are open | Plans, destinations, strategies |
| 2026-11-25 | Destinations, plans and strategies are planner state outside the mirror, so clients cannot see them; state events or a snapshot extension | Simulation (leg queue, position, state events) |
| 2026-11-25 | The textual forms of track and block IDs are the carried Debug forms with arrows; choose file-friendly IDs with the layout file format | Layout and persistent-state files |
| 2026-11-25 | Marker hits carry only the train; hub-side safety events such as a colour mismatch need an input of their own | BLE driver |
| 2026-11-26 | Reversal inside a block is a leg from a logical block to its reversed twin carrying the enter marker twice at the same position; the second detection, the marker seen again on the way out, completes it. The design does not describe in-block reversal | Simulation (leg queue, position, state events) |
| 2026-12-04 | Switches exist only as connection fan-out: no switch hardware configuration in the layout, no switch instruction in the driver, nothing for the editor to expose | Layout model and layout commands |
| 2026-12-04 | Persistent state keys train positions by block ID, which edits re-key or remove; what happens to it when the layout changes is open | Layout and persistent-state files |
| 2026-12-04 | The editing design has no RFC beside it; the rejected alternatives (snapshot undo, diff-based sync, state events for layout) are recorded nowhere | Layout model and layout commands |
| 2026-12-05 | Marker positions in route.rs use a per-track length with quarter-circle curves; replace it with centre-to-centre connection lengths per the layout design | Editor geometry queries |
| 2026-12-05 | Throwaway canvas over the editor, before the real web UI, to learn the gestures, their granularity and what a preview has to return | Layout model and layout commands |
| 2026-12-05 | Grow the command catalogue from what the throwaway canvas teaches, one command and its boundary tests at a time, never speculatively | Layout model and layout commands |
| 2026-12-05 | Random command sequences over the fixtures checking mirror equality, undo as identity and layout validity, once proptest generators exist | Property-based testing |
| 2026-12-05 | The train simulation design says endpoint markers are removed with the block; the editing design only sets them where none sit. Pick one | Layout model and layout commands |
| 2026-12-05 | Removing the marker on a block endpoint cascades to removing the block, by the editing design's rule; whether that is the right gesture is for the canvas | Layout model and layout commands |
| 2026-12-05 | Destinations and strategies became layout entities and layout edits the simulation can take continue in control mode; this landed in the design without an RFC, and the reasoning (one layout over a split document, the simulation owning which changes it takes, the host-side gate as two queries) is recorded nowhere | Layout model and layout commands |
