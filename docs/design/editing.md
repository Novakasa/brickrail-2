# Layout Editing

Editing changes the [layout](layout.md). This file describes how a user's
edit becomes layout state, how it is undone, how every holder of the layout
stays in step, and what of it goes on while control runs. Edit mode and the
split between core, hosts and UI are in the [architecture](architecture.md).

## Commands and changes

A **layout command** is a user's intent to change the layout: add these
tracks, set this block's passthrough speed. It is valid only in edit mode. An
edit in progress
accumulates in the UI and flushes as one command, so a command is as large as
one gesture: a dragged run of tracks is one command, and so is one field
changed in an inspector. A **batch** is a command made of commands that
applies as a whole or not at all.

A **layout change** is the lowest-level mutation of the layout: one thing
added or removed, such as a track, or set from a previous value to a next
one, such as a block. A change carries both values, so each change has an
inverse that is itself a change. Layout changes are the only way the layout
changes. They play for the
layout the role [state events](architecture.md) play for simulation
state, and are a vocabulary of their own.

## Resolving

**Resolving** a command turns it into its changes against the current layout,
or rejects it with the reason. Resolution is a pure function of the layout and
the command and has no state of its own.

It validates: a command that names something the layout does not have, or
that asks for something the layout cannot hold, such as a block whose section
crosses a switch, is rejected.

It cascades: a command's changes include whatever keeps the layout valid
after it. Removing a track removes every block whose section runs through it,
and a connection that gives a track end its second branch adds that end's
switch. A command is rejected only when its own intent cannot be met, never
because of what depends on it.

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
handles of the two layouts.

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
layout are recomputed from it when queried and never carried in changes.

## Editing in control mode

Layout commands stay open while control runs, within what the simulation can
take. Before anything is applied the session resolves the command, a query, and
asks the simulation whether it can take the resolved changes, another query.
The simulation takes a change it can react to, such as one to a strategy, and
refuses one to what its leg graph, lock table and committed legs are built
on, such as one to a track. The answer depends on the simulation's state as
well as on the changes: one that takes a moving train off the track is
refused. A refused command is rejected with the reason. An accepted one is
applied by the editor, then by the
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

Saving, in either mode, records the history position; the layout has unsaved
changes while the position differs from it. Loading a layout starts a new
editor with an empty history. Control mode keeps the history and adds to it
the commands made while control runs; an undo or redo resolves to changes like
any command and is unavailable while the simulation cannot take them. One
layout has one history, shared by every client editing it.

## Identity under edit

The parts of the physical track are identified by where they sit, so nothing
in the layout moves. Relocating tracks is their removal and re-addition,
together with what depended on them.
