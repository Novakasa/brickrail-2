# Layout Editing

Editing changes the [layout](layout.md). This file describes how a user's
edit becomes layout state, how it is undone, how every holder of the layout
stays in step, and what of it goes on while control runs. Edit mode and the
split between core, hosts and UI are in the [architecture](architecture.md).

## Commands and changes

A **layout command** is a user's intent to change the layout: add these
tracks, make a block from these two tracks, set this block's passthrough
speed, remove this track. It is valid only in edit mode. An edit in progress
accumulates in the UI and flushes as one command, so a command is as large as
one gesture: a dragged run of tracks is one command, and so is one field
changed in an inspector. A **batch** is a command made of commands that
applies as a whole or not at all.

An **entry** is one item of one of the layout's collections: a track, a
connection, a switch, a marker, a block, a train, a destination or a
strategy. A **layout change** is a primitive change to one entry: a track or
connection added or removed, or a switch, marker, block, train, destination
or strategy set from a previous value to a next one. A change carries both
values, so each change has an inverse that is itself a
change. Layout changes are the only way the layout changes. They play for the
layout the role [state events](architecture.md) play for simulation
state, and are a vocabulary of their own.

## Resolving

**Resolving** a command turns it into its changes against the current layout,
or rejects it with the reason. Resolution is a pure function of the layout and
the command and has no state of its own. It validates: a command that names a
track the layout does not have, or asks for a block whose section is not a
chain of at least two connected tracks, crosses a switch or shares a track with
another block, is rejected, and so is a connection that would make a switch
between two tracks of a block's section: the block and its configuration stay.
A block's section may be given either way round: it is stored in the one
order the [layout](layout.md) design names, each direction's configuration
staying with its way of travelling.
A home block the layout does not have, or whose block is another train's home,
is rejected.
A run of tracks lays what it can: it leaves such a connection out and keeps the
rest. It cascades: a command's changes include whatever keeps the layout valid
after it. A connection that gives a track end its second branch adds that end's
switch, and removing a connection that leaves a switch one branch removes the
switch. Adding a block sets its endpoint markers where none sit. Removing a
track removes its connections, its marker, and every block whose section runs
through it. Removing a block takes it out of every destination that names it
and clears it as a train's home, and a strategy loses the destinations that
are gone. Removing a strategy
unassigns it from every train and as the default. A command is rejected only
when its own intent cannot be met, never because of what depends on it.

A batch resolves in order, each command seeing the changes of those before it.
If any command in it is rejected, the batch is rejected and nothing is applied.

Resolving without applying is a query. The UI uses it while an edit is in
progress to learn whether the picks so far form a valid command and what else
that command would touch. Applying the resolved changes to a copy of a mirror
gives the UI a **preview**: the layout as it would be after the edit, drawn in
place of the true layout while the gesture lasts and discarded when the
command is flushed. The editor and its history never see a preview.

A preview's **difference** is what tells it from the true layout: the
[canvas handles](interaction.md) it adds and those it removes, the removed
ones with the shapes they had. The core derives it by comparing the canvas
handles of the two layouts. A handle is the same in both where it is of the
same kind and the same ID names its subject, which for all but a train's is
where it sits; a train's handle that sits elsewhere is removed where it was
and added where it is. Open ends are no part of the difference: one comes and
goes with the tracks around it.

## The editor and its mirrors

The **editor** is the core component that holds the authoritative layout and
its history. It resolves commands, applies their changes and emits them. It
is part of the [session](architecture.md), so the host that keeps the layout
store holds it; in the browser-only deployment that is the browser.

A **layout mirror** is a layout together with the one function that applies a
layout change to it. Any holder that applies the editor's changes in order
holds the same layout. A client that is not the editor's host holds a mirror,
runs geometry queries against it, and sends commands; its mirror changes only
by applying changes. The simulation holds a layout mirror as well, and is the
one holder that acts on what it applies: the changes it takes while control
runs reach its plans and strategies, as the [train
simulation](train-simulation.md) describes. The graphs derived from the
layout, the connection graph, the logical graph and the leg graph, are
recomputed from the layout when queried and never carried in changes.

## Editing in control mode

Layout commands stay open while control runs, within what the simulation can
take. Before anything is applied the session resolves the command, a query, and
asks the simulation whether it can take the resolved changes, another query.
The simulation takes changes to trains, destinations and strategies, with two
exceptions: one that takes a moving train off the track, by removing it or
clearing its home block, and one that places a train in a block another train
holds. It refuses changes to tracks, connections, switches, markers and
blocks, which its leg graph, lock table and committed legs are built on. The
answer thus depends on the
simulation's state as well as on the changes. A refused command is rejected
with the reason. An accepted one is applied by the editor, then by the
simulation, whose reaction produces state events like any other input.
Clients receive the layout changes before the state events, so an event never
names something a client has not yet seen. The session does this as one
sequence, so the editor, the simulation and every mirror stay in step without
ever rolling back.

## History

The editor's **history** is the list of applied commands, each with its
change list. Undoing a command applies the inverses of its changes in reverse
order; redoing re-applies the stored changes. Undo and redo are themselves
layout commands, so they reach every mirror as ordinary changes. A new command
after an undo discards what could have been redone. History is editor state:
not part of the layout, not in the file, not in any mirror. Clients learn
whether undo and redo are available from the editor's responses.

Saving, in either mode, records the history position; the layout is dirty
while the position differs from it. Loading a layout starts a new editor with
an empty history. Control mode keeps the history and adds to it the commands
made while control runs; an undo or redo resolves to changes like any command
and is unavailable while the simulation cannot take them. One layout has one
history, shared by every client editing it.

## Identity under edit

Tracks, connections, switches, markers and blocks are identified by where they
sit, so
nothing in the layout moves. Relocating tracks is their removal and
re-addition, together with the connections, markers and blocks that depended
on them.
