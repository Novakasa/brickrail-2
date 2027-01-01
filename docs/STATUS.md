<!-- driftless v6 -->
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
| Tech stack reset | active | 2026-12-29 | Edit and control mode run in the browser on the session, the daemon hosts the same session natively behind a socket, and the desktop app is that daemon with a window. | [RFC-0001](rfc/0001-tech-stack-reset.md), [architecture](design/architecture.md) |

### Core

| Topic | Status | Updated | Now | Links |
|---|---|---|---|---|
| Layout model and layout commands | active | 2026-12-31 | The layout holds prohibited directions on tracks, which the leg graph leaves out, blocks with a passthrough-only flag per heading and a non-reversible flag, trains with homes and hardware, destinations, strategies, a default strategy, hubs, pulse motors and switch entries with pulse motors and branch mappings, each with commands, cascades and boundary tests; the hardware component reads the hubs and bindings, and the simulation reads the switch entries. | [editing](design/editing.md), [layout](design/layout.md) |
| Editor geometry queries | active | 2026-12-17 | The layout view, handle shapes, picking, the selection context and the control view exist, and so does interaction state with its gestures, actions and requests, under boundary tests; interpolated train positions do not. | [architecture](design/architecture.md), [interaction](design/interaction.md) |
| Simulation (leg queue, position, state events) | active | 2026-12-31 | State events carry all of control state to the mirror, control begins with placed trains seeded from recorded positions or their home blocks and pulse motors in their recorded states, and switch positions follow from the pulse motor states. | [train simulation](design/train-simulation.md), [editing](design/editing.md) |
| Locking and planner | active | 2026-12-31 | A pass runs the joint search of the planner design, without a bound, and commits each ready train's first move from its solution unless it needs a held pulse motor in its other state, which the search counts as a conflict between legs; a reversal costs one track of travel and a penalty of nine. | [planner](design/planner.md), [train simulation](design/train-simulation.md) |
| Plans, destinations, strategies | active | 2026-12-13 | Schedule and random strategies run with dwells, pass over destinations a train cannot reach and fail with a notice when none is left, and trains without a strategy follow the default. | [train simulation](design/train-simulation.md) |
| Session | active | 2026-12-31 | The session runs in the core, under the control harness and, through the wasm wrapper, under the web UI's browser host; it holds the hardware component, hands it the layout after every edit, passes transport requests out and transport events in, begins a real run unless persistent state has the layout virtual only or the host has no transport, and waits in connecting mode until the bound hardware is ready; in a real run it routes the legs of each train whose sensor is bound to that train's hub driver and the hub's marker hits to the simulation, takes the command that ends control while such a train moves as stopping the trains and ends control by itself once they stand, unless control is asked for again, and ends control in an emergency stop on a fault, a lost hub, an unaccounted marker hit or the user's command; an emergency stop leaves notices of its cause and of each train whose position is unverified in persistent state, where they stand in edit mode and in later runs until dismissed; a real run tells the hardware component the pulse motor states as it begins and whenever the simulation sets one, under tests on fake hubs and untried on a real one. | [architecture](design/architecture.md) |
| Virtual driver | active | 2026-12-08 | Advances a continuous position along a leg's markers at profile speeds, slows before a stop and says how long until its next hit. | [drivers](design/drivers.md) |
| Layout and persistent-state files | active | 2026-12-28 | The stored form is in the core; the browser host keeps the layout store in the browser's storage and the host library keeps it as a folder of documents. | [architecture](design/architecture.md) |
| Soak runs and generated inputs | deferred | 2026-12-12 | Fixtures, harnesses, scenario tests and the edit walk exist; the soak run can be built on random strategies over a destination per block, generated inputs wait for a soak failure. | [testing](design/testing.md) |

### Hosts and UI

| Topic | Status | Updated | Now | Links |
|---|---|---|---|---|
| Host library and daemon | active | 2026-12-30 | The host library is the daemon but for its command line: it takes the daemon's options, keeps a folder layout store among the user's data, hosts a session on it and serves the web UI it carries and the client socket on one port, with Bluetooth, fake hubs or no hubs for a transport, a train on a fake hub passing a marker every two seconds while it is driven; ends on ctrl-c, on the signal to terminate or when the program around it asks, by ending a real run in an emergency stop and waiting up to eight seconds for the radio to let go of every hub, under a test on fake hubs and untried on a radio; tried with several browsers editing and running one layout, and never yet with a real hub. | [architecture](design/architecture.md) |
| Hubs | active | 2026-12-31 | The hardware component takes its hubs from a layout, each with the program and configuration its bindings give it, reports each hub's status for the hardware mirror and whether the bound hardware is ready, connects the bound hubs when asked, and discovers the hubs that advertise for ten seconds at a time, untried on a real radio; it brings a City hub from disconnected to ready over btleplug and keeps it there by the hub protocol, under boundary tests on a fake hub and checks on a real one; a puppet hub runs a train motor on a real hub and sets a pulse motor there from states typed into `hubctl puppet`; the pilot hub program drove a train past a red and a blue marker on a real hub once, from legs typed into `hubctl drive`, and takes epochs and legs in the hardware checks with no motor configured; the component holds a hub driver for each train whose sensor is bound, which sends committed legs to the pilot hub, turns its reports into marker hits, faults and lost hubs, sets the speed of the train's motors on puppet hubs and stops all of it with a new epoch, under boundary tests on fake hubs and untried on a real one. | [hubs](design/hubs.md), [drivers](design/drivers.md), [architecture](design/architecture.md), [findings](hubs-findings.md) |
| Desktop app | active | 2026-12-30 | A Tauri window on the daemon it starts in its own process shows the UI on Linux, run from the dev shell with fake hubs; it ends the daemon as it exits and exits when the daemon has ended, which is untried in a window; nothing is packaged and its icon is a stand-in. | [architecture](design/architecture.md) |
| Web UI | active | 2026-12-31 | The UI tells taps from drags, hands them to the core's interaction state, draws what that derives and sends the commands it gives; it still defines how actions show, the fields the inspector edits and the inventory's sections and marks, among them hubs and pulse motors with their bindings, switch entries, each hub's status from the hardware mirror and the checkbox that makes the layout virtual only, with real runs beginning through connecting mode, which lies over the canvas as a dialog of the hubs it waits for; an inventory row shows its subject's status and actions as the inspector does, with a checkbox that leaves the status out, a hub's among them with its hub state, download progress and failure, and a row whose status needs attention is marked and unfolds its section, tried against fake hubs only. | [interaction](design/interaction.md), [architecture](design/architecture.md) |
| wasm wrapper | active | 2026-12-18 | Exposes the session, the mirrors with their views and the interaction, with JSON across and TypeScript declarations derived from the core's types. | [architecture](design/architecture.md) |
| Dev shell | active | 2026-12-29 | Rust with the wasm32 target, Node, wasm-bindgen-cli pinned to the crate version in brickrail-wasm, and the webview libraries the desktop app links against are in. | |

## Inbox

| Captured | Item | Topic |
|---|---|---|
| 2026-10-10 | Controlled time mode for pause, slow-mo, stepping, and deterministic replay | Host library and daemon |
| 2026-11-24 | Event recording switch: dump state events to a file for replay and debugging | Host library and daemon |
| 2026-11-24 | Ordered maps or a fixed hasher in the core so replays are deterministic | Simulation (leg queue, position, state events) |
| 2026-11-24 | Native app as a remote client of a daemon | Desktop app |
| 2026-11-24 | Daemon discovery by mDNS, or a printed URL and QR code at startup | Host library and daemon |
| 2026-12-05 | Marker positions in route.rs use a per-track length with quarter-circle curves; replace it with centre-to-centre connection lengths per the layout design | Editor geometry queries |
| 2026-12-05 | Grow the command catalogue from what the throwaway canvas teaches, one command and its boundary tests at a time, never speculatively | Layout model and layout commands |
| 2026-12-05 | The train simulation design says endpoint markers are removed with the block; the editing design only sets them where none sit. Pick one | Layout model and layout commands |
| 2026-12-05 | Removing the marker on a block endpoint cascades to removing the block, by the editing design's rule; whether that is the right gesture is for the canvas | Layout model and layout commands |
| 2026-12-05 | The planner may reverse in place rather than wait for a held direct route; the fixed reversal cost of ten tracks that weighs this is open | Plans, destinations, strategies |
| 2026-12-05 | In-block reversal, a leg from a logical block to its reversed twin completed by the enter marker seen again on the way out, needs a place in the design | Simulation (leg queue, position, state events) |
| 2026-12-05 | Schedule entries may each gain a departure time, a timetable, which random order cannot carry; schedule and random stay separate policies | Plans, destinations, strategies |
| 2026-12-06 | Progress check in the soak run, every train keeps arriving, once deadlock detection is settled | Soak runs and generated inputs |
| 2026-12-06 | Start soak runs from layouts an edit walk has made, beside the fixtures | Soak runs and generated inputs |
| 2026-12-07 | The wasm module is 640 kB unoptimized; run wasm-opt in the build once size matters | wasm wrapper |
| 2026-12-07 | A drag that leaves a cell by the side it entered lays two unconnected tracks there; whether doubling back should take the earlier track away is open | Web UI |
| 2026-12-07 | The canvas is capped at 3 megapixels because Vivaldi stalled for up to 800 ms per frame presenting a 6.8 megapixel one while the page's own code took 2 ms | Web UI |
| 2026-12-07 | The canvas stall was seen on Chromium 156, hardware-accelerated canvas through ANGLE on OpenGL, Intel Arc with Mesa, Wayland at scale 1.5 | Web UI |
| 2026-12-07 | Whether another browser or GPU backend stalls on a large canvas too, and whether the 3 megapixel cap can rise or go, is open | Web UI |
| 2026-12-07 | A pointer is on a track within a quarter cell of its chord, though the drawn rail's arcs leave the chord near the slots; should picking follow the rail? | Editor geometry queries |
| 2026-12-08 | A wheel event counts as a mouse wheel when it is vertical only and a whole number of 120-unit notches in `wheelDeltaY`, and as a touchpad otherwise | Web UI |
| 2026-12-08 | A mouse with a smooth-scrolling wheel counts as a touchpad and would pan instead of zoom; a setting for it may be needed | Web UI |
| 2026-12-08 | The section a drag selects is the shortest chain between its two ends; where two routes join them, as round a siding, the user cannot pick the other | Web UI |
| 2026-12-08 | Routing a section drag through the tracks the pointer passed is the likely fix for choosing between two routes | Web UI |
| 2026-12-08 | Resizing a block in the web UI is removing and adding it | Web UI |
| 2026-12-08 | A train's colour is derived from its id in the web UI; a colour the user chooses belongs in the train's definition | Web UI |
| 2026-12-08 | A train drawn beside its block can touch a neighbouring block where two tracks run close | Web UI |
| 2026-12-08 | A train beside its block is drawn on the outside of a bend, above straight rail, or left of it where the rail runs upright | Web UI |
| 2026-12-08 | Switches and open ends show only as a highlight; each needs a look of its own to be a target the user can see | Web UI |
| 2026-12-08 | Picking builds every shape anew on each pointer movement; pick against the cached view if it shows in the perf overlay | Editor geometry queries |
| 2026-12-08 | Two open ends facing each other across one slot can become a portal or be joined by a continuous connection; should joining be an action of its own? | Web UI |
| 2026-12-08 | A portal's link line shows only while it is hovered; whether a selected portal, or one a preview adds, should show it too is for the canvas | Web UI |
| 2026-12-08 | Moved tracks join the layout only through a track they land on; whether an end that comes to face an open end beside it should connect to it is open | Layout model and layout commands |
| 2026-12-08 | Moving part of a block removes the block; whether the preview says enough is for the canvas | Layout model and layout commands |
| 2026-12-08 | A moved block that lands on another block or across a switch is dropped without a word; whether the preview says enough is for the canvas | Layout model and layout commands |
| 2026-12-08 | The editor keeps persistent state valid under layout changes, by cascade as home blocks follow; until then a record that no longer fits is dropped | Layout and persistent-state files |
| 2026-12-08 | A control command that pauses every strategy and drops every plan, so trains come to a stand and control can end | Simulation (leg queue, position, state events) |
| 2026-12-08 | Interpolation needs hit times in state, the speed profile in the train definition and a clock offset for remote clients | Editor geometry queries |
| 2026-12-08 | Manual driving for debugging: a paused clock and an action that injects a marker hit for a train, in place of a third driver | Web UI |
| 2026-12-08 | A host that slept long hands the session all that time at once; whether the host caps the catch-up is open | Session |
| 2026-12-08 | A control command cannot be checked beforehand by a client, so a block another train holds is offered and then rejected | Web UI |
| 2026-12-08 | Offer the test fixtures as ready-made layouts in the browser host's store, to try the UI on a built layout | Layout and persistent-state files |
| 2026-12-08 | Unsaved changes, a save and a rename reach only the client that caused them; with several clients on one host the others need to hear of them | Host library and daemon |
| 2026-12-08 | The layout menu asks for names and confirmations through the browser's own dialogs; whether it should have fields of its own is for the panels | Web UI |
| 2026-12-08 | Version 0 of the stored form changes without a migration; the first release fixes version 1 and reads what came before it or says it cannot | Layout and persistent-state files |
| 2026-12-09 | A train sent to a marker shows its destination as the block alone, in the panel and nowhere on the canvas | Web UI |
| 2026-12-09 | The control view gives the blocks a plan leads to and not which way round | Web UI |
| 2026-12-09 | Define all user-facing text in one central place, so agent-written text is easy to replace | Web UI |
| 2026-12-09 | Rethink colours as a theme: everything but trains neutral, in a dark and a light theme, perhaps with a configurable colour bias | Web UI |
| 2026-12-09 | Highlighting and hovering should be more consistent between trains and other elements | Web UI |
| 2026-12-09 | Level crossings as a concept; the physical part rests on a shared pulse motor concept that switches use too | Layout model and layout commands |
| 2026-12-09 | Tooltips on hover in the rendered layout that say which commands are on offer there | Web UI |
| 2026-12-09 | A train's home ring is a button in control mode but looks and hovers as the train; it wants a look of its own, perhaps as its own element | Web UI |
| 2026-12-09 | Edit mode shows the switches as recorded but offers no way to set one there | Web UI |
| 2026-12-10 | A node or cost budget for the joint search, with a result that tells a proven answer from giving up with or without a solution | Locking and planner |
| 2026-12-10 | A positions-only viability search as fallback and cost ceiling for the joint search, if exhausting it proves slow | Locking and planner |
| 2026-12-10 | A fixed price per train for staying unserved, so the joint search stops at a cost bound in place of exhausting | Locking and planner |
| 2026-12-10 | Whether an unserved train raises a notice, and whether waiting on an occupied destination differs from having no joint solution | Locking and planner |
| 2026-12-10 | Strategies publishing an upcoming destination into the plan, so the planner sees that an arrived train will leave | Plans, destinations, strategies |
| 2026-12-10 | A per-train weight for trains held up repeatedly, if the soak run shows one train always yielding | Locking and planner |
| 2026-12-10 | A train left standing in a passthrough-only block, by hand or by a lost connection, needs an answer, perhaps a notice | Simulation (leg queue, position, state events) |
| 2026-12-10 | A passive plan: no destination, but the planner may move the train aside to let others arrive; meant for trains without a strategy of their own | Locking and planner |
| 2026-12-10 | Passive plan, open: which trains are passive (a passive default strategy?), and whether a moved train stays put or drifts back to its home block | Locking and planner |
| 2026-12-12 | Idea: picking a block in a schedule's stop list makes a destination for it and adds the stop, as one batch | Web UI |
| 2026-12-12 | Open: whether an open end and a switch should become one track-end subject | Editor geometry queries |
| 2026-12-12 | A random strategy's seed crosses to the web UI as a JSON number, so one above 2^53 would lose digits when the strategy is edited there | Web UI |
| 2026-12-12 | Hovering a destination or strategy in a panel shows nothing on the canvas, as neither has a canvas handle; whether its blocks should show is open | Web UI |
| 2026-12-12 | The fields and the per-kind descriptions in `web/src/subjects.ts` need no DOM and could be tested against the wasm core | Web UI |
| 2026-12-12 | Rejections and store errors in words of their own; they show as the rejection's JSON or the decoder's message | Web UI |
| 2026-12-13 | Standing conditions that resolve by themselves, derived from simulation state and shown in the notice box as a concept of their own beside notices | Web UI |
| 2026-12-13 | A failed strategy stays failed when it or the layout is edited so that it could run again; whether such an edit should restart it is open | Plans, destinations, strategies |
| 2026-12-15 | A commit sets a switch that an earlier committed leg of the same train may yet come to from its branching side, where a loop leads back to it; whether to keep such legs apart is open | Locking and planner |
| 2026-12-16 | The joint search takes at most 20 states on the fixtures; four trains sent to one block on a 16-block ring take 29,000 states and half a second | Locking and planner |
| 2026-12-16 | A pass runs on every input while an unserved train stands ready, so a search that exhausts is repeated at every marker hit | Locking and planner |
| 2026-12-16 | Two random strategies can draw destinations that no pass serves, together or one at a time, and both trains then stand for good | Plans, destinations, strategies |
| 2026-12-17 | A track's grip lies on its marker where the track has one, and covers it while the track is selected | Web UI |
| 2026-12-17 | A mouse with no middle button has no way to move the view but the keyboard, now that panning is no tool | Web UI |
| 2026-12-17 | The fields, status and marks of a subject are still defined in the web UI; whether they move into the core beside the actions is open | Web UI |
| 2026-12-17 | Every pointer move hands the core an input and reads back all the interaction shows as JSON; what that costs on a large layout is unmeasured | Web UI |
| 2026-12-17 | The core holds how far a candidate's rim reaches and the canvas draws the rim that wide; whether a number that is also a look belongs there is open | Editor geometry queries |
| 2026-12-18 | Rejections, layout changes, state events and the stored states reach the UI declared as unknown; whether to derive their full types is open | wasm wrapper |
| 2026-12-23 | A recovery that drives a hub train stopped between blocks into its block; until then it is put right by hand after an emergency stop | Hubs |
| 2026-12-23 | The sizes of a leg and of the leg window, and how long a silent beat or an overdue status may last, are not settled; the sketch used 1.5 s for both | Hubs |
| 2026-12-23 | One write is 152 bytes and one status 19 bytes on a City hub; other hub types are unmeasured | Hubs |
| 2026-12-23 | Framed stdin is the fallback channel should AppData fail on a hub type | Hubs |
| 2026-12-23 | Whether the user may change configured values, such as a train's speeds or a pulse length, while control runs is open | Hubs |
| 2026-12-23 | Broadcast to puppet hubs from a Pico 2 W on USB serial, to free connections for sensor hubs; measure the latency first, with several train hubs connected | Hubs |
| 2026-12-23 | A puppet hub that only observes a broadcast: how it is started, reports its battery and counts as ready is open | Hubs |
| 2026-12-23 | A switch without motors has no position and is never set; whether a leg may cross it from its branching side, and what the control view shows there, is open | Simulation (leg queue, position, state events) |
| 2026-12-25 | An observing hub is configured over a connection and then let go into a listening hub state that counts as ready by assumption; the user can invalidate it by hand | Hubs |
| 2026-12-25 | A train's puppet motors may be on observing hubs, not only pulse motors | Hubs |
| 2026-12-25 | Over a broadcast the beat must come from the host and be per hub: the broadcaster's radio repeats its last advert unaided, and withholding one hub's beat is how its program is ended so it can be connected again | Hubs |
| 2026-12-25 | A first observe spike needs no broadcaster board: one Pybricks hub broadcasts a counter and another logs the gaps, with train hubs connected | Hubs |
| 2026-12-25 | An observing hub answers on request only: the broadcast carries a report counter, and a hub that sees it change broadcasts a small status, echoing the counter, for a short while; all hubs answer at once | Hubs |
| 2026-12-25 | Beginning a real run could ask every listening hub to report first, so that listening is checked at the moment it matters | Hubs |
| 2026-12-25 | The broadcast encoding is undesigned: about 24 bytes for beats, train motor speeds, pulse motor states and the report counter, one advert for all hubs or one per hub in rotation, a slot per hub given at configuration, and a configuration generation that makes a hub ignore a broadcast laid out for another configuration | Hubs |
| 2026-12-25 | Whether a puppet hub's state uses one compact encoding over a connection and over a broadcast is open | Hubs |
| 2026-12-25 | Second observe spike on the Pico 2 W: latency from host over serial to a hub's motor, and whether the Pico hears hubs answer while it advertises | Hubs |
| 2026-12-26 | The Bluetooth transport counts a remembered hub as found only once the radio hears it; whether BlueZ reports that reliably, also while other hubs are connected, is untried | Hubs |
| 2026-12-26 | A recording transport that logs requests and events with their times, so a session on the table replays into the hardware component as a test | Hubs |
| 2026-12-26 | The hub programs' logic runs under the MicroPython unix port against a stub `pybricks`, to keep the fake hub and the real programs from drifting apart | Hubs |
| 2026-12-27 | The hub link writes the beat every 300 ms, calls a status overdue after 1.5 s, and gives a program 5 s to report after its start and 3 s to show its configuration; none of these is measured on a hub | Hubs |
| 2026-12-27 | A hub program ends on the first status it cannot send, as well as on a silent beat; whether a status can fail to send while the host is still there is untried | Hubs |
| 2026-12-27 | A puppet hub that finds no motor on a configured port prints it and goes on as ready; whether that should keep the hub from being ready is open | Hubs |
| 2026-12-27 | Marker recognition is the earlier project's chroma threshold with a hue window per colour and the colour of the strongest sample; the threshold of 3500, the window of 30 degrees and the hues are assumed, and are to be checked against captures from the Color & Distance Sensor and the SPIKE color sensor | Hubs |
| 2026-12-27 | Pybricks' own nearest-colour match on an HSL cone as a later replacement for the hue window | Hubs |
| 2026-12-27 | A single sample counts as a marker and a single weak sample splits one in two; whether a least count of samples is needed is for the captures to show | Hubs |
| 2026-12-27 | White, black and cyan markers have no recognition: white and black have no hue, and cyan's hue is a guess | Hubs |
| 2026-12-27 | A pilot hub keeps every leg it accepts; how many fit in a City hub's memory is unmeasured | Hubs |
| 2026-12-28 | The hub programs are tested under CPython: their plain logic directly, and each program's hooks against a stand-in for `pybricks`; the hub link, the sensor task and the fake hub's copy of the leg queue are not, and the copy is held to the original only by shared byte strings | Hubs |
| 2026-12-27 | A capture holds the 48 samples around a marker; a capture of a surface with no marker on it, such as grass, has no command yet | Hubs |
| 2026-12-27 | A puppet hub starts a ramp about 0.3 s after the pilot hub of its train; whether that shows on a train with two hubs is untried | Hubs |
| 2026-12-28 | Changes to hubs, pulse motors and bindings are taken while control runs, as changes to trains are; a change to a switch entry is refused there with the changes to the track | Layout model and layout commands |
| 2026-12-28 | A switch entry may list more pulse motors than its branches need, as after a third branch is removed; whether the editor should say so is open | Layout model and layout commands |
| 2026-12-28 | Binding a part to a port another part has is rejected; whether the UI offers to move the other part away in one batch is for the panels | Web UI |
| 2026-12-28 | The component retries no hub that failed while bound hardware is made ready; which failures are typical on the table decides whether some are retried | Hubs |
| 2026-12-28 | What a hub reports of its battery is open | Hubs |
| 2026-12-28 | Whether a downloading hub shows how far the download is | Hubs |
| 2026-12-28 | The wasm build carries the compiled hub programs, which the browser host cannot use; their share of its size is unmeasured | Web UI |
| 2026-12-28 | A hub's log lines leave the session beside its updates; whether clients get them is open | Hubs |
| 2026-12-28 | A client whose connection to the daemon ends is told only by a failed request; what the UI shows then, and whether it connects again, is open | Web UI |
| 2026-12-28 | The page asks the server it came from for a socket and falls back to hosting in the browser, so a browser-only deployment logs one failed connection at start | Web UI |
| 2026-12-28 | The folder store writes a layout's name into its file names with every byte but lower-case letters, digits, space, `-` and `_` escaped, so `Untitled` is `%55ntitled.saved.json`; whether names that differ only in case should instead be one name is open | Layout and persistent-state files |
| 2026-12-28 | The daemon names the first layout of an empty store `Untitled` itself, apart from the UI's text entry of the same wording | Host library and daemon |
| 2026-12-28 | `brickrail-host` still has `HardwareHost`, a host of the hardware component alone, for `hubctl` and the hardware checks | Host library and daemon |
| 2026-12-28 | The fake hubs of the daemon are the test harness's fake air, which the core compiles into every build | Host library and daemon |
| 2026-12-29 | The daemon's fake hubs never fail, so a hub's failed mark and failure status are untried in the UI; a fake that can be told to fail would show them | Host library and daemon |
| 2026-12-29 | In connecting mode a field still looks editable and says only on commit that it is refused | Web UI |
| 2026-12-29 | A switch's branch is given its pulse motor states one motor at a time, and a new mapping starts the other motors at A, which the editor rejects where another branch is mapped so | Web UI |
| 2026-12-29 | A pulse motor's two states show as A and B; what tells the user which is which on the table is open | Web UI |
| 2026-12-29 | A dropdown entry the editor would reject is disabled and says why only in a browser tooltip, as the rejection's JSON | Web UI |
| 2026-12-29 | A discovery lasts ten seconds, a guess; a name discovery heard stays offered after its hub has gone, until the layout is opened again | Hubs |
| 2026-12-29 | Every dropdown asks the editor about each of its entries whenever the panels draw; what that costs on a layout with many hubs or strategies is unmeasured | Web UI |
| 2026-12-29 | A pulse motor created for a switch is named after the switch's id, which is long and says little; a switch has no name of its own | Web UI |
| 2026-12-29 | Drawing a highlight while the canvas has no size throws, seen once in a headless browser as it took a clipped screenshot | Web UI |
| 2026-12-29 | Export in the desktop app goes through the webview's own download, untried; the design gives it the system's file dialog | Desktop app |
| 2026-12-29 | The layout menu asks through the browser's prompt and confirm, which a webview may not show on every system | Desktop app |
| 2026-12-29 | Packaging the desktop app: installers, a real icon, the identifier `org.brickrail.app` and macOS and Windows builds | Desktop app |
| 2026-12-29 | Two programs on the default port: a second daemon or app fails to start with the address in use and says no more | Host library and daemon |
| 2026-12-29 | The desktop app draws at 60 frames a second on Wayland whatever the monitor: WebKitGTK 2.54 does it in its own test browser too, and reaches the monitor rate on X11 (`GDK_BACKEND=x11`) | Desktop app |
| 2026-12-29 | A train's marker recognition has no fields in the web UI | Web UI |
| 2026-12-29 | A prohibited direction is set on one track at a time, in its inspector; a one-way run of tracks takes no more than one of them, and nothing sets it for a selection | Web UI |
| 2026-12-29 | The marks of a prohibited direction and the group of a train's speeds have not been looked at in the running UI | Web UI |
| 2026-12-30 | The wording of a notice is still chosen in the UI by kind of notice; the core could name it as it does a hint's | Web UI |
| 2026-12-30 | The UI holds a table by action of each one's key, symbol and place in the toolbar or a menu | Web UI |
| 2026-12-30 | The panels, toolbar and status bar have not been looked at in the running UI since every text they show is named by the core | Web UI |
| 2026-12-30 | Which trains hubs drive is fixed as a real run begins: a sensor bound during the run leaves its train virtual until the next, and one unbound during it loses the hub and so stops the run | Session |
| 2026-12-30 | A marker hit from a hub that the simulation cannot account for is an emergency stop, as a fault is | Session |
| 2026-12-30 | The hub driver gives puppet motors their speed when a leg is appended, and the pilot hub starts when it has accepted the leg, a write later; with the pilot's own ramp delay untried, which side leads on a train with two hubs is unknown | Hubs |
| 2026-12-30 | A leg of more than 127 markers is cut short for the hub while the simulation keeps all of it | Hubs |
| 2026-12-30 | A pilot hub with no sensor reports its fault in every epoch, so a real run with such a hub ends in an emergency stop as soon as it begins | Hubs |
| 2026-12-30 | A train on a fake hub passes a marker every two seconds whatever the distance, so the control view's position for it is not what a virtual train's would be | Host library and daemon |
| 2026-12-30 | A pilot hub whose train names no marker colour is configured with red, yellow, green and blue at their assumed hues; a tile whose hue is more than the window off the assumption is not seen, and nothing but a capture shows it | Hubs |
| 2026-12-30 | Idea: sensor profiles that trains share, in place of marker recognition held per train: a train names a profile, and one that names none takes a default profile | Layout model and layout commands |
| 2026-12-30 | The notice of a lost hub does not say which hub; the hub's failure mark does, until the hub is connected again | Web UI |
| 2026-12-30 | A displaced train's notice shows in edit mode by the resting state, where dismissing it is rejected, as persistent state does not hold it | Web UI |
| 2026-12-30 | A notice in persistent state about a train that is removed or unplaced stays recorded and is not shown; placing the train again brings it back | Layout and persistent-state files |
| 2026-12-30 | The emergency stop action has no key; its button is red with an octagon symbol and a placeholder text, in the toolbar's control group, and has not been looked at in the running UI | Web UI |
| 2026-12-30 | The notices and a rejection sit at the foot of the inventory, under a heading, and take at most 45% of its height; while the inventory is shut over one, its toggle is red, and whether a new notice should open the panel is open | Web UI |
| 2026-12-30 | A host that crashes or is killed while a hub drives a train leaves no notice: persistent state has the train in its last block and nothing says it was moving; a host that is asked to end does leave one | Layout and persistent-state files |
| 2026-12-30 | A desktop app whose daemon stops serving on a failure now exits; before, its window stayed open on a dead host | Desktop app |
| 2026-12-30 | While control ends once the trains stand, the Edit button shows as under way and actions that send a train on are still offered and then rejected, as the rejection's JSON; nothing says in words what is waited for | Web UI |
| 2026-12-30 | Control that ends once the trains stand waits for as long as a train takes to its last committed block, and for ever if the train never arrives; the emergency stop is the way out | Session |
| 2026-12-31 | Connecting mode and the Connect command keep their names though the design now calls bringing a hub to ready preparing; whether they are renamed is open | Hubs |
| 2026-12-31 | The code still calls a hub that dropped out of ready lost, as in `HubLost` and the emergency stop cause `HardwareLost` | Hubs |
| 2026-12-31 | Only a hub's failure needs attention so far; whether a train's notices, such as an unverified position, should mark its row the same way is open | Web UI |
| 2026-12-31 | The cards of all rows of an unfolded inventory section are asked of the core whenever the world changes; what that costs with hundreds of tracks unfolded is unmeasured | Web UI |
| 2026-12-31 | An action in an inventory row selects its subject and runs at once, so a misclick in control mode halts a train or throws a switch | Web UI |
| 2026-12-31 | A switch with an empty slot or a branch without a mapping is passed like one without pulse motors: the leg is committed and nothing is set | Simulation (leg queue, position, state events) |
| 2026-12-31 | A leg reaches the pilot hub in the same input as the pulse motor states it was committed with; whether a train can reach a switch before it has thrown is untried | Session |
| 2026-12-31 | A switch without a position has a dot for its mark and Unknown for its status, both stand-ins, and no throw action when nothing moves it | Web UI |
| 2027-01-01 | Idea: a plan carries metadata the planner can use, such as an expected arrival time, a penalty for being late and whether it may be given up | Plans, destinations, strategies |
