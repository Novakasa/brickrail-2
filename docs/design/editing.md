# Layout Editing

Editing changes the [layout](layout.md). This file describes how a user's
edit becomes layout state, how it is undone, and how every holder of the
layout stays in step. Edit mode and the split between core, hosts and UI are
in the [architecture](architecture.md).

## Commands and changes

A **layout command** is a user's intent to change the layout: add these
tracks, make a block from these two tracks, set this block's passthrough
speed, remove this track. It is valid only in edit mode. An edit in progress
accumulates in the UI and flushes as one command, so a command is as large as
one gesture: a dragged run of tracks is one command, and so is one field
changed in an inspector. A **batch** is a command made of commands that
applies as a whole or not at all.

A **layout change** is a primitive change to one entry of one of the layout's
collections: a track or connection added or removed, or a marker, block or
train definition set from a previous value to a next one. A change carries
both values, so each change has an inverse that is itself a change. Layout
changes are the only way the layout changes. They play for the layout the
role [state events](train-simulation.md) play for simulation state, and are a
vocabulary of their own: a simulation client never sees a layout change while
control runs.

## Resolving

**Resolving** a command turns it into its changes against the current layout,
or rejects it with the reason. Resolution is a pure function of the layout and
the command and has no state of its own. It validates: a command that names a
track the layout does not have, or asks for a block whose section is not a
chain of connected tracks, is rejected. It cascades: a command's changes
include whatever keeps the layout valid after it. Adding a block sets its
endpoint markers where none sit. Removing a track removes its connections, its
marker, and every block whose section runs through it. A command is rejected
only when its own intent cannot be met, never because of what depends on it.

A batch resolves in order, each command seeing the changes of those before it.
If any command in it is rejected, the batch is rejected and nothing is applied.

Resolving without applying is a query. The UI uses it while an edit is in
progress to learn whether the picks so far form a valid command and what else
that command would touch. Applying the resolved changes to a copy of a mirror
gives the UI a **preview**: the layout as it would be after the edit, drawn in
place of the true layout while the gesture lasts and discarded when the
command is flushed. The editor and its history never see a preview.

## The editor and its mirrors

The **editor** is the core component that holds the authoritative layout and
its history. It resolves commands, applies their changes and emits them. The
host that owns the layout files embeds it; in the browser-only deployment that
is the browser.

A **layout mirror** is a layout together with the one function that applies a
layout change to it. Any holder that applies the editor's changes in order
holds the same layout. A client that is not the editor's host holds a mirror,
runs geometry queries against it, and sends commands; its mirror changes only
by applying changes. The graphs derived from the layout, the connection graph,
the logical graph and the leg graph, are recomputed from the layout when
queried and never carried in changes.

## History

The editor's **history** is the list of applied commands, each with its
change list. Undoing a command applies the inverses of its changes in reverse
order; redoing re-applies the stored changes. Undo and redo are themselves
layout commands, so they reach every mirror as ordinary changes. A new command
after an undo discards what could have been redone. History is editor state:
not part of the layout, not in the file, not in any mirror. Clients learn
whether undo and redo are available from the editor's responses.

Saving records the history position; the layout is dirty while the position
differs from it. Loading a layout starts a new editor with an empty history.
Control mode keeps the history, since the layout does not change while control
runs. One layout has one history, shared by every client editing it.

## Identity under edit

Tracks, connections, markers and blocks are identified by where they sit, so
nothing in the layout moves. Relocating tracks is their removal and
re-addition, together with the connections, markers and blocks that depended
on them.
