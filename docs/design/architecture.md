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
- the virtual driver;
- the [session](#the-session), which holds the editor, the simulation and the
  virtual drivers of one open layout and routes between them;
- the codec for the hub protocol.

A **host** is a program that embeds some of the core's components, passes
them time and performs all I/O: external happenings become core inputs, core
outputs go to their consumers. A host that owns a layout embeds a session; a
client embeds the mirrors and interaction. Three hosts exist: the daemon,
the desktop app's native side (the same code as the daemon, in one process),
and the browser, which loads the core as WebAssembly. Bluetooth to the hubs is
owned by the native hosts, in-process.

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

## Layout, state and modes

The **layout** is everything the user authors: the [model of the physical
track](layout.md), tracks, connections, switches, markers and blocks, and the
trains, destinations and strategies that run on it. Its stored form is a
single human-readable, versioned document.

**Persistent state** is what is true on the table from one run to the next
that the layout does not say: where each train stands and how each switch is
set. It is kept with its layout: a cache, not a save file.

**Control state** is the simulation's runtime state, such as where each train
stands, what it has committed to and how each switch is set. It lives inside
the simulation and is created fresh when control mode
begins, each placed train standing where persistent state recorded it or else
in its [home block](train-simulation.md), each switch set as recorded or else
to its default branch.

The control state control would begin with is the **resting state**. It is
what edit mode shows of the trains and the switches, by the queries that show
control state, and a client derives it from the layout and persistent state.

The application is in one of two modes. In **edit mode** the user changes the
layout through layout commands and no simulation runs. In **control mode** the
simulation runs on the layout; the user issues control commands and watches
state events arrive. The layout may still change while control runs, but only
by changes the simulation can take: it holds a mirror of the layout, is asked
before any change is applied, and takes each accepted change as an input.
Which changes it takes, and how an edit flows in control mode, are in the
[editing design](editing.md).

Control mode begins and ends by command. It begins only while every hub the
layout needs is available, and a command ends it only while every train a
hub drives stands. A train driven virtually may be driving: it is recorded
as standing where its committed legs end, a block it holds. An
[emergency stop](train-simulation.md#emergency-stop) ends control too, and
waits for no train. So persistent state says where each train is when
control ends, as well as it is known.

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
with a response.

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

The **session** is the core component that holds one layout while it is open:
the editor, the persistent state and, in control mode, the simulation and the
virtual drivers. Its inputs are commands, marker hits from hubs and the
current time; its outputs are layout changes, state events, driver
instructions for hubs and the time it next wants to be woken.

What lies between is the session's own. It gates commands by mode, begins and
ends control, and carries an edit made in control mode through the editor and
the simulation. It routes each driver instruction to the train's driver, a
virtual driver it holds or a hub behind its host, and each marker hit back;
the simulation does not know which it is talking to.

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
