# Architecture

brickrail-2 is a library of pure components, the core, embedded by a few
programs, the hosts, and driven by one web UI. This file describes how those
parts fit; the [train simulation](train-simulation.md) describes what the
simulation does.

## Core and hosts

The **core** is a library of pure components: none has a clock, performs I/O,
or knows what sits on the other side of its inputs and outputs. It compiles to
WebAssembly as readily as to native code. Its components:

- the layout model, and the [editor](editing.md) that resolves layout
  commands into layout changes and keeps the history that undoes them;
- [interaction](interaction.md): interaction state with what every input
  does to it, and the queries behind it, such as picking and the selection
  context;
- the **simulation**: the behaviour that moves trains, as described in the
  train simulation design;
- the **state mirror**: simulation state together with the one function that
  applies a state event to it;
- the [virtual driver](drivers.md#virtual-driver);
- the [hardware component](hubs.md), which owns
  [hardware state](#layout-and-state): it keeps the layout's hardware ready
  to drive, and holds the [hub drivers](drivers.md#hub-driver);
- the [session](#the-session), which holds the editor, the simulation, the
  virtual drivers and the hardware component of one open layout and routes
  between them.

A **host** is a program that embeds some of the core's components, passes them
time and performs all I/O: external happenings become core inputs, core
outputs go to their consumers. A host that owns a layout embeds a session; a
client embeds the mirrors and interaction. The **daemon** is the native host:
it owns a layout and serves the UI and the client socket. The browser is a
host too, and loads the core as WebAssembly. The radio that reaches the
hardware is I/O like any other: the host runs it as the session's
[transport](hubs.md#the-hardware-component) and relays bytes between it and
the session. A host without a radio, such as the browser, has no transport.

The daemon is the host library behind a command line. The **desktop app** is
the daemon with a window: the same library behind the same command line, and
a webview that is one more client of it. The browser reaches the core through
a thin WebAssembly wrapper. Arrows point at what is depended on; the dashed
edge is the host library carrying the built UI it serves.

```mermaid
flowchart TD
    daemon[Daemon<br/>brickrail-daemon] --> host
    app[Desktop app<br/>brickrail-app] --> host
    host[Host library<br/>brickrail-host] --> core
    host -. carries .-> web
    web[Web UI<br/>web/] --> wasm
    wasm[WebAssembly wrapper<br/>brickrail-wasm] --> core
    core[Core<br/>brickrail-core]
```

## Layout and state

Four things are held about a layout. They differ in what they describe, in
the component that owns them and in how long they last.

| | Describes | Owned by | Lasts |
|---|---|---|---|
| Layout | what the user authors | the editor | stored; saved by the user |
| Control state | what the simulation is doing | the simulation | one run |
| Persistent state | what is known of the table | the session | stored; across runs |
| Hardware state | what is known of the hardware | the hardware component | while the layout is open; never stored |

The **layout** is everything the user authors: the [model of the physical
track](layout.md), tracks, connections, switches, markers and blocks, the
trains, destinations and strategies that run on it, and the hardware bound to
it. Its stored form is a single human-readable, versioned document.

**Control state** is the runtime state of the simulation, such as the train
positions, each train's commitments and the state of each
[accessory](layout.md#hubs-and-what-they-drive). It lives inside the
simulation and is new every time control mode begins.

**Persistent state** is what the session knows of the table across runs. It
holds the part of control state that stays true on the table: the position
of each train, the state of each accessory and the
[notices](train-simulation.md#notices) that are about the table. It also
holds whether the
layout is **virtual only**: detached from the table, so that every
[run](#modes-and-runs) is a virtual one and what persistent state holds is
no longer about the table. It is stored with its layout, and it is a cache,
not a save file.
When control begins, a placed train takes its position from persistent state,
and stands in its [home block](train-simulation.md) when none is recorded. An
accessory takes its state from persistent state, and is
[unknown](train-simulation.md#switch-positions) when none is recorded. The
notices that persistent state holds stand in the new control state.

**Hardware state** is what is known of the hardware the layout
[binds](layout.md#hubs-and-what-they-drive): how far it is toward being
[ready](hubs.md#hardware-state) to drive. With it goes what
[discovery](hubs.md#hardware-state) has heard of the hubs within reach. The
hardware is physical and stays as it is whatever the application does, so
hardware state lasts as long as the layout is open and no mode changes it.

The control state control would begin with is the **resting state**. It is
what edit mode shows of the trains and the switches, by the queries that show
control state, and a client derives it from the layout and persistent state.

## Modes and runs

The application is in one of three modes. In **edit mode** the user changes
the layout through layout commands and no simulation runs. In **control mode**
the simulation runs on the layout; the user issues control commands and
watches state events arrive. In **connecting mode** the session waits for the
hardware of a real run to become ready: no simulation runs and the layout
does not change. The layout may still change while control runs, but only
by changes the simulation can take: it holds a mirror of the layout, is asked
before any change is applied, and takes each accepted change as an input.
Which changes it takes, and how an edit flows in control mode, are in the
[editing design](editing.md).

Control mode begins with a command and ends with a command. A **run** is one
stretch of control mode, from its beginning to its end. A run is real or
virtual: it is real unless the layout is
[virtual only](#layout-and-state) or the host has no transport.

A **real run** drives the hardware that the layout
[binds](layout.md#hubs-and-what-they-drive): a train whose sensor is bound
and a bound accessory are moved by hardware. Trains and accessories without a
binding are virtual in the same run. A real run begins only when all the
hardware the layout binds is [ready](hubs.md#hardware-state). When it is not,
the command that begins control puts the session in connecting mode: the
hardware component makes the bound hardware ready, and control begins by
itself once it is. The command that ends control ends
connecting mode too, back to edit mode. As a real run begins, the hardware is
told the state of each bound accessory.

A **virtual run** drives no hardware: it ignores the bindings and needs no
hardware to be ready.

A run ends by command only when every train that hardware drives stands.
Given while one of them is moving, the command that ends control stops the
trains instead: every strategy is paused and every plan dropped, so each
train comes to a stand where its committed legs end, and control ends by
itself once the trains that hardware drives stand. Until then nothing sends
a train on, and the command that begins control lets the run go on after
all. A virtual train may be moving when control ends: the position recorded
for it is the end of its committed legs, a block it holds. An
[emergency stop](train-simulation.md#emergency-stop) ends control too, and
does not wait for the trains to stand. So when control ends, persistent state
holds each train's position as far as it is known.

In edit mode the user can say where a train stands on the table: the train is
**relocated**, a change to persistent state alone that leaves the layout as it
is. It is accepted where control, beginning then, would accept the same of a
standing train. Whether the layout is virtual only is set the same way, by a
command of its own in edit mode.

## The layout store

The host that embeds the session keeps the **layout store**: the named
layouts it knows, each with its persistent state. Where the store lives is
the host's own: a folder of layout documents among the user's data for the
daemon, the browser's storage in the browser. The UI knows layouts by name
only: it manages them through the host and draws the picker itself. A host
has one layout open at a time, the one its session holds, and opens another
only in edit mode.

The store holds two copies of the open layout. The **working copy** is the
layout as the session holds it, written with its persistent state whenever
either changes, so a host that restarts opens what was last on screen. The
**saved copy** changes only when the user saves, which makes the working copy
the saved one. **Reverting** discards the working copy and opens the saved
copy again, in edit mode only. A working copy that differs from its saved
copy shows in the UI as unsaved changes; with several clients on one host
they are the layout's, whoever made them.

**Export** hands the user a layout as a file and **import** adds a layout to
the store from one. The file crosses where the UI runs: a download and an
upload in a browser, the system's file dialogs in the desktop app. It holds
the layout alone, in its stored form.

## Commands, events and time

A **command** is the only way anything outside the core changes core state,
whether it comes from the UI, a script or a test. A [layout
command](editing.md) edits the layout and is undoable; in control mode it is
accepted only when the simulation can take its changes. A **control command**
asks the simulation for something, is valid in control mode, and is answered
with a response. A **hub command** asks the hardware component for
something, such as [preparing](hubs.md#hardware-state) a hub, and is valid
in every mode. On a host without a transport a hub command is rejected.

A **mirror** is a piece of state together with the one function that applies
its change stream, and nothing else: any holder that applies the same stream
holds the same state. The layout, simulation state and hardware state each
have one: the [layout mirror](editing.md) fed by layout changes, the state
mirror fed by state events and the
[hardware mirror](hubs.md#hardware-state) fed by the changes of hardware
state.

The simulation's inputs are control commands, marker hits and, while control
runs, the layout changes it has accepted; its outputs are
state events and driver instructions. A **state event** describes a resulting
change to simulation state, not its cause: the simulation decides what
happens, the event describes the outcome, and applying it is a mechanical
update that needs no knowledge of simulation behaviour. Events name trains,
blocks and tracks by their IDs, so they can be serialized and applied wherever
the state is held. The simulation changes its state only by applying the
events it emits through its own state mirror, so any holder of a mirror that
applies the same events holds the same state. Clients therefore embed a
mirror and run no simulation behaviour.

Time enters the simulation only as the current time carried on each input.
The simulation may ask to be woken at a deadline; it is never shown a clock.

## The session

The **session** is the core component that holds one layout for as long as it
is open. It always holds the editor and the
[hardware component](hubs.md). In edit mode and in connecting mode it holds
persistent state; in control mode it holds the simulation and the virtual
drivers, and persistent state is read from control state. Its inputs are
commands, what the host's transport did or heard and the current time. Its
outputs are layout changes, state events, changes of hardware state, requests
to the transport and the time at which it next wants to be woken. Everything
between those inputs and outputs is internal to the session.

The session gates commands by mode, begins and ends control, and passes an
edit made in control mode through the editor and the simulation. After every
edit it hands the layout to the hardware component, which follows it. It
routes each driver instruction to the [driver](drivers.md) of the train it is
for, and each marker hit to the simulation. A train's driver is either a
virtual driver, which the session holds, or a hub driver, which the hardware
component holds; the simulation does not know which kind it is.

Hardware state belongs to no run, so the hardware component sits beside the
simulation in the session, not inside a run. The session asks three things
of it: that the bound hardware be made ready, the driver instructions of the
trains that hardware drives, and the state each bound accessory is to be in.
It learns four from it: whether the bound hardware is ready, marker hits,
[faults](drivers.md#pilot-hub-protocol) and that hardware
[dropped out of ready](hubs.md#hardware-state). Toward the simulation all of
this names trains and accessories; a hub, a port or a protocol is never named
to it. In
a real run a fault or hardware that dropped out of ready leads to an
[emergency stop](train-simulation.md#emergency-stop).

The session brings what it holds up to the time on an input before handling
it, delivering each marker hit and each deadline at the instant it falls, in
order. How often its host calls changes nothing about what happens.

The session keeps persistent state current from the state events that move a
train or set a switch, and tells its host when it has changed; the host
writes it to the [layout store](#the-layout-store). Persistent state outlives
control mode, so control that begins again finds trains and switches as they
were left. Clients hold persistent state for edit mode only: the session
sends it as control ends and whenever it changes after.

## Deployments

- **Daemon and remote client**: the daemon runs by the layout and serves the
  UI over the local network; any browser on the network is a client. One URL,
  no accounts, no encryption.
- **Desktop app**: the daemon and a client of it in one program on the
  machine by the layout. It is configured as the daemon is, keeps the same
  layout store and serves the network alike, so a browser can join the layout
  it shows. The first target.
- **Browser only**: the browser hosts the whole core and runs virtual trains
  without any daemon.

A client and its host's session exchange commands, layout changes, state
events and responses over a single socket. On connect the client receives a
snapshot of the layout, of persistent state, of simulation state and of
hardware state, then the live stream. The daemon carries the built UI inside
it, so the UI and the host it talks to always ship as one build and the
socket's protocol is not versioned; only the stored form of a layout is.

## The UI

One UI codebase runs in the browser and inside the desktop app. It holds
**interaction state**: the selection, hover, and the gesture or request in
progress. The core defines that state and what every input does to it, as
the [interaction](interaction.md) design says; the UI holds the value, hands
it what the user does and sends the commands it gives. Everything the UI
shows comes from the core: layout and simulation state as views, what
interaction state adds to them, train positions already interpolated. It
writes only through commands; an edit in progress accumulates in interaction
state and flushes as one command. It makes no assumptions that would bind it
to a desktop, such as a
mouse with hover, so that touch devices and browser-direct hardware control
remain open.
