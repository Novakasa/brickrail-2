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

The AppData spike is done (below): AppData carries the protocol on a City
hub.

Open, in the order it blocks other work:

1. What the spike turned up: no reconnect to a running program, 120 ms
   per host write, and a status write that blocks for seconds on a dying
   link. It points to an async hub program that ends itself when a
   heartbeat from the host stops.
2. The device boundary between session and devices.
3. Everything in the hubs system that the spike shapes.
4. Broadcast to layout hubs, which waits for a latency measurement.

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

The hub keeps two counters, both counted since its program started:
`accepted`, the legs taken into its queue, and `hits`, the markers passed.

- Host to hub: `Leg { seq, facing, markers[] }`. The hub takes it only if
  `seq == accepted + 1` and ignores anything else.
- Hub to host: `Status { boot, accepted, hits, fault, battery }`, on every
  change and about once a second.

What the host does with a status:

- `hits`: it emits `new - old` marker hits. A `MarkerHit` carries only the
  train, so the host keeps no leg bookkeeping.
- `accepted`: a sent leg not covered after a short timeout is sent again.
- `boot`: a change means the program restarted and its queue is gone. That
  raises a notice; legs are never silently resent.

A lost leg is resent, a duplicate is ignored by its `seq`, and a lost status
is made up by the next one. An unexpected marker is a sticky field of the
status, not a one-off event. Counters are small and compared modulo wrap.

The sketch also had the first status after a reconnect catch the simulation
up. The spike rules that out on firmware 4.1.3: a hub does not advertise
while its program runs, so the host gets back in only after the program has
ended. What a train does when its connection drops is open.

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

Mapped onto the protocol:

- Config (speeds, acceleration, chroma threshold, port inversion) at fixed
  offsets, read by the program directly. Fields are independent of each
  other, so seeing one updated before another is harmless.
- One leg slot: `seq, facing, count, markers`. The host writes the next leg
  once a status shows the previous one accepted. The hub compares the slot's
  `seq` with `accepted + 1` on each pass of its loop.
- The status is one AppData event.

A leg larger than one write has its body written first and its `seq` byte
last. The hub looks only at `seq`, so it never reads a half-written body.
Two conditions make that safe: the host starts on leg N+1 only after a
status shows leg N accepted, and the hub copies the body out of the slot as
it accepts. A resend repeats the same writes and changes nothing.

Why it beats stdin for us: no stdin buffer to fill, rewriting the same bytes
is harmless, no byte stream to lose sync on, and `print` output and
tracebacks stay on stdout. It also drops framing, reassembly, timeouts and
stdin polling on both sides.

Costs:

- One leg per round trip, and a round trip is 120 ms (below). More slots
  would fix it.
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

## Backends

- What drives a device is a binding per device in the layout: a train is
  virtual or on a hub, a switch motor on a hub and port. Mixed backends are
  then the routing the session already does. No plugin system; a new backend
  is a new variant.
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
