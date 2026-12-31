# Interaction

Interaction is how the user points at the layout, selects parts of it and acts
on them. The [architecture](architecture.md) says the UI holds interaction
state and the core defines it; this file says what that state is, what the
core derives from it, and how the UI offers what can be done.

## Interaction state

Interaction state is one value of the core: the selection, hover, the gesture
under way and the request that stands. Each client has its own. It is never
saved and no part of the editor's history.

It changes only by the inputs it is handed: the gestures the UI has
recognised, the controls pressed and pointed at, and word of what became of
the commands it gave. Handling an input changes the state and gives the
commands the UI is to send; interaction changes nothing but itself. What the
canvas shows beyond the layout and control state, the highlights, the grip,
the overlay and the preview of an edit, the core derives from the state.

The core writes no text. Words that become the user's data, such as the name
a new train is given, the UI hands it.

## Subjects and handles

A **subject** is something of the [layout](layout.md) the user can select and
act on, named by its layout ID: a block, a train, a destination. Selection,
hover, highlights and relations are all about subjects.

Not every subject is stored in the layout. A slot no track touches is one:
track is laid from it. The grid has no end, so there is no end of subjects,
and nothing may count on listing them all.

A **handle** is something visible that stands for one subject: a kind
together with that subject. The layout holds no notion of handles, and a
subject may have several, one or none. The kind decides where the handle
shows and what a tap and a drag on it give, each an effect like that of an
[action](#actions). No handle is selected itself.
_Avoid_: element.

A **canvas handle** has a **shape**: the area it is pointed at by, in layout
coordinates. The core derives the canvas handles and their shapes from the
layout and from the state it is given with it: control state says where a
train's symbol lies, and the selection whether a slot or a track has its
**grip**, a second handle of the selected slot or track from which a drag
lays track. A handle is picked by its shape. Not every subject has one: a
destination has none.

The handles of slots are as endless as the slots. The core never lists them
whole: it gives the one at a point, for picking, and those in a box, for
drawing.

A **panel handle** is a control in a panel that stands for a subject, such as
a row of the [inventory](#the-inventory). Pressed it selects its subject, and
pointed at it hovers it.

A train shows how loose the tie is. It has two canvas handles: its **symbol**
stands for the train where it is, and its **home ring** for its home. A tap
on the symbol selects the train and a drag moves it; a tap on the home ring
takes the train home and a drag moves its home. A train without a home has
neither, and is reached by its panel handle.

Canvas handles lie in **handle order**, a smaller handle on top of the larger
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
subject, or a set of tracks. It stays until the user clears it or the layout
loses what it names.

A tap gives what the top handle of the pick stack gives for a tap, for most
kinds the selection of its subject. A tap on nothing clears the selection. A
drag gives what the handle it starts on gives for a drag; where that is
nothing, it selects a set of tracks.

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
  set of tracks those tracks and what lies wholly on them;
- the section the set forms, if it forms one;
- the **related** subjects: those one relation away from a covered subject.

A relation joins two subjects of which one refers to the other, and runs both
ways: a block is related to the train whose home it is, a strategy to the
destinations it names. Following relations leads from any subject to those
that depend on it and those it depends on.

A related subject comes with its **relation**: what it is to the covered
subject. A relation read from its other end is its inverse: the block is the
train's home, the train the one the block is home of.

Everything the UI offers for a selection is decided from its context.

## Hover and highlights

**Hover** is the subject a press would act on. It is a preview and nothing
else: no behaviour depends on it, so a device without a hovering pointer loses
nothing but the preview. Over the canvas it is the subject of the top handle
of the pick stack; a panel handle pointed at sets it for its subject. A
gesture in progress shows its own preview and no hover.

A **highlight** is a subject together with a role, such as selected or
hovered. Every handle of the subject shows the roles it carries, and a
subject can carry several.

A [preview](editing.md) is drawn as the layout it gives, marked by its
difference so that it reads as not yet done. Every preview is marked alike,
that of a gesture in progress and that of an action pointed at.

Feedback that stands for no subject belongs to the gesture that gives it and
is that gesture's **overlay**, such as the box of a box selection.

## Gestures

A **gesture** is a tap or a drag on the canvas. The UI tells the two apart,
which takes the clock and the screen the core has none of, and hands the
core the gesture. What it does is decided there, by the handle it starts on
and by nothing chosen beforehand: laying track is a drag from a grip, not a
mode of the pointer. A slot or a track gives a drag no track itself, so the
tap that selects it is what brings up somewhere to lay track from, for a
finger as for a mouse.
_Avoid_: tool.

## Actions

An **action** is one thing the user can do. The core defines it as a function
of the selection context that gives the action's effect, one of:

- a layout command;
- a new selection;
- a pick request.

An action is offered where it gives an effect. One whose command the
[editor would reject](editing.md) is offered disabled, with the rejection as
its reason. Some actions, such as undo, give an effect in every context.

All actions sit in one list, and every place that offers them, a button, a
keyboard shortcut or a menu, reads that list. The core names what an action
is called as it is offered, and the UI has the words under that name. The key
that runs an action and where its control sits are the UI's. Hovering a
control for an action shows what it would do: the [preview](editing.md) of
its command, or hover on the subjects it would select.

A **pick request** is an action asking for one more choice on the canvas,
such as the block a train moves to. It is a value that names what is asked,
which alone says the kinds of canvas handle it takes and what an answer
gives. While it stands, the **candidates** are highlighted: the subjects with
which the action's command would be accepted. A press on a candidate's handle
gives the action's next effect, a command or a further pick request; a press
anywhere else ends the request. Hovering a candidate whose effect is a command
shows that command's preview. The selection stays as it was throughout.

A drag of a handle and a pick request can be the same request, answered by
letting go in the one case and by a press in the other: moving a train's home
is one.

A request may take several kinds, each standing for a choice of its own.
Where a request asks for a block a train is to stand in, the block's handle
stands for the block any way round and an endpoint marker for the block with
the [heading](train-simulation.md) toward that end.

## Hints

A **hint** is the one thing the pointer is doing or is at, named for the UI to
say in words: the request that stands, else the gesture under way, else the
control pointed at, else the canvas handle a press would act on. The core
derives it from interaction state, in the order in which the nearest thing is
taken back, and the wording is the UI's.

The **status bar** shows the hint at all times, and beside it why an edit
pointed at is refused. A control also says its own beside itself while it is
pointed at, as a **tooltip**: what it is, the key that runs it and why it
cannot be had. A device without a hovering pointer has no tooltips and loses
nothing else: the bar still says what a gesture does and what a request asks.

## Fields

A **field** is one part of a subject that the user can change. The core
defines it as a function of the subject: it gives the part's value, the
values it can be set to and, for an answer, the layout command that sets it.
An answer whose command the editor would reject is not committed and shows
the rejection as its reason.

A field has a kind, which decides the control it shows as: a text, a number
within bounds, a choice, a toggle, a reference to another subject, a list
whose rows are fields, a group of fields that belong together. A choice and
a reference offer every value there is, each with the rejection of its
command where the editor would reject it, and such a value is offered
disabled. A reference shows as a panel handle for the subject it names.

A reference may offer a [pick request](#actions) as another way to answer
it, and the field names that request. The pick need not ask for the kind of
subject the reference names: a strategy's stop names a destination, and its
pick asks for a block that stands for one.

A list that takes rows has a reference that adds one: answered from the
panel or by its pick, it gives the command that adds the row. A row may be
taken out, and where the order of the rows says something it may change
places with its neighbours.

A row of a list or a reference may offer something to do besides setting
its fields: an empty pulse motor slot of a switch offers to create its pulse
motor, and the hub reference of a part plugged in nowhere a hub to plug it
into. Like an [action](#actions) it gives a layout command, and it applies
where it is offered as an action applies to the selection.

A field may also be an **operation**: it holds no value and does one thing
when asked, which need not be a layout command. A hub has the
[discovery](hubs.md#hardware-state) its name is chosen from as one.

Every field and every row has an **address**, a value that names its place
in its subject. The UI reads nothing from an address. It hands the address
back with the user's answer, and the core gives the command.

The UI has a control for each kind of field and the words: what a field, an
option and what a row offers are called, each text under the name the core
gives it. It holds nothing else about any one field.

A reference that names nothing may have a subject that stands in, as the
[default strategy](train-simulation.md) does for a train with no strategy of
its own. It shows the panel handle of that subject and still says that it
names nothing. Naming nothing is a choice like any other the reference
offers.

Fields and relations are defined apart, and neither reads the other. What
joins them is one question the UI can ask of any two subjects: which
reference fields of the one name the other, and what command takes those
references out.

A field and a canvas handle that stand for the same part of a subject give
the same effect: a train's home is set by the pick request that dragging its
home ring answers.

The core describes each kind of subject once: its fields, its
[status](#the-inspector) and its [marks](#the-inventory). Every panel reads
that description, and the panels hold nothing about any one kind of subject
besides its words. The canvas stands apart: how each kind of thing is drawn
is the UI's.

A subject of a [named](layout.md) kind is called by its name, and its
description says once how that name is read and set: the name field and what
the subject is called both follow from it. A subject of any other kind is
called by the name of its kind and its ID.

## The inspector

The **inspector** is the panel that shows the selection. It holds the
status and the fields of the selected subject, the actions the context
offers, and the related subjects, each a panel handle, grouped by their
relation. The actions that every context offers sit outside it.

A related subject that a field of the selected subject shows as its panel
handle shows there and not among the related. One whose own fields name the selected
subject offers the command that takes those references out, however many
they are: a destination shown on a block can let go of that block there.

A subject's **status** is what control state and
[hardware state](architecture.md#layout-and-state) say of it, in pieces that
each say one thing whatever the others say: that a train stands in a block is
one piece, that it has a destination another. Like a mark it is derived and
never stored.

## The inventory

The **inventory** is the panel that lists subjects by kind. A row is a panel
handle with the subject's status and the actions offered for it, the same
ones the inspector shows of that subject when it is selected. What changes a
subject within itself, such as giving a switch another pulse motor slot, is
not an action: it sits at the [field](#fields) it changes, so a row offers
what reaches beyond its subject. The inventory is the way to a subject that
has no canvas handle, and it holds the actions that create one.

A piece of status can **need attention**, as a hub's failure does. A row
whose status needs attention is set apart, and its section unfolds.

A **mark** is a short flag on a row that says something the row's name does
not, such as that a strategy is the
[default strategy](train-simulation.md) or that a train has no home. Marks are
derived from the layout, control state and hardware state and are never
stored.

## Connecting mode

While the session is in
[connecting mode](architecture.md#modes-and-runs), what it waits for lies
over the canvas: the hubs with a binding, each as the inventory lists it, and
the action that ends the mode. A hub that failed is
[prepared](hubs.md#hardware-state) again from there.
