# Hubs

Hubs are the hardware that moves a layout: programmable bricks, on the trains
and beside the track, that drive motors and read sensors. This file describes
how a host reaches them, the software they run, what is known of them, and
the protocol a host and a hub speak. What a
[hub](layout.md#hubs-and-what-they-drive) is and what is bound to it is in
the layout design. What a hub is told in order to drive a train or a pulse
motor is in the [drivers](drivers.md) design.

## The hubs component

The **hubs component** is the core component that stands for the hardware. It
owns [hardware state](architecture.md#layout-and-state), for the hubs of the
open layout and of no other, and it implements the hub protocol. Like every
core component it is pure: bytes and time go in, bytes come out.

It has two sides. Toward the [session](architecture.md#the-session) it speaks
of trains and pulse motors. In come driver instructions and the states that
[pulse motors](layout.md#hubs-and-what-they-drive) are to be in. Out go
[marker hits](drivers.md#interface),
[faults](drivers.md#the-sensor-hubs-part) and [lost](#hardware-state) hubs.
Its [hub drivers](drivers.md#hub-driver) turn a train or a pulse motor into a
hub and a port, by the
[bindings](layout.md#hubs-and-what-they-drive) in the layout.

Toward the hubs it uses the **transport**, which has six operations: find a
hub by name, connect to it, write bytes to it, bytes were received,
disconnect, and the connection ended. Finding has no failure: it goes on
until the hub is found or a disconnect cancels it. Connecting is answered
with the hub's capabilities, such as the largest write it takes, or with a
failure. A write is answered as taken or refused, and the component has one
write to a hub under way at a time. The host owns the transport, and the
transport gives the bytes no meaning. A host implements it with its own
Bluetooth; tests implement it with a fake.

Hubs run the Pybricks firmware. The component uses the Pybricks profile to
download a program to a hub and to start it. Once the program has started,
the component exchanges traffic with that program, the one it downloaded, and
with nothing else. What the program prints, such as a traceback, the
component hands to the host as a log.

The component accepts
[hub commands](architecture.md#commands-events-and-time), which are valid in
edit mode and in control mode. Connecting and disconnecting a hub is the
user's action, and a connection can outlast control mode.

## Hub programs

A **hub program** is the program a hub runs. What is bound to the hub selects
it, and there are two.

A **sensor hub** is a hub that carries a train's sensor. Its program drives
that train by itself, as the hub's half of the train's
[hub driver](drivers.md#hub-driver), and its protocol is described there.

A **puppet hub** is any other hub. Its program decides nothing: the host
[sets its state](#the-puppet-hubs-part), which is a speed for each train
motor on the hub and a state for each
[pulse motor](layout.md#hubs-and-what-they-drive) on it.

What follows holds for both programs.

The programs are compiled with the core, and a program's **build** is a
digest of its compiled form.

A program stays on its hub when it ends and when the hub is powered off, so
the program on a hub is a cache. The component starts the program that is
there, and downloads one only when the build on the hub is not the
component's current build, or when the started program reports nothing. The
program reports its build. A hub whose program reports nothing after a
download has failed.

Starting a program can make motors run, so the component starts only programs
it downloaded itself. The host keeps the record of which hubs were downloaded
to, by hub name. The record is kept next to the
[layout store](architecture.md#the-layout-store) and is not part of the
layout.

## Hardware state

[Hardware state](architecture.md#layout-and-state) has three parts: the hub
state of each hub, the last failure of each hub, and what each bound pulse
motor was last told.

A hub can be found while it advertises, and it advertises only while no
program runs on it. A program that has lost its host cannot be reconnected to
until it ends. Two things follow: a connected hub is always one whose
program is running, and a program ends itself when its host goes silent.

**Hub state** is held by the component for each hub and is one of
disconnected, connecting, downloading, starting, configuring and ready. A hub
is downloading only when a [download is needed](#hub-programs).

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

A hub that leaves ready is **lost**. A hub's **last failure** says why it was
last lost or failed to become ready, such as a firmware that is too old or an
overdue status.

Pulse motors give no feedback, so all that is known of a bound pulse motor is
the state its hub was last told to put it in. The component keeps that for
each of them. A pulse motor is
[unknown](train-simulation.md#switch-positions) until its hub, being ready,
is told a state for it, and unknown again when the hub is lost.

## The hub protocol

A host and a hub speak one protocol, the **hub protocol**. It has a part that
every hub program shares, described here, and a part of its own for each of
the two programs: the [puppet hub's](#the-puppet-hubs-part) below, and the
[sensor hub's](drivers.md#the-sensor-hubs-part) with the train driver.

In both directions the protocol carries absolute state and no events. The
host writes the full state it wants a hub to have, repeatedly, and the hub
reports its full status, repeatedly. A message that is lost or arrives twice
does no harm in either direction, and neither side blocks on the other.
No separate message acknowledges anything: the hub's status shows what the
hub accepted.

The channel is Pybricks AppData. Toward the hub it is a buffer on the hub,
which the host overwrites and the program reads when it chooses to. Toward
the host, the program writes a message and the host receives a notification.
The state the host wants fits in one write, and one write is atomic, so the
program never sees a partly updated state.

The hub configuration has a part of the buffer to itself and can take several
writes. The state the host writes holds a digest of the configuration the
host expects, and the program takes up a configuration only when what it read
has that digest.

The shared part is two things: the beat, which the host writes, and the
status, which the hub reports. Each program's part adds fields to both.

The **beat** is a counter the host increments with every write. The host
writes several times a second even when nothing else has changed, for the
whole connection, edit mode included. When the beat has not changed for too
long, the hub stops its motors and the program ends, so the host can find the
hub again. No blocking operation in the hub program may delay watching the
beat. The main case is writing a status on a connection that is dying.

The **status** is the hub's report. The hub sends it on every change and
several times a second. In every program it holds:

- the id of the current program start, which is new after a restart;
- the program's build;
- a digest of the hub configuration the program took up, or none;
- the reason the program ended the time before.

When a status is overdue or the connection has ended, the hub is lost. That
is the only failure every hub can show while its program runs: a puppet hub
has nothing else to report. The component disconnects a hub whose status is
overdue, and a hub is connected again only when the user asks.

### The puppet hub's part

To a puppet hub the host writes, beside the beat, the complete desired state:
a speed for each train motor and a state for each pulse motor, or none for a
pulse motor the session has asked no state for. The speeds come from the
[hub drivers](drivers.md#a-trains-hubs) of the trains the motors belong to.
The pulse motor states are the ones the session asks for,
and the component records each in [hardware state](#hardware-state) as it
writes it.

The hub runs its train motors at the given speeds. It pulses a pulse motor
when a state is given that differs from the state it last pulsed that motor
to.

A puppet hub's status adds nothing to the shared one. When the beat has not
changed for too long, the hub stops its train motors as its program ends.
