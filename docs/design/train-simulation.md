# Train Simulation

The train simulation moves trains across a layout safely: it knows where every
train is, decides which moves are safe, and drives trains, physical or virtual,
through those moves. This file defines the model it works with, from layout
through movement to planning. The grid, tracks, connections and the logical
graph are defined in the [layout](layout.md) design, and the driver that
carries a train through its legs in the [drivers](drivers.md) design.

## Markers

A **marker** is a marked position on a track that a sensor on a train detects
as it passes over. Markers are the only feedback from the physical layout; every
train state transition is grounded in a marker detection.

- A track carries at most one marker, and the marker is identified by its track.
- A marker means nothing on its own. What passing it means is a property of
  each route leg that includes it (see Milestones).

A marker has a **marker color**, used only for hardware-level detection and
validation: the detected color is matched against the expected one as a safety
check. A marker may be a wildcard that matches any color. Colors carry no
simulation meaning.

## Blocks

A **block** is a user-defined continuous section of tracks that can safely
contain a whole train, modeled as in Rocrail. Everything outside the block can
be released to other trains.
_Avoid_: "block section" in the real-life dispatching sense.

- A block is defined by its **section**: an ordered list of directed tracks.
  Sections are static, stored in the layout.
- The section between a block's two endpoint markers is long enough to fully
  contain any train.

A **logical block** is a block together with a travel direction and facing.

### Endpoint Markers

A block owns two **endpoint markers**, one on the first track of its section
(marker A) and one on the last (marker B). They are spawned and removed with the
block and show the user where physical markers go.

### Blocks at Runtime

Blocks are the **lockable unit** of the simulation. Route legs are structured
around blocks (start block → travel → target block), and the planner uses block
identity to decide which sections to hold ahead of a train and when to release
the sections behind it: only once the train has fully entered the target block,
because only blocks are guaranteed to contain a whole train.

### Per-Direction Configuration

A block's configuration varies by travel direction, aligned with or against its
section. It carries the **passthrough speed**: the target speed for a train
passing through the block without intending to stop. Leg construction bakes the
passthrough speed for the relevant direction into the leg's markers; a train
that stops in the block has the driver override it (see Marker Speed). This
models speed adjustments for track features, such as slowing for curves or
climbing a ramp fast in one direction and descending slow in the other.

### Passthrough-Only and Non-Reversible Blocks

A block is **passthrough-only** for a [heading](#trains) when a train with
that heading never waits in it: the train enters only with its way out
already committed (see Leg Queue), so it occupies the block for a bounded
time. The flag is set per heading because a train standing in a block is
told from another only by which way round it stands; which way it came in
leaves nothing behind.

A **non-reversible** block is one no train reverses in.

The two are independent. A train may reverse in a block that is
passthrough-only for its heading: it keeps its heading through the reversal
and leaves again at once. A ramp is passthrough-only for both headings and
non-reversible.

### Train-Block Position States

A train's relationship to a block, its **train-block position state**, is one
of four:

1. **Outside** — the train is elsewhere.
2. **Entering** — the leading end has crossed the boundary, the trailing end
   has not fully entered.
3. **Entered** — the entire train is within the block.
4. **Exiting** — the leading end has crossed the far boundary, the trailing
   end has not fully left.

These states are defined by the train body relative to the block, not by the
sensor. A leg's Entering and Entered milestones (see Milestones) are the
detections at which the train is known to have reached the matching state.

### Canonical Enter Marker

The **canonical enter marker** of a block is the endpoint marker whose
detection means the train body has fully entered the block. Which one it is
depends on travel direction and facing:

| Travel direction       | Facing   | Enter marker |
|------------------------|----------|--------------|
| Aligned with section   | Forward  | B (far end)  |
| Aligned with section   | Backward | A (near end) |
| Against section        | Forward  | A (near end) |
| Against section        | Backward | B (far end)  |

A forward-facing sensor sits on the leading side, so it crosses the far
boundary once the body is inside. A backward-facing sensor sits on the trailing
side, so it crosses the near boundary only after the body has moved deep into
the block.

## Trains

A **train** (code: `TrainID`) is a physical or virtual train. What the user
sets of it is its [definition](layout.md) in the layout; where it stands and
what it drives are simulation state.

A standing train's **heading** is the direction through its block that it
would travel facing forward. It is the way round a train stands as the user
sees and chooses it: travel direction and facing give it together, and a
train that reverses where it stands keeps it.

A train's **home block** is the block it stands in when nothing else is known
about where it is, together with the heading the user sets it on the track
with. A train stands in its home block facing forward, so its travel
direction there is its heading; one set on the track the other way round is
relocated once control runs. A train is
**placed** exactly while it has a home block; a train without one is defined
and off the track. A block is the home of at most one train, and a block that
is passthrough-only for a heading is no train's home with that heading.

A train's **facing** says whether its sensor sits on the leading or trailing
side relative to its travel direction. Facing determines the canonical enter
marker of every block the train passes.

## Route Legs

A **route leg** is one block-to-block traversal and the atomic unit of train
movement. A train only ever moves across legs that have been committed to its
queue (see Train Control). Deciding _which_ legs a train takes is a planning
concern; planning produces legs and plays no part in moving the train.

### Sensor Trajectory and Train Body

A leg's **sensor trajectory** is the path the train's sensor follows from one
block's canonical enter marker to the next. Markers are collected along it,
since the sensor is what detects them.

The train has length: its body extends behind the sensor. A leg therefore also
carries the full sections of its start and target blocks, even though the sensor
traverses only part of them. Locking needs the whole block reserved so the body
fits, not just the tracks the sensor crosses.

### Leg Contents

Each route leg is self-contained and carries:

1. **Start block section** — the full section of the starting block.
2. **Travel section** — the tracks between the start and target blocks, from
   the sensor trajectory.
3. **Target block section** — the full section of the target block.
4. **Markers** — collected along the sensor trajectory, each with a speed.

### Milestones

A leg's markers run from the start block's enter marker to the target block's
enter marker, in travel order; the same physical marker ends one leg and starts
the next. A **milestone** is a point along the leg, counted from its ends, that
a train has reached once its progress is at or past that marker: Exited at the
second marker, where the start block's speed ends; Approaching at the
third-to-last, after which only the target block's markers remain; Entering at
the second-to-last; Entered at the last. A leg too short to have a marker of its
own for a milestone has reached it from the start, so on a short leg one marker
may reach several. Each consumer asks for the milestone it needs: leg completion
and lock release wait for Entered, a driver about to stop slows at Entering and
stops at Entered, and the planner commits the next leg at Approaching (see Leg
Queue).

### Marker Speed

Each marker in a leg has a **baked-in speed** (code: `TrainSpeed`, one of
Slow, Cruise, Fast), resolved at leg construction: the target speed after
passing this marker, determined by the milestones passing it reaches. It is the
start block's passthrough speed for the leg's direction until Exited, the target
block's from Entering on, and Cruise between. Speeds are resolved once when the
leg is built, so the driver receives exactly the speeds it needs without
consulting block data.

When a train comes to a stand at the end of its current leg, the driver
overrides the baked-in speeds: it slows after the Entering marker and stops
after the Entered marker. That is so when no next leg is queued, and when the
next leg has another facing, since the train turns around there. Baked-in speeds
apply only when passing through.

### Travel Section Markers

- A travel section has zero to many markers.
- With no marker near the target block, Entering falls on the previous marker
  along the trajectory, so a train about to stop slows earlier: a conservative
  fallback that preserves correctness.
- Extra markers in a travel section help show visual progress and do not change
  block state logic.

### Locking

Locking is a planner concern. Train movement never sees it: a leg in a train's
queue is driven on the assumption that nothing else is in the way, and it is the
planner's job to make that assumption true before committing the leg.

Each leg has a **footprint**, the tracks it needs exclusively: its start block
section, its travel section and its target block section.

The **planner** is the layer that turns plans into committed legs: it chooses
a train's next leg, acquires its footprint, and commits it to the leg queue.
How it chooses is the [planner](planner.md)'s own design; what a commit
guarantees is fixed here. It owns the **lock
table**, the per-track record of which train holds which track. Before
committing a leg, the planner acquires the leg's whole footprint. A train can
acquire a track only while no other train holds it or a track that
[fouls](layout.md#fouling) it, so a leg whose footprint overlaps or fouls
another train's holdings cannot be committed. The lock table records the
tracks a train runs over and nothing else: what a train's holdings foul is
closed to the others without being held.

A train holds, at any moment, the section of its position block (see Train
Position) plus the footprints of every leg in its queue. While a train is moving
its holdings are exactly the union of its queued footprints; while it stands
still they are exactly its block section. A train taking its position in a
block, on being placed or by relocation, acquires that block's section; a
block another train holds or fouls cannot receive it. When control begins the
trains stand where they are, also where two of them foul each other, and
either can leave: the tracks a train already holds it does not acquire
again.

A leg's footprint is held in full until the leg completes: the train has passed
the leg's Entered marker, so its whole body is inside the target block. Only
blocks are guaranteed to contain a whole train, so the Entered marker is the
first point at which the start block and travel section are provably clear. On
completion the leg leaves the queue and the position block becomes its target;
the planner then releases whatever the leg held that is neither the new position
block nor needed by a remaining leg of the same train. Completion depends only on
the Entered marker, so a train that reaches its target with an empty queue, at
its destination or waiting for the planner to acquire the next footprint, frees
the sections behind it and stands in its block until a leg is appended. The
planner learns of completion from the leg removal that movement performs;
movement never calls into the planner.

## Leg Construction

A leg connects two **adjacent** logical blocks: its sensor trajectory is a path
of logical tracks from one block's canonical enter marker to the next, with no
other enter marker in between. Leg construction is local and needs only that
path slice and the block data at both ends:

1. Resolve the full block sections of the start and target blocks.
2. Extract the travel tracks from the path slice.
3. Collect markers along the sensor trajectory.
4. Bake each marker's speed from the milestones it reaches.

A leg's block sections, markers and speeds depend only on the blocks it
connects, never on a larger path or plan it is part of.

### Leg Graph

All possible legs together form the **leg graph**: its nodes are logical blocks
and its edges are legs. Two nodes may be connected by several edges when parallel
track paths exist between the blocks. The leg graph is derived purely from the
layout's tracks, connections, markers, prohibited directions and blocks, and
changes only when they do.

The leg graph has no leg that takes a train along a
[prohibited direction](layout.md#tracks). A leg takes its train along the
whole section of both its blocks, so a prohibited direction inside a block
closes the block for that way of travelling, and no train reverses there to
head that way.

Planning operates on the leg graph, never on the track graph directly. Train
movement, the leg queue, leg completion and the driver, sees only the legs in a
train's queue and does not depend on where they came from.

## Train Control

Train behavior is driven by a layered model, from low level to high.

### Train Position

Every placed train has a **position block**: the logical block it last fully
entered. A train takes its position on being placed: when control begins, or
when it is given a home block while control runs, in which case it stands in
that home block.

When control begins, a train stands where [persistent
state](architecture.md) recorded it, and a recorded position always holds. A
train with nothing recorded stands in its home block if that block is free.
If a recorded train stands there, the train is **displaced**: it is put in a
free home block instead, and no two displaced trains end in the same block.
Every displaced train raises a [notice](#notices), since where it really
stands is the user's to check.

From then on the position block changes when a leg completes, becoming the
completed leg's target, and by **relocation**, which sets it directly while
the train's leg queue is empty, for a train the user has moved by hand. A
train is not relocated into a block that is passthrough-only for the heading
it would have there. A new
home block for a placed train leaves its position where it is. A train whose
home block is cleared leaves the track with its position, which it can only do
standing still.

The position block is always the start block of the front leg: appending to
an empty queue requires the leg's start block to equal the position block, and
appending to a non-empty queue requires it to equal the last queued leg's
target.

A train with an empty queue is standing still in its position block. A train
with a non-empty queue is executing the front leg, and its **leg progress** is
the last marker its sensor passed on that leg. A leg's first marker is the
position block's enter marker, already passed when the leg becomes the front
leg; each marker hit advances the progress by one marker. The milestones the
train has reached on its leg follow from its progress (see Milestones).

### Leg Queue

Each train has a **leg queue**: the legs it has committed to and not yet
completed, in traversal order. The **front leg** is the first in the queue, the
one the train is executing. **Leg completion** is the moment the train's sensor
passes the front leg's Entered marker: the leg leaves the queue and the position
block becomes its target. If another leg is queued it is now the front leg and
the train continues without stopping. If the queue is empty the train stands in
its position block until a leg is appended.

Appending a leg to the queue is the **commit**: only the planner commits, and
only once it holds the leg's footprint, so everything in the queue is safe to
traverse. The planner commits a train's next leg once the train stands, or has
reached Approaching on its front leg with nothing queued behind it: late enough
that the footprint ahead is held only for the tail of the current leg, early
enough that the driver has the next leg before it would slow for a stop. A
leg into a block that is passthrough-only for the train's heading is
committed only together
with the legs that follow it, as far as a block the train may wait in, so a
queue never ends where a train must not wait.
Movement, leg completion and the driver handoff, operates on the queue alone.
It has no notion of locks or of other trains; a leg in the queue is driven,
full stop.

### Plans

A **plan** is the record of where a train is going beyond what it has
committed to: the destination it serves. A train has at most one plan, and
the planner commits legs only for a train that has one. It commits them from
the train's **plan root**: the last queued leg's target block, or the
position block when the queue is empty.

A plan holds no route. Which legs take a train to its destination is the
planner's to choose at each commit, and to choose differently at the next as
the trains around it move. Only the committed queue is fixed.

### Destinations

A **destination** is a target a train wants to reach: a set of blocks of
which any one satisfies it, each with a heading or without. A block without a
heading is reached any way round: its logical blocks of either travel
direction and either facing all satisfy the destination. A block with a
heading is reached by the train standing there with that heading, facing
forward: one logical block satisfies it, and a train that comes in facing
backward reverses where it stands. A logical block satisfies no destination
when its block is passthrough-only for the heading a train has in it. A
destination may name no block, as a new one does: nothing satisfies it, and
it is unreachable until it names one. Destinations are part of the layout,
defined once and named, so that strategies can refer to them.

A train gets its destination from its strategy or is given one directly, and
with it a plan that serves that destination. If the destination a plan serves
changes, the plan serves it as changed; if the destination is gone, the plan
is dropped. Legs already committed are driven to their end either way.

### Strategies

The highest level of control decides over time where trains go. A
**strategy** is a pluggable policy that produces destinations and nothing
else: it never touches plans or legs. Strategies are part of the layout,
defined independently of trains and assigned to them; several trains may share
one, and a train has at most one. The layout may also name a **default
strategy**, which every train without an assignment of its own follows.

A **schedule strategy**, a fixed, repeating sequence of destinations with a
dwell between them, is one; a random strategy, which draws its next
destination from a set, is another.

Whether the strategy a train follows is **running**, **paused** or
**failed**, and until when the train **dwells** before the strategy sends it
on, are simulation state; the user starts and pauses the strategy. A running
strategy gives the train its next destination once its dwell at the previous
stop ends. If a destination is refused, the strategy gives its next at once
and a [notice](#notices) is raised; with none left it fails, raising a
notice, until the user starts or pauses it. When the strategy a train follows
changes, the new one starts afresh; its status and the train's current plan
are kept.

## Switch Positions

Switches are moved by [pulse motors](layout.md#hubs-and-what-they-drive).
Simulation state holds the state of each pulse motor and stores no switch
positions. A pulse motor is in one of its two states or **unknown**: pulse
motors give no feedback, so the simulation knows only the last state it set.
When control begins, a pulse motor has the state that
[persistent state](architecture.md) recorded, and is unknown when nothing is
recorded. A [real run](architecture.md#modes-and-runs) begins by telling the
hub of each bound pulse motor that state, so the hardware follows the
simulation.

The **position** of a switch is the branch it is set to: the branch a train
takes when it leaves the switch's track end. It is the branch whose mapping
in the [switch entry](layout.md#hubs-and-what-they-drive) equals the current
states of the pulse motors in the switch's slots. A switch has no position
when any of its slots is empty or holds a pulse motor that is unknown, or
when no branch maps the combination of states they are in. A switch without
slots never has a position: nothing moves it, and the user sets it by hand on
the table.

**Setting a switch** to a branch puts the pulse motor in each of its slots in
the state that branch requires, skipping the motors already known to be in
that state. A switch with an empty slot cannot be set.
Committing a leg sets each switch the leg reaches from its branching side to
the branch the leg uses. A switch the leg reaches through one of its branches
is not set: switches are sprung, so a train passes whatever the position. A
switch is also set directly, on request, to any branch.

What is actually set is a pulse motor, so switches that share a pulse motor
move together: setting one switch may change another's position, or leave it
without one. This coupling does not depend on hardware bindings. It is a
property of the physical layout.

A committed leg **holds** the pulse motors of the switches it sets, each in
the state the leg needs, until the leg completes. A leg that needs a held
pulse motor in its other state cannot be committed, and a direct request
that would change one is refused, so the switches of a committed leg stay as
the commit set them. A switch that a leg reaches through one of its branches
holds nothing: another leg or a direct request may move it while the train
passes, which a sprung switch allows. A train that stands holds no pulse
motor either. It stands within its block, and
[no switch lies inside a block's section](layout.md#blocks-on-the-grid), so
no switch moves under it.

## Notices

A **notice** is something that happened which the user should know about,
such as a displaced train. A notice says what it is about and leaves the
wording to the UI. It stands until the user dismisses it, so a user who looks
later still finds it.

A notice about the run ends with the run, as one about a strategy does. A
notice about the table outlives it: [persistent state](architecture.md#layout-and-state)
holds it, edit mode shows it by the resting state, and it stands in every
later run until it is dismissed. The notices of an
[emergency stop](#emergency-stop) are of this kind.

## Emergency Stop

An **emergency stop** stops all trains at once and ends control mode. It
happens when a hub reports a [fault](drivers.md#pilot-hub-protocol), such as an
unexpected marker, or when a hub of a real run has
[dropped out of ready](hubs.md#hardware-state). There is no resuming: control next
begins as it does after any other end.

The user can ask for an emergency stop too, in a virtual run as in a real
one.

An emergency stop raises [notices](#notices) that outlive the run. One says
why control stopped, unless the user asked for the stop. One is raised for
each train whose position is unverified, which the user must check: a train
that hardware was driving at the time, and the train the cause lies with,
such as the one whose hub raised the fault. A virtual train raises none.
Relocating a train dismisses the notice about its position.
