# Hubs: scratch notes

Notes from a first discussion (2026-12-19) of how real hubs slot into
brickrail-2. Not design: nothing here is decided unless it says so, and the
file goes away once its content has moved into `docs/design/` and
`STATUS.md`. The working reference implementation is the sibling repository
`../brickrail-rs` (`pybricks-ble/`, `pybricks/programs/`,
`brickrail/src/ble.rs`, `brickrail/src/ble_train.rs`).

## Where things stand

Roughly agreed in conversation:

- The old Pybricks wrapper is rewritten in shape; its protocol knowledge
  is carried over.
- The old `io_hub` protocol is not ported.
- Train hubs speak an idempotent protocol of absolute state, sketched
  below. Its details are still to be discussed.
- AppData is tried first as the channel; framed stdin is the fallback.
- A switch settle time is left out for now. Legs are committed early, at
  Approaching, and a settle time can be added later.
- A hub's fault, such as an unexpected marker, triggers an emergency
  stop; it is the most important trigger. A lost train triggers one too.
  An emergency stop stops all running trains immediately (decided
  2026-12-23). Where the session then has a stopped train matters little;
  likely the target block of its current leg, for the user to check.

The emergency stop is in the design (`train-simulation.md`,
`architecture.md`): it ends control mode, nothing resumes, and control
begins only while every needed hub is available.

The AppData spike is done (below): AppData carries the protocol on a City
hub. It turned up three things the sketch below is rewritten for: no
reconnect to a running program, 120 ms per host write, and a status write
that blocks for seconds on a dying link.

Open, in the order it blocks other work:

1. The device boundary between session and devices.
2. Everything in the hubs system that the spike shapes.
3. Broadcast to layout hubs, which waits for a latency measurement.

## Two boundaries

- **Session to device**, in domain terms. It exists as `DriverInstruction`
  and `MarkerHit` in `brickrail-core/src/driver.rs`.
- **Hub protocol to radio**, in bytes: connect, write, notifications,
  disconnected. A transport trait in the host, implemented by btleplug, by a
  fake for tests and later by Web Bluetooth.

What lies between is pure and can live in the core: the Pybricks codec and a
per-hub state machine with bytes and time in and bytes out.

## The old code

`pybricks_hub.rs` cannot be reused as it is: btleplug types run through it,
it reads the program from a filesystem path, opens an adapter manager per
hub, has no disconnect handling, and panics on event IDs and status flags it
does not know. The Pybricks profile is at 1.7.0 and has an event 3.

Worth carrying over, about a hundred lines: the UUIDs, command and event
IDs, capabilities parsing and the program download sequence.

`smart_train.py` implements the old route model (indexed legs, leg
intentions, sensor keys). The new hub program is an append-only leg queue
with the `target_speed` rule of `driver.rs`, so it is rewritten either way.

## Why not the io_hub protocol

A BLE connection has a CRC and acknowledged retransmission on every packet:
data arrives intact and in order, or the connection drops. Checksums and
NAKs add nothing. What BLE leaves open:

- A full stdin buffer: the firmware refuses the whole write with a BUSY
  error (0x81) and says nothing when room frees up.
- A firmware comment says the City and Technic hub chip (cc2640) can drop
  the response to a host command while it is busy sending events, so a write
  can be applied without the host knowing.
- Reconnects: the hub program keeps running through a disconnect, and the
  old message IDs give no way to resync. The spike found that the host
  cannot reconnect while it runs.

The old protocol covers the first two by stop-and-wait and not the third.

## Train hub protocol, sketch

Second draft, after the spike. Everything is absolute state: the host
rewrites one block, the hub repeats one status, and either may be lost or
repeated without harm.

The hub keeps two counters, both counted since the last stop: `accepted`,
the legs taken into its queue, and `hits`, the markers passed.

Host to hub, one block that fits one write (152 bytes on a City hub):

- `beat`: a counter the host raises with every write, several times a
  second whether or not anything else changed.
- `epoch`: raised by the host to stop the train.
- A window of legs: the `seq` of the first, then `facing` and markers for
  each. It holds every leg the hub has not yet reported as accepted.

The configuration is not in the block. It is written once after the
program starts, to its own part of the buffer, with an id the hub echoes:
the speed table, acceleration, chroma threshold, ports and inversion. A
marker then names a speed by its place in the table.

Hub to host,
`Status { boot, config, epoch, accepted, hits, fault, battery, last_end }`
in at most 19 bytes, on every change and a few times a second.

What the hub does:

- It takes legs from the window in order, each only if its `seq` is
  `accepted + 1`.
- Until it holds a configuration it takes no legs and reports `config`
  as none.
- On a new `epoch` it stops the motor, empties its queue, sets both
  counters to zero, clears `fault` and reports the new `epoch`.
- On a fault it stops the motor and reports it. Its program keeps running,
  so the hub stays connected.
- When `beat` has stood still for 1.5 s it stops the motor, stores why,
  and ends its program. Only then can the host find the hub again.
- `last_end` is that stored reason from the previous run.

What the host does with a status:

- `hits`: it emits `new - old` marker hits. A `MarkerHit` carries only the
  train, so the host keeps no leg bookkeeping.
- `accepted`: legs it covers leave the window.
- `boot`: a change means the program restarted and its queue and
  configuration are gone. That raises a notice; legs are never silently
  resent.
- No status for 1.5 s, or a disconnect: the train is lost.

A lost train makes the session stop in an emergency, which stops all
running trains immediately. The host raises `epoch` on every hub it can
still reach; one it cannot reach stops itself by its `beat` within 1.5 s.
The lost hub is then found, its program started again with one command, and
its new `boot` raises the notice.

Why this shape:

- A write costs 120 ms, so legs travel several at a time, and `beat`
  rides on the same write.
- One write is atomic against the program's reads, so a block that fits one
  write needs no rule about what is written last.
- The hub program is async: a status write that blocks on a dying link must
  not hold up the task that watches `beat` and the sensor.
- An unexpected marker is a sticky `fault` in the status, not a one-off
  event. Counters are small and compared modulo wrap.

A `fault` in a status makes the session stop in an emergency the same way.
The hub that found it has already stopped its own train.

Not settled: the sizes of a leg and of the window, and the two timeouts.

## Hub lifecycle, sketch

A connection is made and ended by hub commands in either mode, and can
outlive control mode. A hub is reachable only while no program runs on it,
so a connected hub is one whose program runs: the host keeps `beat` going
for as long as the connection lasts, in edit mode too.

The host holds a state per hub. Roughly: disconnected, connecting,
downloading where the hub's program is not the current one, starting,
configuring, **ready**. Ready means connected, a status seen from the
running program, and its `config` the one the host expects. It is what
"available" means where control begins.

- The configuration is sent in configuring and nowhere else. A status with
  another `boot` or `config` than expected puts the hub back there.
- Leaving ready, for whatever reason, sets every pulse motor on the hub to
  unknown, and in control mode is the lost hub of the emergency stop.
- Ending control is a new `epoch`, not a disconnect: a train's motors
  stop, pulse motors keep their state, and the hub stays ready.

A ready hub can take a new configuration in place: the host writes it and
the echo follows. Only losing the program or the connection leaves ready.
Not settled: whether the user may edit configured values in control mode.

The program on the hub is a cache. A hub keeps its program when it ends
and when the hub is switched off, and starting it takes one command,
where a download of the old train program's 7.7 kB would take about six
seconds at 120 ms a write. The profile has no command that reads which
program a hub holds, so the host can only start it and look:

- The program reports an id of its own build in its status. The host
  compares it with the build it carries; another id, or no status in time,
  means stop and download.
- Starting a program the host did not put there can run someone else's
  code, motors included. So the host remembers, per hub and outside the
  layout, that it downloaded there, and downloads without trying where it
  does not.

## AppData

Checked against the firmware source at the wire level:

- Host to hub: the command `[7][offset u16 LE][bytes]` is copied into a
  buffer the program declared, at that offset. Nothing queues; later writes
  overwrite. The program reads the buffer when it chooses.
- Hub to host: the program's write arrives as one notification
  `[2][bytes]`, an AppData event. The firmware holds one outgoing message.
  In a plain loop `write_bytes` blocks until it is sent; in async code a
  newer write replaces one not yet sent. A status of absolute counters is
  right in both.

Mapped onto the protocol: the host's block is the buffer, written whole or
in part at its offsets, and the status is one AppData event. Fields are read
by the program directly on each pass of its loop.

Why it beats stdin for us: no stdin buffer to fill, rewriting the same bytes
is harmless, no byte stream to lose sync on, and `print` output and
tracebacks stay on stdout. It also drops framing, reassembly, timeouts and
stdin polling on both sides.

Costs:

- A host write takes 120 ms (below), so legs go several to a write.
- Needs firmware with profile 1.4.0 or later.

## The AppData spike

Run on 2026-12-20 against one City hub, firmware 4.1.3, profile 1.7.0, from
Linux (BlueZ, bleak). The programs are in `spikes/appdata/`.

What it set out to answer:

- AppData works; it is enabled in the City hub build.
- The Python API is `pybricks.messaging.AppData(modes)` with `modes` a list
  of `(mode, size)`. The buffer is the sizes added up, each mode at the
  offset of those before it. `get_bytes(mode)` copies a mode's bytes,
  `get_bytes(mode, index)` returns one byte as an int, `write_bytes(data)`
  sends an event. `pybricks.tools.AppData` is still there as an alias.
  Creating the object sends `[0][mode numbers]` to the host.
- The City hub reports a max write size of 155, so 152 bytes per AppData
  write. An event carries 19 bytes at most; a larger `write_bytes` raises
  `ValueError`. The program limit is 16232 bytes, bytecode format v6. Other
  hub types are not measured.
- A single write is atomic against a program read: 0 torn in 17580 reads
  over 124 writes of a 152-byte pattern. As a control, the same pattern in
  two writes tore 8971 of 17908 reads.
- The program can only poll. The type has no callback and no new-data flag.

What else it showed:

- A host write takes 120 ms until it is acknowledged, and a write to its
  echoed status takes the same 120 ms (median; 119 to 121 over 100). The
  characteristic takes acknowledged writes only. The likely cause, from the
  firmware source and not measured on the air: on connecting, the hub asks
  the host for a connection interval of 30 to 60 ms, and a write and its
  acknowledgement take one interval each. Only the host could choose a
  shorter one, and neither btleplug nor Web Bluetooth lets it, so 120 ms is
  taken as given.
- Hub to host is fast: 200 blocking `write_bytes` took 12.6 ms each, and all
  arrived in order.
- In async code two tasks wrote 200 statuses in 68 ms and the host got 8,
  each task's in order. A third task kept running at 0.5 ms per pass.
- A write at an offset past the first 152 bytes works. A write reaching
  outside the buffer is refused with an ATT error (0x13).
- `write_bytes` raises while no host is connected, and creating `AppData`
  fails then too. A program that is to outlive its connection catches both.
- A program outlives its connection, and the hub does not advertise while
  it runs: a program that ended itself 20 s in was seen again at 20.0 s,
  one that ended at 8 s at 8.0 s. The firmware source agrees; advertising
  belongs to the idle state between programs.
- A program can restore reachability itself: one that sent a status every
  100 ms and ended on the first failed write was advertising again 0.1 s
  after a clean disconnect, in two runs. Switching the host's adapter off
  counts as clean: the hub noticed at once.
- A link lost without a goodbye, the hub carried out of range, one run
  each:
  - In a plain loop the status write blocks. The failing one blocked 9.8 s
    before it raised, and the one before it 4.8 s before it succeeded. The
    program ended about 10 s after the last status the host got. The host
    gave up 5.0 s after that status; 5 s is the supervision timeout the hub
    asks for.
  - In async code, with one task sending statuses and another watching a
    byte the host rewrites three times a second, the program ended 1.5 s
    after the byte last changed, as set, and 1.4 s after the last delivered
    status. The watching task was never held up longer than 10 ms. The link
    was still half alive then: the hub's exit message reached the host,
    which gave up only 11 s later.
- A program that has ended is started again with one command, no download.
  `hub.system.storage` (128 bytes on a City hub) keeps its content from one
  run to the next.
- With no program running, the hub sends event 3 (telemetry) several times
  a second.

Not done: the second step, one train end to end.

## Layout hubs and broadcast

Why the relay hub in brickrail-rs was probably late: host to relay by
stop-and-wait over stdin, the relay's Python loop, advertising at about
100 ms, the observer's scan window, and one radio shared between the relay's
connection and its advertising. Adverts are never acknowledged. The old
format also carried only the eight most recently changed devices, and hubs
filtered on an 8-bit checksum of their name.

Ideas:

- The layout hub protocol is a table of desired positions, sent whole and
  repeated. The same message then works over a connection and over
  broadcast, so the broadcast question can wait.
- A Pico 2 W on USB serial as the broadcaster: its own radio and advertising
  interval, no BLE hop from the host, any OS (btleplug cannot advertise),
  and reachable from a browser by Web Serial. MicroPython, a few dozen
  lines; the radio repeats an advert without Python's help.
- The Pybricks advert: manufacturer data (0xFF), company ID 0x0397, a
  channel byte, then typed values; 26 bytes at most including value headers,
  so about 24 raw bytes.
- At 2 bits per port, a byte per four-port hub: 12 hubs with an index byte
  each, 24 without. Two bits come from the old controller's three switch
  states and are an assumption; a port with more than four states needs
  more.
- Measure before designing: a Pico broadcasting a counter, a hub logging the
  gaps, several train hubs connected.

## Hubs in the layout, sketch

From a discussion on 2026-12-23. The developer's facts: a train can have
several hubs, usually one with the sensor and another for a second motor; a
switch can need several motors, a three-way switch two; and two switches
can share one motor to spare motors where they need not move
independently.

So the parts are bound, not the subject:

- A **hub** is a radio identity with ports. What it runs follows from what
  is bound to it.
- A **train** has motors and one sensor, each on a hub and port. Inversion
  sits on the motor binding. The train carries a speed configuration: the
  duty cycle for each of the simulation's speeds.
- A **pulse motor** is a layout subject of its own, with two states, a
  pulse length and the duty cycle of its pulse. It exists without a hub;
  its hub and port are a binding.
  Switches use it now, level crossings later, as in brickrail-rs.
- A **switch** entry maps each branch to the states it needs of its
  motors. The mapping is per switch, so two switches on one motor can be
  flipped against each other.

The coupling is the simulation's business, hardware or not: setting one
switch moves the other, so a virtual run obeys it too. Control and
persistent state then hold motor states and a switch's position is derived
from them. The device boundary sees only motors.

A pulse motor reports nothing, so its state is **unknown** until it is
first commanded, and a combination of motor states that is no branch does
occur on the table. A switch whose motors are unknown, or stand in no
branch's combination, has no position. Committing a leg pulses every motor
the branch needs whose state is unknown, whatever was there, so a switch
gets its position the first time a train takes it. What a real motor
was last commanded to is held with its hub, beside the session: it goes
back to unknown only when the hub leaves ready, and outlives control mode
otherwise. Real control begins from it. A virtual run begins from
persistent state and never touches it, so real motors keep their state
through one.

Two kinds of hub program follow:

- The **sensor hub** of a train runs the leg queue of the sketch above.
- A **puppet hub** has its state set explicitly and decides nothing: the
  speeds of a train's further motors, or the states of pulse motors. One
  state-only protocol serves both, and it is the layout hub protocol
  above. The host can derive a train puppet's state from the legs it sent
  and the sensor hub's `hits`, with no further status field.

brickrail-rs gave both train hubs the legs and sent the second one a
"sensor advance" by hand, through the host. It worked, so the delay of a
relay through the host is tolerable for a start.

Being state and not events, the puppet protocol can also ride a broadcast
the puppet observes, which frees connections for sensor hubs. The
broadcast comes from the separate broadcaster only. A Pybricks hub as
broadcaster is left out; it might return with a SPIKE Prime hub the host
reaches by USB, and is no priority. Not settled: how an unconnected puppet
is started, reports its battery and counts as available.

## Backends

- What drives a device is a binding per part in the layout, as sketched
  above: a part with no hub is virtual, and a part with one is driven by
  it. Mixed backends are then the routing the session already does. No
  plugin system; a new backend is a new variant.
- One flag runs the whole layout virtually, bindings or not. Hub states
  then do not matter: control needs no hub. Persistent state is shared
  between virtual and real runs for now, so where the trains stand can be
  stale after a virtual run. Where the flag is set is not
  settled.
- The session boundary gains switch positions out, device availability in,
  and a safety event in for an unexpected marker.
- DCC fits "legs in, marker hits out" if the leg executor runs in the host
  and occupancy detectors stand in for markers. It asks only that nothing
  Pybricks-specific enters the session boundary.
- Web Bluetooth is a transport under the Pybricks backend. Pairing needs a
  user gesture and the browser's chooser, and it cannot advertise, so
  pairing is a host operation.
- Leaning: the hub component sits beside the session, not inside it, since
  hubs are connected and flashed in edit mode too.

## How the work splits

| Part | Depends on |
|---|---|
| Device boundary | Nothing hardware-specific |
| Hub link: transport, codec, connect, reconnect, download | AppData spike |
| Train hub protocol and program | AppData spike |
| Layout hub protocol | Device boundary |
| Broadcaster | Latency measurement |
| Hub management: pairing, flashing, status | Hub link |

In the design these are fewer. The device boundary is a change to
`architecture.md`, `train-simulation.md` and `layout.md`. The hub link, both
protocols and the broadcaster are one new system, hubs, in one file. Byte
layouts and message IDs stay in the code.
