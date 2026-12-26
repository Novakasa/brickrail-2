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
- the [session](#the-session), which holds the editor, the simulation and the
  virtual drivers of one open layout and routes between them;
- the [hubs component](hubs.md), which owns
  [hardware state](#layout-and-state): it keeps the layout's hubs connected
  and running their programs, and holds the
  [hub drivers](drivers.md#hub-driver).

A **host** is a program that embeds some of the core's components, passes them
time and performs all I/O: external happenings become core inputs, core
outputs go to their consumers. A host that owns a layout embeds a session; a
client embeds the mirrors and interaction. Three hosts exist: the daemon, the
desktop app's native side (the same code as the daemon, in one process), and
the browser, which loads the core as WebAssembly. The radio that reaches the
hubs is I/O like any other: the host runs it and relays bytes between it and
the hubs component.

The daemon and the desktop app share one host library; the browser reaches
the core through a thin WebAssembly wrapper. Arrows point at what is depended
on; the dashed edge is the desktop app bundling the built UI into its webview.

```mermaid
flowchart TD
    daemon[Daemon<br/>brickrail-daemon] --> host
    app[Desktop app, native side<br/>brickrail-app] --> host
    app -. bundles .-> web
    host[Host library<br/>brickrail-host] --> core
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
| Persistent state | where things stand on the table | the session | stored; across runs |
| Control state | what the simulation is doing | the simulation | one run |
| Hardware state | what is known of the hubs | the hubs component | while the layout is open; never stored |

The **layout** is everything the user authors: the [model of the physical
track](layout.md), tracks, connections, switches, markers and blocks, the
trains, destinations and strategies that run on it, and the hardware bound to
it. Its stored form is a single human-readable, versioned document.

**Persistent state** is what stays true on the table across runs and is not
in the layout: the position of each train and the state of each
[pulse motor](layout.md#hubs-and-what-they-drive). The switch settings follow
from the pulse motor states. Persistent state is stored with its layout. It
is a cache, not a save file.

**Control state** is the runtime state of the simulation, such as the train
positions, each train's commitments and the state of each pulse motor. It
lives inside the simulation and is new every time control mode begins. A
placed train then takes its position from persistent state, and stands in its
[home block](train-simulation.md) when none is recorded. A pulse motor takes
its state from persistent state, and is
[unknown](train-simulation.md#switch-positions) when none is recorded. A
pulse motor that a hub moves takes it from hardware state instead.

**Hardware state** is what is known of the hubs. For each hub it holds the
[hub state](hubs.md#hardware-state), which is how far the hub is toward being
ready to drive, and what the hub was last told. What is known of a part bound
to a hub follows from that: a pulse motor is in the state its hub was last
told to put it in. Hardware state belongs to no mode and no run: hubs are
connected and made ready in edit mode as well, and they stay ready when a run
ends.

The control state control would begin with is the **resting state**. It is
what edit mode shows of the trains and the switches, by the queries that show
control state, and a client derives it from the layout and persistent state.

## Modes and runs

The application is in one of two modes. In **edit mode** the user changes the
layout through layout commands and no simulation runs. In **control mode** the
simulation runs on the layout; the user issues control commands and watches
state events arrive. The layout may still change while control runs, but only
by changes the simulation can take: it holds a mirror of the layout, is asked
before any change is applied, and takes each accepted change as an input.
Which changes it takes, and how an edit flows in control mode, are in the
[editing design](editing.md).

Control mode begins with a command and ends with a command. A **run** is one
stretch of control mode, from its beginning to its end. Whether a run is real
or virtual is decided when control begins.

A **real run** drives the hardware that the layout
[binds](layout.md#hubs-and-what-they-drive): a train whose sensor is bound is
driven by its hubs, and a bound pulse motor is moved by its hub. Trains and
pulse motors without a binding are virtual in the same run. A real run can
begin only when every hub with at least one binding is
[ready](hubs.md#hardware-state). Its bound pulse motors begin as hardware
state has them, and only its unbound ones begin from persistent state.

A **virtual run** drives no hardware: it ignores the bindings, needs no hub
and leaves hardware state as it is.

A command can end a run only when every train that hubs drive stands. A
virtual train may be moving when control ends: the position recorded for it
is the end of its committed legs, a block it holds. An
[emergency stop](train-simulation.md#emergency-stop) ends control too, and
does not wait for the trains to stand. So when control ends, persistent state
holds each train's position as far as it is known.

In edit mode the user can say where a train stands on the table: the train is
**relocated**, a change to persistent state alone that leaves the layout as it
is. It is accepted where control, beginning then, would accept the same of a
standing train.

## The layout store

The host that embeds the session keeps the **layout store**: the named
layouts it knows, each with its persistent state. Where the store lives is
the host's own: a folder of layout documents on disk for the daemon and the
desktop app, the browser's storage in the browser. The UI knows layouts by
name only: it manages them through the host and draws the picker itself. A
host has one layout open at a time, the
one its session holds, and opens another only in edit mode.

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
with a response. A **hub command** asks the hubs component for something, such
as connecting a hub, and is valid in edit mode and in control mode.

A **mirror** is a piece of state together with the one function that applies
its change stream, and nothing else: any holder that applies the same stream
holds the same state. The layout and simulation state each have one, the
[layout mirror](editing.md) fed by layout changes and the state mirror fed by
state events.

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
is open. It always holds the editor and persistent state; it holds the
simulation and the virtual drivers in control mode only. Its inputs are
commands, what the hubs component reports and the current time. Its outputs
are layout changes, state events, what it asks of the hubs component and the
time at which it next wants to be woken. Everything between those inputs and
outputs is internal to the session.

The session gates commands by mode, begins and ends control, and passes an
edit made in control mode through the editor and the simulation. It routes
each driver instruction to the [driver](drivers.md) of the train it is for,
and each marker hit to the simulation. A train's driver is either a virtual
driver, which the session holds, or a hub driver, which the hubs component
holds; the simulation does not know which kind it is.

The [hubs component](hubs.md) stands outside the session, because hardware
state belongs to no run. The host holds both and relays between them. The
session asks two things of the hubs component: the driver instructions of
the trains that hubs drive, and the state each bound pulse motor is to be in.
The hubs component reports three: marker hits,
[faults](drivers.md#sensor-hub-protocol) and
[lost](hubs.md#hardware-state) hubs. All of this names trains and pulse
motors; a hub, a port or a protocol is never named to the session. In a real
run a fault or a lost hub leads to an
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

- **Desktop app**: UI, simulation and Bluetooth in one program on the machine
  by the layout. The first target.
- **Daemon and remote client**: the daemon runs by the layout and serves the
  UI over the local network; any browser on the network is a client. One URL,
  no accounts, no encryption.
- **Browser only**: the browser hosts the whole core and runs virtual trains
  without any daemon.

A client and its host's session exchange commands, layout changes, state
events and responses over a single socket. On connect the client receives a
snapshot of the layout, of persistent state and of simulation state, then the
live stream. The UI
and the host it talks to always ship as one build, so the socket's protocol
is not versioned; only the stored form of a layout is.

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
