# Observe, scratch

Working notes on driving puppet hubs by broadcast instead of a connection.
Nothing here is in the [design](design/hubs.md) yet. Earlier notes on
broadcast are in the [hubs findings](hubs-findings.md#broadcast-ideas).

## Why

A host has few connections, and sensor hubs need them: they report marker
hits. A puppet hub only takes state, so it can listen to a broadcast and
leave the connections to the sensor hubs.

## Settled in conversation

- Puppet hubs of any kind may observe: those with pulse motors and those
  with a train's extra motors.
- The broadcaster is a Pico 2 W on USB serial.
- An observing hub is configured over a connection first. The host
  downloads, starts and configures as for any hub, then lets the hub go
  while its program keeps running.
- A hub let go is in a hub state of its own, **listening**. It counts as
  ready by assumption: it was verified when it was let go and nothing has
  been heard since.
- The user can invalidate a listening hub by hand.
- The beat stays, as a counter the host increments. The Pico's radio repeats
  its last advert without help, so only a changing counter shows that the
  host is alive.
- Withholding a hub's beat ends its program, and the hub can be connected
  again. This is how a listening hub is taken back.
- A puppet hub has no failure to show while it runs except being lost. A
  connected one shows that by an overdue status. A listening one shows
  nothing.

## What it changes in the design

All of it is in the hubs design, plus the one clause in the architecture
that says when a real run can begin.

- Hub state gains listening, and ready has to say what it means for a hub
  that never reports.
- Lost cannot be detected for a listening hub, so the emergency stop on a
  lost hub does not cover it.
- The transport gains an operation: broadcast these bytes. Its five
  operations today all belong to a connection.
- The shared part of the hub protocol names AppData as the channel. With
  observe the channel depends on how the hub is reached.
- Something has to say which hubs observe: the hub's layout entry, or a
  setting of the host.
- The rules "a connected hub is always one whose program is running" and "a
  program ends when its host goes silent" need rewording: a listening hub
  runs unconnected, and silence means no beat in the broadcast.

Nothing changes for the session, the simulation or the train drivers.

## Reporting back

An observing hub can broadcast too, so it could report a small status, such
as its battery and that it is alive.

Idea: report on request only.

- The broadcast carries a **report counter**.
- A hub that sees the counter change broadcasts its status for a short
  while, then goes quiet.
- The status echoes the counter, so an old advert is not taken for a fresh
  answer.
- All hubs answer at once. Each repeats its answer for the whole window, so
  a collision between two of them costs little.

Why on request: a hub that transmits is not listening, and a Pico that scans
is not advertising. Asking keeps both to a window the host chose. Traffic in
the air is probably not the limit: adverts are short, use three channels
that connections do not carry data on, and are sent with a random delay.
That is expectation, not measurement.

When to ask: before a real run begins, so that listening is checked at the
moment it matters. Perhaps also while idle in edit mode.

Open:

- Whether a real run may begin when a listening hub does not answer.
- What the status holds besides battery and the echoed counter.
- How long the window is.

## The broadcast encoding

Undesigned. The puppet hub's part of the hub protocol is whole state,
repeated, so its meaning carries over. Its encoding does not: one write over
a connection is 152 bytes, an advert holds about 24.

Problems to solve:

- **Budget.** Beats, train motor speeds, pulse motor states and the report
  counter in about 24 bytes. The findings assumed 2 bits per port, which
  came from switch states. A train motor speed needs more.
- **One advert or several.** One advert for all hubs is the fastest and the
  tightest. One advert per hub in rotation has room, and makes every hub
  wait for its turn. A late stop of a train motor is the dangerous case.
- **Addressing.** A slot per hub, given during configuration, in place of
  the old checksum of the hub's name.
- **Beat per hub.** One shared beat cannot release a single hub. Either
  each hub has a beat of its own, or a hub counts only adverts that name it
  and is released by being left out.
- **Stale configuration.** After a layout edit a listening hub would read
  the slots wrongly. A configuration generation in the advert lets a hub
  ignore a broadcast laid out for another configuration. To the hub that is
  silence, so its program ends and it can be configured again.
- **One encoding or two.** Whether a puppet hub's state uses the same
  compact encoding over a connection, so the protocol keeps one puppet part.
- **Neighbours.** Another broadcaster on the same Pybricks channel nearby.
  The configuration generation may be enough.

Design this after the spikes: the measured latency decides between one
advert and several.

## Spike 1: the receiving side

Needs no new hardware.

Setup: one Pybricks hub broadcasts a counter that it increments at a fixed
rate. A second hub observes it and logs the gap between the values it sees.
Repeat with other train hubs connected to the host and exchanging AppData at
the rate the sensor hub protocol uses.

Questions:

- How large are the gaps, typically and at worst?
- How many values are missed?
- Do connected hubs nearby change either?
- Does the observing hub's own work change them: a control loop that reads
  nothing, one that drives a motor, one that pulses a motor?
- Does a hub that observes and broadcasts at once still hear the counter?
- What do the hub types do differently? Only the City hub was measured for
  AppData.

Result wanted: a silence that a beat may last before the hub stops, and a
first estimate of how late a state can arrive.

## Spike 2: the Pico 2 W

Setup: the host writes a counter to the Pico over USB serial, the Pico
advertises it in the Pybricks format, and a hub observes it and logs as in
spike 1.

Questions:

- Latency from the host's write to the hub seeing the value, typically and
  at worst.
- The same to a motor moving, since that is what a stop costs.
- How fast the Pico can replace its advert, and at what advertising
  interval.
- Whether the Pico hears hubs broadcast while it advertises, and what a
  scan window costs its advertising.
- Whether an advert rotated between several payloads reaches every hub, and
  at what rate per hub.
- Whether the Pico is reachable by Web Serial from a browser.

Result wanted: one advert or several, the answer window for reports, and
whether a train's extra motors can follow closely enough to sit on an
observing hub.

## Not looked at

- A sensor hub that observes. It would report marker hits by broadcast.
- A Pybricks hub as the broadcaster, beyond its use in spike 1.
