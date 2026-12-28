# Hubs: findings

What was measured and learned about Pybricks hubs while the
[hubs design](design/hubs.md) was worked out. The design says what was
decided; this file holds the facts and reasons behind it, and ideas not yet
decided. Open questions are in `STATUS.md`. The working reference
implementation is the sibling repository `../brickrail-rs`
(`pybricks-ble/`, `pybricks/programs/`, `brickrail/src/ble.rs`,
`brickrail/src/ble_train.rs`).

## The old code

`pybricks_hub.rs` cannot be reused as it is: btleplug types run through it,
it reads the program from a filesystem path, opens an adapter manager per
hub, has no disconnect handling, and panics on event IDs and status flags it
does not know. The Pybricks profile is at 1.7.0 and has an event 3.

Worth carrying over, about a hundred lines: the UUIDs, command and event
IDs, capabilities parsing and the program download sequence.

`smart_train.py` implements the old route model (indexed legs, leg
intentions, sensor keys), so the hub program is rewritten either way.

brickrail-rs gave both hubs of a train the legs and sent the second one a
"sensor advance" by hand, through the host. It worked, so the delay of a
relay through the host is tolerable.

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
  old message IDs give no way to resync.

The old protocol covers the first two by stop-and-wait and not the third.

## AppData at the wire

Checked against the firmware source:

- Host to hub: the command `[7][offset u16 LE][bytes]` is copied into a
  buffer the program declared, at that offset. Nothing queues; later writes
  overwrite. The program reads the buffer when it chooses.
- Hub to host: the program's write arrives as one notification
  `[2][bytes]`, an AppData event. The firmware holds one outgoing message.
  In a plain loop `write_bytes` blocks until it is sent; in async code a
  newer write replaces one not yet sent.

Why it beats stdin: no stdin buffer to fill, rewriting the same bytes is
harmless, no byte stream to lose sync on, and `print` output and tracebacks
stay on stdout. It also drops framing, reassembly, timeouts and stdin
polling on both sides. It needs firmware with profile 1.4.0 or later.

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
  taken as given. It is why legs travel several to a write and the beat
  rides on the same write.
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
- A program that has ended is started again with one command, no download,
  where a download of the old train program's 7.7 kB would take about six
  seconds at 120 ms a write. `hub.system.storage` (128 bytes on a City hub)
  keeps its content from one run to the next.
- The profile has no command that reads which program a hub holds.
- With no program running, the hub sends event 3 (telemetry) several times
  a second.

## The hub link on a hub

Run on 2026-12-27 against one City hub, firmware 4.1.3, from Linux (BlueZ,
btleplug 0.13), with the puppet program that drives nothing. The checks are
in `brickrail-host/tests/hardware.rs`.

- From the connect command to ready takes 3.5 s with a download and 1.5 s
  without: 1.6 s to find and connect, 1.4 s to download 1377 bytes, 0.1 to
  0.2 s from the start command to the first status, 0.3 s to configure.
- Writing the beat before the program has opened its buffer does no harm.
- A hub stays ready on a beat every 300 ms, and takes a changed
  configuration in place.
- BlueZ holds a connection for 2 to 2.7 s after it is asked to let go. The
  program's statuses still go out meanwhile, so the program ends by the
  silent beat after 1.5 s, not by a status it cannot send. The hub is heard
  advertising 30 ms after the connection ends and is connected again 0.2 s
  later.
- A connect made while BlueZ still holds the connection is answered as
  made, at once, and a read over it works. The connection then ends when
  BlueZ lets go, 2 s after it was asked to, with nothing to say why. A
  connect after that takes 1.4 s and holds. Measured with btleplug alone on
  a hub running no program, at 0.1 s and at 1 s after the disconnect.
- So the transport reports a hub as disconnected only when BlueZ has let
  go, and a host waits for that before it ends. Within one transport an
  early connect cannot happen anyway, since a hub counts as found only once
  it is heard advertising.
- Not measured: a connect to a hub whose program is still running. Such a
  hub does not advertise, so the connect would be expected to hang until it
  times out, which may be what made reconnects in brickrail-rs take 10 to
  20 s.
- When the host's process ends, the connection ends at once, and the program
  ends by the status it cannot send.

## Devices and tasks

Seen on 2026-12-27 on the same City hub.

- Pybricks refuses to create a device, such as `DCMotor(Port.A)`, while
  tasks run: `RuntimeError: This can only be called before multitasking
  starts`. The configuration arrives after the program has started, so a
  hub program sets its devices up in a plain loop and then runs its tasks.
- When `run_task` has returned, devices can be created again. A
  configuration that needs other devices makes the program end its tasks,
  set up and run them again; the hub stays ready through it.
- A train motor on a puppet hub follows a speed typed at the host in under
  0.2 s, judged by eye.
- A program started over another build is stopped with the stop command and
  prints `The program was stopped (SystemExit).`; the download follows
  0.1 s after the start.

## The sensor on a train

One run of the pilot hub program on a City hub with the Color & Distance
Sensor (88007), over a loop with a red and a blue marker, captured on
2026-12-27 with `hubctl drive --capture`. One pass of each marker, so the
numbers show the order of things and no spread.

- Reading the sensor in a task of its own works: `await sensor.hsv()` beside
  the beat watch and the status task.
- A sample arrives every 3 to 4 ms, with single gaps of 5 to 7 ms: about 300
  a second.
- Plain track read saturation 13 to 38 and value 13 to 32, a chroma of 1200
  at most, with hues from 130 to 220 that mean nothing.
- The red marker read hue 0 to 13, saturation 66 to 81 and value 64 to 76: a
  chroma of 4200 to 6100 over 23 samples, about 75 ms at the speed driven.
- The blue marker read hue 210 to 221, saturation 76 to 81 and value 66 to
  70: a chroma of about 5300.
- At a marker's edge one or two samples fall between: chroma 1700 to 3000,
  with a hue up to 20 degrees off the marker's.
- The threshold of 3500 sits between track and marker with room on both
  sides, and both colours are well within 30 degrees of the hues assumed
  for them, red 359 and blue 219.

The same loop and legs with the SPIKE color sensor on a second hub, and
the Color & Distance Sensor again, one pass of each marker:

- The program takes the SPIKE sensor unchanged: it is found when the Color &
  Distance Sensor is not, and read the same way.
- The SPIKE sensor gives a new reading about every 10 ms: the task still
  samples every 3 ms and reads each value three or four times. A red marker
  that gave the Color & Distance Sensor 23 readings gave it about eight.
- Its readings are steadier and further apart. Track read a chroma of 420
  at most; red read hue 356 without change, at a chroma of about 8200; blue
  read hue 216, at about 7000. The Color & Distance Sensor's hue wanders
  over some 12 degrees on the same marker.
- The SPIKE sensor sits closer to the track than the Color & Distance
  Sensor, as its mounting on a train requires. Part of the difference may
  come from that distance and not from the sensor, and it is the difference
  a train has either way.
- The second Color & Distance Sensor run agrees with the first.
- One threshold serves both sensors: anything from 1500 to 3500 is above
  either one's track and below either one's markers. The hues agree to
  within 15 degrees.

## Broadcast, ideas

Why the relay hub in brickrail-rs was probably late: host to relay by
stop-and-wait over stdin, the relay's Python loop, advertising at about
100 ms, the observer's scan window, and one radio shared between the relay's
connection and its advertising. Adverts are never acknowledged. The old
format also carried only the eight most recently changed devices, and hubs
filtered on an 8-bit checksum of their name.

- What a puppet hub is told is whole state, repeated, so the same message
  works over a connection and over a broadcast.
- A Pico 2 W on USB serial as the broadcaster: its own radio and advertising
  interval, no BLE hop from the host, any OS (btleplug cannot advertise),
  and reachable from a browser by Web Serial. MicroPython, a few dozen
  lines; the radio repeats an advert without Python's help.
- A Pybricks hub as broadcaster is left out; it might return with a SPIKE
  Prime hub the host reaches by USB.
- The Pybricks advert: manufacturer data (0xFF), company ID 0x0397, a
  channel byte, then typed values; 26 bytes at most including value headers,
  so about 24 raw bytes.
- At 2 bits per port, a byte per four-port hub: 12 hubs with an index byte
  each, 24 without. Two bits come from the old controller's three switch
  states and are an assumption.
- Measure before designing: a Pico broadcasting a counter, a hub logging the
  gaps, several train hubs connected.

## Other backends

- DCC fits "legs in, marker hits out" if the leg executor runs in the host
  and occupancy detectors stand in for markers. It asks only that nothing
  Pybricks-specific enters the device boundary.
- Web Bluetooth is a transport under the hardware component. Pairing needs a
  user gesture and the browser's chooser, and it cannot advertise.
