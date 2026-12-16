# Layout

The [layout](architecture.md) is what the user authors and the [train
simulation](train-simulation.md) runs on: the model of the physical track,
tracks, connections, switches, markers and blocks, with the graphs derived
from them,
and the trains, destinations and strategies that run on it. This file
describes both; [editing](editing.md) describes how the layout changes.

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

The layout holds an entry for every switch, carrying the switch's
configuration. Which branch a switch is set to, its
[position](train-simulation.md), is control state. A renderer shows it on the
rail, at the switch.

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

Blocks, trains, destinations and strategies are the **named** kinds: every
one of them has a name, given when it is made and the user's to change, and
no two of one kind share theirs. A kind is named or it is not; none has
names for some of its own and not for others.

A **train definition** is what the layout holds of a train, such as its name
and its home block. A train exists from its definition and is placed on the track
by its home block, a block with a heading that is no other train's
home; where it stands and what it drives are simulation state. Destinations
and strategies, and what a train and its home block are, are defined in the
[train simulation](train-simulation.md) design.
