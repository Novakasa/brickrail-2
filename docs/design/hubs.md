# Hubs

Hubs are the hardware that moves a layout: programmable bricks, on the trains
and beside the track, that drive motors and read sensors. This file describes
how a host reaches them, the software they run, what is known of them, and
the protocol a host and a hub speak. What a
[hub](layout.md#hubs-and-what-they-drive) is and what is bound to it is in
the layout design. What a hub is told in order to drive a train or a pulse
motor is in the [drivers](drivers.md) design.

## The hardware component

The **hardware component** is the core component that reaches the hubs. It
owns [hardware state](architecture.md#layout-and-state), for the hubs of the
open layout and of no other, and it implements the hub protocol. The
[session](architecture.md#the-session) holds it and hands it the layout
after every edit, and the component follows: a hub's configuration is sent
in place, and a hub whose name or [program](#hub-programs) is no longer the
same is disconnected. Like every core component it is pure: bytes and time
go in, bytes come out.

It has two sides. Toward the session it speaks
of trains and [accessories](layout.md#hubs-and-what-they-drive). In come
driver instructions and the states that accessories are to be in. Out go
[marker hits](drivers.md#interface),
[faults](drivers.md#pilot-hub-protocol) and the hubs that
[dropped out of ready](#hardware-state).
Its [hub drivers](drivers.md#hub-driver) turn a train or an accessory into a
hub and a port, by the
[bindings](layout.md#hubs-and-what-they-drive) in the layout.

Toward the hubs it uses the **transport**: the interface through which the
component scans for a hub by name, connects to it, exchanges bytes with it and
disconnects it, and hears which hubs advertise. The host owns the transport,
and the transport gives the bytes no meaning. A host implements it over
Bluetooth; tests implement it with a fake. The session passes the
component's requests out to the host and the transport's events in.

A hub's **connection** is the Bluetooth connection the transport holds to
it, and nothing the component does over it.
_Avoid_: connection, for a hub being ready or on its way there.

The transport knows the Pybricks profile only as far as reaching it. On
connecting it hands the component what the hub says of itself, its firmware
version and its capabilities, as bytes. From then on it carries the
component's writes to the hub and the hub's notifications to the component.
The component never calls the transport: it emits requests, and what the
transport did or heard comes back as events.

**Scanning** is the transport looking for a hub by its name. It does not
fail: it goes on until the hub is found or the component stops it. A write
to a hub is answered, as accepted or rejected, and the component waits for
the answer before it writes to that hub again.

Hubs run the Pybricks firmware. The component uses the Pybricks profile to
download a program to a hub and to start it. Once the program has started,
the component exchanges traffic with that program, the one it downloaded, and
with nothing else. What the program prints, such as a traceback, the
component hands to the host as a log.

The component accepts
[hub commands](architecture.md#commands-events-and-time), which are valid in
every mode. [Preparing](#hardware-state) a hub and disconnecting it is the
user's action, and a hub stays ready when control mode ends.

## Hub programs

A **hub program** is the program a hub runs. What is bound to the hub selects
it, and there are two.

A **pilot hub** is a hub that carries a train's sensor. Its program drives
that train by itself, as the hub's half of the train's
[hub driver](drivers.md#hub-driver), and its protocol is described there.

A **puppet hub** is any other hub. Its program decides nothing: the host
[sets its state](#puppet-hub-protocol), which is a speed for each train
motor on the hub and a state for each
[pulse motor](layout.md#hubs-and-what-they-drive) on it.

What follows holds for both programs.

The component carries both programs in compiled form. They are compiled
ahead and kept with the core's source, so every host has the same ones and
building the core needs no hub tooling. A program's **build digest** is a
digest of that compiled form.

A program stays on its hub when it ends and when the hub is powered off, so
the program on a hub is a cache. The component starts the program that is
there, and downloads one only when the build digest that program reports is
not the one of the program the component carries, or when the started program
reports nothing. A hub whose program reports nothing after a
download has failed.

Starting a program can make motors run, so the component starts only programs
it downloaded itself. The host keeps the record of which hubs were downloaded
to, by hub name. The record is kept next to the
[layout store](architecture.md#the-layout-store) and is not part of the
layout. The host hands the component the record when the layout opens, and
the component tells the host when a download to a hub has completed.

## Hardware state

[Hardware state](architecture.md#layout-and-state) is the hub state of each
hub and the hubs that discovery has heard. Clients hold it in the **hardware
mirror**, which is fed by each change of it. No mode changes it: a hub stays
connected when control ends, whatever ended it.

A hub can be found while it advertises, and it advertises only while no
program runs on it. A program that has lost its host cannot be reconnected to
until it ends. Two things follow: a connected hub is always one whose
program is running, and a program ends itself when its host goes silent.

**Preparing** a hub is bringing it to ready. It passes through the
**preparation steps**: scanning, connecting, downloading, starting and
configuring. A hub is downloading only when a
[download is needed](#hub-programs).
_Avoid_: connecting, for the whole of it.

**Hub state** is held by the component for each hub: disconnected, the
preparation step the hub is at, or ready. A disconnected hub has no
connection and is not being prepared.

A hub that became disconnected without the user asking for it has a
**failure**: the hub state it was in and the reason. A connection that could
not be made while connecting, a connection that ended while downloading and
a status that was overdue at ready are failures. The failure stands until
the hub is prepared again.

A hub is **ready** when three things hold: it is connected, a
[status](#the-hub-protocol) has arrived from its running program, and the hub
configuration that program has is the one the component expects.

**Hub configuration** is what a program needs to know from the layout and
cannot decide for itself. Port assignments, motor inversion, a train's
[speed configuration](layout.md#hubs-and-what-they-drive) and the pulse
length and strength of a pulse motor are examples. It is derived from the
layout and sent while the hub is configuring. When it changes while the hub
is ready, it is sent in place and the hub stays ready: it has as long to show
the new configuration as a status has before it is overdue. When a status
otherwise shows a configuration other than the expected one, or none, as it
does after the program restarted, the hub goes back to configuring.

A hub that leaves ready has **dropped out of ready**.
_Avoid_: lost.

**Discovery** hears which hubs advertise, so that the user can give a hub of
the layout the name of one. A hub command starts it and it ends by itself
after a short while. The names it hears are kept for as long as the layout
is open, and each discovery adds to them.

The bound hardware is ready when every hub with a binding is ready. Asked to
make it ready, the component prepares each of these hubs that is
disconnected, as the user's preparing does. A hub that fails on the way
stays disconnected with its failure, and the component does not prepare it
again: the user does. So
[connecting mode](architecture.md#modes-and-runs) lasts until the last hub is
ready or the user ends it, and the hubs that are not ready are what it waits
for.

## The hub protocol

The **hub protocol** is what a host and a hub speak, and it is the same for
every hub program. It keeps the program alive, identified and configured, and
it carries two things it does not look into: the **desired state**, from the
host to the hub, and the **report**, from the hub to the host.

What the desired state and the report hold is the hub program's own protocol,
which the hub protocol carries. For a puppet hub it is the
[puppet hub protocol](#puppet-hub-protocol) below. For a pilot hub it is the
[pilot hub protocol](drivers.md#pilot-hub-protocol), described with the
train driver.

In both directions the protocol carries absolute state and no events. The
host writes the full desired state, repeatedly, and the hub sends its full
status, repeatedly. A message that is lost or arrives twice does no harm in
either direction, and neither side blocks on the other. No separate message
acknowledges anything: the hub's status shows what the hub accepted.

The channel is Pybricks AppData. Toward the hub it is a buffer on the hub,
which the host overwrites and the program reads when it chooses to. Toward
the host, the program writes a message and the host receives a notification.
One write from the host holds the beat and the desired state. A write is
atomic, so the program never sees a partly updated desired state.

The hub configuration has a part of the buffer to itself, and it fits in one
write as well. The host writes it there and waits for the status to show its
digest.

The **beat** is a counter the host increments with every write. The host
writes several times a second even when nothing else has changed, for the
whole connection, edit mode included. When the beat has not changed for too
long, the hub stops its motors and the program ends, so the host can find the
hub again. No blocking operation in the hub program may delay watching the
beat. The main case is writing a status on a connection that is dying.

The **status** is what the hub sends. The hub sends it on every change and
several times a second. It holds:

- the id of the current program start, which is new after a restart;
- the program's build digest;
- a digest of the hub configuration the program has, or none;
- the reason the program ended the time before;
- the report.

When a status is overdue or the connection has ended, the hub has dropped
out of ready. That is the only failure every hub can show while its program
runs. The component disconnects a hub whose status is overdue, and a hub is
prepared again only when the user asks.

### Puppet hub protocol

A puppet hub's desired state is the state of everything on the hub: a speed
for each train motor and a state for each pulse motor. Its report is empty.

A train motor's speed comes from the
[hub driver](drivers.md#a-trains-hubs) of its train, and the hub runs the
motor at that speed.

A pulse motor's state is the one the session asked for. The hub pulses the
motor whenever that state differs from the one it last pulsed the motor to. A
program that has just started has pulsed nothing, so it pulses every motor it
is given a state for. The session asks for states in a
[real run](architecture.md#modes-and-runs) only. Outside one, and for a motor
whose state is unknown, the desired state holds none and the hub leaves the
motor alone, so a hub that is prepared between runs pulses nothing.
