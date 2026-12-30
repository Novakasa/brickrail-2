# Layout

The [layout](architecture.md) is what the user authors and what the
[train simulation](train-simulation.md) runs on: the model of the physical
track, tracks, connections, switches, markers and blocks, the graphs derived
from these, the trains, destinations and strategies that run on it, and the
hardware bound to it. This file describes all of them. How the layout changes
is [editing](editing.md).

## Grid

The layout lives on a square grid. A **cell** has integer coordinates and a
**layer**; layers let tracks cross or run above one another without touching.
Each cell has four **slots**, one per **cardinal** direction north, east,
south and west: the point at the middle of the side the cell shares with its
neighbour on that layer. Neighbouring cells share one slot between them.

## Tracks

A **track** (code: `TrackID`) occupies exactly one cell and joins two of its
four slots, so it has one of six **orientations**: two **straights**
(north–south, east–west) and four **diagonals** (one per pair of adjacent
slots). A track is identified by its cell and orientation; its textual name
has the form `x,y,layer|NS`.

A track is a waypoint, not a piece of rail. Its **chord** is the straight
line between the two slots it joins, and the chord's midpoint is the track's
**centre**. The rails pass through the centre tangent to the chord, and the
chord bounds how much room the connections at either end may take. Everything
placed on a track sits at its centre: its marker, a block's end, a train's
progress along a route. _Avoid_: curve, for a diagonal; a track does not bend
on its own.

A **directed track** is a track together with the end it is heading toward.
Every track has exactly two directed variants, each the opposite of the other.

A **prohibited direction** is a directed track that no train travels along.
Either direction of a track can be prohibited, which makes the track one-way,
or both. The [leg graph](train-simulation.md#leg-graph) is where a prohibited
direction takes effect.

## Connections

A **connection** joins two tracks end to end. A connection is **continuous**
when the two tracks sit in neighbouring cells and both face the slot they
share. Any other connection is a **portal**: it joins two tracks that are not
spatially adjacent, which is how a route continues across layers or across a
gap the grid cannot show. The simulation treats both kinds alike.

A continuous connection is the rail between two centres, and it is where the
layout bends. The two chords meet at the shared slot at a **turn** of 0, 45 or
90 degrees. The rail leaves one centre along its chord, rounds the corner with
a single circular arc tangent to both chords, and arrives at the other centre
along its chord. The arc takes a diagonal's half-chord on each side of the
corner, so a diagonal is arc from centre to centre and a straight keeps a
short straight stub at each end. The turn alone fixes the arc's
radius, so continuous connections come in a handful of shapes. A portal has
no shape and a fixed nominal length.

Connections carry the layout's geometry: length is measured along them, from
centre to centre, and they are what a renderer draws.

Connections are identified by their two directed tracks, each pointing toward
the other, with the pair normalized so that one connection has one identity.
Together they form the **connection graph**, an undirected graph whose
vertices are tracks, and every pathfinding structure is derived from it.

## Switches

A **switch** (code: `SwitchID`) is a track end with several connections, each
of them one of its **branches**. Switches follow from the connections: a track
end is a switch exactly while more than one connection leaves it, so a switch
appears when a second connection joins a track end and goes when its branches
fall to one. A switch is identified by its track end, the track directed
toward it. Each branch is named by where its track leads from the shared slot,
straight on, left or right, which is why orientations are few and bending is
confined to connections.

The layout has one entry per switch, which is the switch's configuration: for
each branch, the state that each of the switch's
[pulse motors](#hubs-and-what-they-drive) must be in. This mapping from
branch to motor states is per switch, so two switches that share one pulse
motor can have opposite mappings. A switch's
[position](train-simulation.md#switch-positions) is the branch it is set to.
It is derived from the states of the switch's pulse motors, which are
[control state](architecture.md#layout-and-state). A renderer draws
the position on the rail, at the switch.

## Fouling

Two tracks **foul** each other when their rails meet and no connection joins
them there: they touch the same slot without a connection between them
through it, or they are the two straights of one cell, which cross at its
middle. Two lines drawn across each other foul where they cross, and so do
the branch tracks of a switch, which leave one slot side by side.

Fouling follows from the tracks and connections, like switches do, and holds
no state of its own. It is what makes
[locks](train-simulation.md#locking) reach beyond the tracks a train runs
over.

## Blocks on the grid

A block's section is an ordered list of directed tracks; the directed section
for travel **against** the stored order is the reverse list with every track
flipped. A section runs from the lesser of its two endpoint tracks to the
greater, as the block's identity orders them, so its order follows from where
the block lies. A section has at least two tracks and ends on two different
ones, one for each endpoint marker, and a block is identified by the
normalized pair of these two endpoint tracks. No track belongs to two blocks,
and no connection inside a section is a branch of a switch: a switch may sit
at a block's outer end, where its branches lead away from the section, never
between two of its tracks. Everything else about blocks, markers and sections
is in the train simulation design.

## Logical tracks and the logical graph

A **logical track** is a directed track together with a facing: the full
state of a train's sensor on that track. The **logical graph** is the directed
graph over logical tracks on which pathfinding and leg construction operate.
It is built from the connection graph and the blocks by two rules:

- **Connections preserve facing.** Every connection yields edges for both
  facings and both travel directions: from a directed track facing the
  shared slot to the opposite of the directed track on the far side, with the
  same facing. Four edges per connection.
- **Reversal happens only inside blocks.** At each of a block's two endpoint
  tracks, a logical track is joined both ways to its reversed variant, the
  opposite directed track with the opposite facing. A train therefore changes
  travel direction only by stopping in a block and leaving the way it came,
  and doing so flips its facing. A
  [non-reversible](train-simulation.md#passthrough-only-and-non-reversible-blocks)
  block has no such join.

The logical graph depends only on the layout's tracks, connections and blocks,
and changes only when they do.

## Trains, destinations and strategies

The layout also holds what runs on the track and where it goes: each train's
definition, the destinations trains can be sent to, the strategies that assign
them, and which strategy, if any, is the default for trains without one of
their own. These are edited like the rest of the layout, with the same
commands, changes and history.

Blocks, trains, destinations, strategies, hubs and pulse motors are **named**
kinds: each of them has a name, which it is given when it is created and
which the user may change. A name is unique within its kind. Being named is a
property of the whole kind: no kind has some instances with a name and some
without.

A **train definition** is the layout's record of a train, such as its name,
its home block and [what drives it](#hubs-and-what-they-drive). A train
exists by its definition and is placed on the track by its home block. A home
block is a block together with a heading, and one home block serves at most
one train. A train's position and what it is driving are simulation state,
not layout. Destinations, strategies, the train and the home block are
defined in the [train simulation](train-simulation.md) design.

## Hubs and what they drive

The layout also holds the hardware that moves it. It describes the hardware
part by part, a part being a motor or a sensor. A part lives with its owner,
a train, or is a layout entry of its own, and each part is bound to a hub
separately.

A **hub** is a programmable brick with a Bluetooth radio and lettered ports.
Its layout entry holds a name, which is the Bluetooth name the hub is
discovered by. The entry does not say what the hub does: that
[follows from its bindings](hubs.md).

A **binding** assigns one part to one port of one hub. A part without a
binding is driven by no hardware and is otherwise the same.

Of the hardware, a train definition holds:

- its **motors**, any number, each with its binding and an inverted flag;
- its **speed configuration**: what each simulation speed
  ([Slow, Cruise, Fast](train-simulation.md#marker-speed)) means on this
  train's motors;
- its **sensor**, exactly one, with its binding, which detects
  [markers](train-simulation.md#markers);
- its **marker recognition**: how the sensor tells a marker from the track
  and one marker colour from another.

The parts of one train may be spread over several hubs, such as a second
motor on a hub of its own. The hub a train's sensor is bound to rides on
that train, so nothing but that train's parts can be bound to it.

An **accessory** is a part beside the track with a state that the simulation
sets. It is a layout entry of its own, with its binding. The one kind of
accessory is the pulse motor.

A **pulse motor** is a motor that is powered briefly to throw something over
and is unpowered afterwards. It has two **states**, a pulse length, a pulse
strength and an inverted flag. The flag swaps the two states, for a motor
mounted the other way round, and leaves every switch entry's mapping as it
is.

A [switch](#switches) entry has a **slot** for each pulse motor that moves
the switch. A slot holds one pulse motor or is empty, and a branch's mapping
gives a state for each slot. The mappings therefore stand before any pulse
motor is chosen, and they stay when the pulse motor in a slot is replaced or
removed. A switch with two branches needs one slot and a switch with three
needs two; a switch that nothing moves has none. One pulse motor may be in
slots of several switch entries, and those switches then move as one. Within
one entry it is in a single slot.

Switches come and go with the connections, so an entry can fall short of its
switch: a connection that gives a switch its third branch leaves the entry
with one slot and no mapping for the new branch. A branch without a mapping
cannot be set.
