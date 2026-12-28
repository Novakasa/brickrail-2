# brickrail-2

A layout editor and train-control simulation for LEGO train layouts.

<!-- driftless v6 -->
This directory is **the design**: the living, high-level description of the
system as agreed, which also defines the project's terms. Below, the systems
and how they fit together — one sentence and a link each; each system's design
is a file beside this one. Design changes edit it, code changes never do;
rewrite, never append. Spec: `driftless:design`.
<!-- /driftless -->

## Systems

- **Architecture** — a core of pure components embedded by native and browser
  hosts, one web UI, and the kinds of state, modes, layout store, commands and
  events that connect them. ([architecture.md](architecture.md))
- **Layout** — the grid of cells and layers, tracks and their orientations,
  the connections and the switches they form, the logical graph that
  pathfinding works on, the trains, destinations and strategies that run on
  the layout, and the hubs, motors and sensors bound to it.
  ([layout.md](layout.md))
- **Layout editing** — layout commands resolved into primitive layout changes,
  the editor that holds the authoritative layout and its history, and the
  mirrors that follow it. ([editing.md](editing.md))
- **Interaction** — subjects and the handles that stand for them, picking,
  the selection and its context, hover and highlights, gestures, and the
  actions, fields, inspector and inventory that offer what can be done. ([interaction.md](interaction.md))
- **Train simulation** — moves trains safely across a layout: markers, blocks
  and legs; the leg queue, locking and planning; switch positions and the
  emergency stop. ([train-simulation.md](train-simulation.md))
- **Train drivers** — carry out the simulation's legs on a train: the driver
  interface and behavior, the virtual driver, and the hub driver with what it
  tells a train's pilot hub and puppet hubs. ([drivers.md](drivers.md))
- **Hubs** — reaching the hardware: the hardware component and its transport,
  hub programs, hardware state and when a hub is ready, the protocol between
  host and hub, which is state that both sides repeat, and the puppet hubs
  that move pulse motors. ([hubs.md](hubs.md))
- **Planner** — chooses the legs to commit for all trains together: the
  pass, the search over where every train stands, its costs, and the
  solution that commits come from. ([planner.md](planner.md))
- **Testing** — boundary tests on the pure core through fixtures and
  in-memory harnesses, the invariants checked between inputs, and the
  scenarios, soak runs and generated inputs that drive them.
  ([testing.md](testing.md))
