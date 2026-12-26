# Train drivers

A driver carries out on a train what the
[train simulation](train-simulation.md) has decided for it. This file
describes the train driver and its interface to the simulation, and its two
kinds: the virtual driver, and the hub driver that drives a train through its
hubs. What a hub is, how a host keeps one running, and how hubs move anything
that is not a train are in the [hubs](hubs.md) design.

## The train driver

The **train driver** bridges the simulation and the physical or simulated
train. It receives leg data, executes it autonomously, and reports marker hits
back. The simulation state is hardware-agnostic: it reacts to marker hits
without knowing what produced them, so it behaves identically whether a hub
or a virtual driver drives the train. In a
[real run](architecture.md#modes-and-runs) a train whose sensor is bound to a
hub gets a hub driver; every other train, and every train of a virtual run,
gets a virtual driver.

### Interface

Simulation → driver: append a leg to the driver's queue, carrying the leg's
markers and the train's facing.

Driver → simulation: a **marker hit**, the sole driver-to-simulation signal,
reporting that the train passed a marker.

The driver does not report leg completion; the simulation infers it from the
Entered marker hit. A hardware train advances through its own leg queue locally
while the simulation derives its own state independently from the marker hits.

### Driver behavior

The driver keeps a queue of legs. Each leg carries its markers, with speed and
detection data, and a facing. The driver executes the legs in order, driving
at each marker's speed and reporting each marker hit to the simulation. It
goes straight on to the next queued leg, and slows and stops as its markers
run out where there is none or the next one turns the train around.

The driver's leg data holds only markers and facing: no block sections, block
identities or locks. The planner controls when a train proceeds by controlling
when it commits legs, and dispatch to the driver follows directly from a leg
entering the train's queue. Neither the queue nor the driver knows about locks;
the driver only knows whether it has more legs to execute.

## Virtual driver

The **virtual driver** simulates travel without hardware. It advances a
continuous position against the leg's marker positions at a simulated speed and
emits a marker hit whenever the position crosses the next marker. Marker
positions reflect actual layout distances, so simulated travel times are
consistent across legs of different lengths. Turning around takes a fixed time:
two markers at the same place, as on a reversal leg, are that time apart, so a
reversal leg is driven for a moment rather than over as it begins. It receives
the same leg data as the hub driver and produces the same events; the simulation
does not distinguish the two.

## Hub driver

The **hub driver** is the driver of a train whose sensor is bound to a
[hub](layout.md#hubs-and-what-they-drive). That hub executes the driver
behavior locally: it reacts to what the sensor detects, with no round trip to
the simulation. Committed legs are sent to the hub's leg queue, and the hub
reports each marker it passes, asynchronously. Only committed legs are sent,
so every leg on the hub is safe to traverse.

Each marker in a leg carries a speed name: Slow, Cruise or Fast. The hub
holds the train's speed configuration, which turns the name into motor
behavior.

On a [fault](#sensor-hub-protocol), such as an unexpected marker, the hub
stops its train. The fault goes to the session, not to the simulation, and
the outcome is an [emergency stop](train-simulation.md#emergency-stop). A hub
that has lost its host stops its train on its own.

The hub driver is part of the [hubs component](hubs.md#the-hubs-component).
The simulation names a train; the hub driver knows, by the
[bindings](layout.md#hubs-and-what-they-drive) in the layout, which hubs and
ports that is. What it exchanges with a hub travels by the
[hub protocol](hubs.md#the-hub-protocol), whose upper layer for a sensor hub
is [below](#sensor-hub-protocol).

### A train's hubs

The hub that carries the train's sensor is its
[sensor hub](hubs.md#hub-programs). The sensor hub's program runs the
[driver behavior](#driver-behavior) itself: it has a
[leg queue](train-simulation.md#leg-queue), reads the sensor, drives its own
motors, and decides when to slow and when to stop.

A train's remaining motors, those not on its sensor hub, are on
[puppet hubs](hubs.md#puppet-hub-protocol), which only run a motor at the
speed they are told. The hub driver computes that speed. Its inputs are the
legs it sent to the sensor hub and the count of markers the sensor hub
reports as passed. To these it applies the driver's speed rule (code:
`target_speed` in `driver.rs`), described under
[Marker Speed](train-simulation.md#marker-speed).

### Sensor hub protocol

The sensor hub protocol is the upper layer of the
[hub protocol](hubs.md#the-hub-protocol) for a sensor hub. Its desired state
holds two fields:

- The **epoch** is a counter the host increments to stop the train.
- The **leg window** is every leg the hub has not yet reported as accepted.
  Each leg has a sequence number: its place among the legs
  [committed](train-simulation.md#leg-queue) since the epoch began.

Its report holds:

- the current epoch;
- the count of legs accepted and the count of markers passed, both zero when
  an epoch starts;
- a fault, if there is one.

A **fault** is what a sensor hub raises when it meets something it should
not have, such as an unexpected marker. Only a sensor hub can raise one.

The hub behaves as follows:

- It accepts legs from the leg window in order, and only the leg with the
  next sequence number.
- On a new epoch it stops its motors, empties its leg queue, resets both
  counts and clears the fault.
- On a fault it stops its motors. The program goes on running and reporting,
  and the fault stays until the next epoch.

Nothing in the program may delay watching the sensor, as nothing may delay
[watching the beat](hubs.md#the-hub-protocol).

The hub driver reads two counts from a report:

- When the count of markers passed rises by n, n marker hits go to the
  simulation.
- When the count of legs accepted rises by n, those n legs leave the leg
  window.

A fault in a report it passes on to the session.

A program that restarts has lost its legs. The hub driver never sends legs a
second time.

### Stopping

When control mode ends, the host increments the epoch on every sensor hub and
sets the train motor speeds on every puppet hub to stop. Afterwards the hubs
are still connected and ready, and the pulse motors are as they were.

An emergency stop does the same, at once and whatever the trains are doing.
A hub the host cannot reach stops on its own, when the beat fails to arrive.
