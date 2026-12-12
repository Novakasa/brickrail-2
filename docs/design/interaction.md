# Interaction

Interaction is how the user points at the layout, selects parts of it and acts
on them. The [architecture](architecture.md) says the UI holds interaction
state only; this file defines that state, the core queries behind it, and how
the UI offers what can be done.

## Subjects and handles

A **subject** is something of the [layout](layout.md) the user can select and
act on, named by its layout ID: a track, a connection, a switch, a marker, a
block, a train, a destination, a strategy or an open end. An **open end** is a
directed track with no connection at the end it heads toward. It is the one
subject that is not an [entry](editing.md) of the layout. Selection, hover,
highlights and relations are all about subjects.

A **handle** is something visible that stands for one subject: a kind
together with that subject. The layout holds no notion of handles, and a
subject may have several, one or none. The kind decides where the handle
shows and what a tap and a drag on it give, each an effect like that of an
[action](#actions). No handle is selected itself.
_Avoid_: element.

A **canvas handle** has a **shape**: the area it is pointed at by, in layout
coordinates. The core derives the canvas handles and their shapes from the
layout and the view carries them: a handle is picked by its shape, and the UI
draws it from that shape. Their kinds are the track, the **portal**, which
stands for a connection between two tracks that are not adjacent, the switch,
the open end, the marker, the block, and the two of a train. A connection
between adjacent tracks, a destination and a strategy have no canvas handle.

A **panel handle** is a control in a panel that stands for a subject: a row
of the [inventory](#the-inventory), a related subject in the
[inspector](#the-inspector), a [field](#fields) that refers to a subject.
Pressed it selects its subject, and pointed at it hovers it.

A train has two canvas handles: its **home ring**, which stands for its home,
and its **symbol**, which stands for the train where it is. In edit mode the
train is where the [resting state](architecture.md) has it. A tap on the
symbol selects the train; one on the home ring takes the train home: while
control runs the train is sent there, and in edit mode it is relocated there.
Dragged, the symbol moves the train: while control runs it is sent where it is
let go, and in edit mode it is [relocated](architecture.md) there. The home
ring dragged moves the train's home, in either mode. A train without a home
has neither handle.

Canvas handles lie in **handle order**, from the bottom: block, track, portal,
switch and open end, marker, train. A smaller handle lies on top of the larger
one it sits on, so each can be pointed at on its own.

## Picking

**Picking** is the core query that answers what lies under a point. It takes
the point and a tolerance and returns the **pick stack**: every canvas handle
whose shape lies within the tolerance of the point. The handles whose shape
holds the point come first and those the tolerance alone reaches after them,
each group topmost in handle order first. The tolerance thus saves a press
that would hit nothing and never takes one from the handle it lands on. The UI
sets the tolerance by the kind of pointer, wider for a finger than for
a mouse.

## Selection

The **selection** is what the user has chosen to inspect or act on: one
subject, or a set of tracks. The UI holds it apart from any
[tool](#tools). It stays through a change of tool, until the user clears it or
the layout loses what it names.

The select tool makes it:

- A tap gives what the top handle of the pick stack gives for a tap, for most
  kinds the selection of its subject. A tap on nothing clears the selection.
- A drag that starts on a handle of a train gives what that handle gives for
  a drag, and answers the pick request of that drag where it is let go.
- A drag starts on the first track in the pick stack, whatever lies above it,
  and selects the tracks from that one to the one under the pointer.
- A drag that starts where the pick stack has no track selects every track
  inside the box it spans.

A set of tracks that forms one chain of connected tracks is a section. The
core tells whether a set is one and gives it as a directed section, so the
selection itself carries no direction.

The editor's response to a command names the subjects the command created, and
the selection can move to them: the tracks that became a block give way to
that block.

## Selection context

The **selection context** is what the selection means in the layout, derived
by the core. It holds:

- the subjects the selection **covers**: a selected subject itself, or for a
  set of tracks those tracks, the markers and switches on them, and every
  block whose whole section lies in the set;
- the section the set forms, if it forms one;
- the **related** subjects: those one relation away from a covered subject.

The relations run both ways:

| Subject | Related to |
|---|---|
| Track | its marker, the switches, open ends and portals at its ends, the block it lies in |
| Connection | the two tracks it joins |
| Marker | its track, the block whose endpoint marker it is |
| Switch | the track whose end it is, the tracks its branches lead to |
| Open end | its track |
| Block | its tracks, its markers, the train whose home it is, the destinations that name it |
| Train | its home block, the strategy it follows |
| Destination | its blocks, the strategies that name it |
| Strategy | its destinations, the trains that follow it |

Everything the UI offers for a selection is decided from its context.

## Hover and highlights

**Hover** is the subject a press would act on. It is a preview and nothing
else: no behaviour depends on it, so a device without a hovering pointer loses
nothing but the preview. Over the canvas the active tool takes it from the
pick stack; a panel handle pointed at sets it for its subject. A gesture in
progress shows its own preview and no hover.

A **highlight** is a subject together with a role: selected, hovered or
[candidate](#actions). Every handle of the subject shows the roles it
carries, each role with a look of its own, and a subject can carry several.

A [preview](editing.md) is drawn as the layout it gives, marked by its
difference so that it reads as not yet done: the canvas handles it adds are
drawn as added, and those it removes show as their shape, where it was, in a
look of its own. Every preview is marked alike, that of a gesture in progress
and that of an action pointed at.

Feedback that stands for no subject belongs to the tool that gives it and is
that tool's **overlay**: the cell and the ways on that the draw tool marks,
the box of a box selection.

## Tools

A **tool** decides what a pointer gesture on the canvas does. The select tool
is the one in force by default. The draw tool lays track. The pan tool moves
the view with the gesture every other tool acts with. Tracks are removed by
selecting them and deleting the selection.

The view moves under every tool: by two fingers, the middle button, a
touchpad's scroll and the keyboard.

## Actions

An **action** is one thing the user can do. The UI defines it as a function of
the selection context that gives the action's effect, one of:

- a layout command;
- a new selection;
- a change of tool;
- a pick request.

An action is offered where it gives an effect. One whose command the
[editor would reject](editing.md) is offered disabled, with the rejection as
its reason. Undo, redo and the tools are actions that give an effect in every
context.

All actions sit in one list, and every place that offers them, a button, a
keyboard shortcut or a menu, reads that list. Hovering a control for an action
shows what it would do: the [preview](editing.md) of its command, or hover on
the subjects it would select.

A **pick request** is an action asking for one more choice on the canvas: the
block a train moves to, the open end a portal leads to. It names the kinds of
canvas handle it takes. While it stands, the **candidates** are highlighted:
the subjects with which the action's command would be accepted. A press on a
candidate's handle gives the action's next effect, a command or a further
pick request; a press anywhere else ends the request. Hovering a candidate
whose effect is a command shows that command's preview. A request that moves a
train or its home shows what dragging that handle of the train shows: it is
the same request, answered by a press where the drag answers it by letting go.
The selection stays as it was throughout.

A request may take several kinds, each standing for a choice of its own.
Where a request asks for a block a train is to stand in, a block's handle
stands for the block any way round and one of its endpoint markers for the
block with the [heading](train-simulation.md) of that end. Sending a train
and adding a block to a destination take either. Relocating a train and
moving its home take a marker only: both need a heading.

## Fields

A **field** is one part of an entry that the user can change. The UI defines
it, as it defines an action, as a function of the entry: it gives the part's
value and, for a new value, the layout command that sets the entry with that
part changed. A value whose command the editor would reject is not committed
and shows the rejection as its reason.

A field is of one of a few kinds:

- a text, a number or a duration, any of which may be optional;
- a choice among fixed alternatives;
- a reference to a subject, shown as a panel handle for it and set by
  choosing among the subjects of its kind, or by a pick request where they
  have canvas handles;
- a list, in order or as a set, whose rows are fields.

A field and a canvas handle that stand for the same part of an entry give the
same effect: a train's home is set by the pick request that dragging its home
ring answers.

The UI describes each kind of entry once: its name, its fields, its
[marks](#the-inventory) and the actions that create and remove it. The
inspector and the inventory both read that description.

## The inspector

The **inspector** is the panel that shows the selection. It holds:

- the fields of the selected subject, where it is an entry; for a set of
  tracks, the count of what it covers;
- the actions the context offers;
- the related subjects, each a panel handle.

The toolbar holds the actions that every context offers.

## The inventory

The **inventory** is the panel that lists the layout's trains, destinations
and strategies, each row a panel handle. It is the way to a subject that has
no canvas handle, and it holds the actions that create one.

A **mark** is a short flag on a row that says something the row's name does
not: that a strategy is the [default strategy](train-simulation.md), that a
train has no home. Marks are derived from the layout and from control state
and are never stored. Making a strategy the default is an action on the
selected strategy.
