# Interaction

Interaction is how the user points at the layout, selects parts of it and acts
on them. The [architecture](architecture.md) says the UI holds interaction
state only; this file defines that state, the core queries behind it, and how
the UI offers what can be done.

## Elements and shapes

An **element** is something the canvas shows of the [layout](layout.md) that
the user can point at: a track, a portal, a switch, an open end, a marker, a
block or a train. An **open end** is a directed track with no connection at
the end it heads toward. Elements are derived from the layout, which holds no
notion of them: an element is named by the layout ID of what it shows, a
portal by its connection and an open end by its directed track.

Every element has a **shape**: the area it takes on the canvas, in layout
coordinates. The core derives the shapes from the layout and the view carries
them, so what is drawn and what is picked are the same area; the UI chooses
only how a shape is styled. A marker is the exception: it is drawn a little
smaller than its shape, so that it is easy to point at.

- A track's shape is a band along its rail.
- A marker's is a circle at its track's centre.
- A portal's is in two parts, one at each of the track ends it connects. A
  hovered portal is drawn with a line linking the two, which is no part of
  its shape.
- A switch's lies around the track end that identifies it.
- An open end's lies at the end of its track's rail.
- A block's is a wider band around its whole section.
- A train's is in two parts: its home ring in the panel of its home block,
  and its symbol in the panel of the block it is in.

Every block has a **panel**: a pill on the edge of the block, beside the
middle of its rail and lying along it, that shows the trains that have to do
with the block. An end of the panel stands for that end of the block, so a
mark at one end belongs to a train whose sensor stops there and says which
way round the train stands. The **home ring** of the train whose home the
block is lies at such an end. While control runs, each train whose plan leads
to the block has a **goal ring** there, at the end its sensor is to stop at or
at both where either will do. The panel is no part of the block's shape, and
of the rings only the home ring can be pointed at.

A train's **symbol** lies in the middle of the panel of the block the train is
in: a capsule with the train's sensor as a dot in the end toward which the
sensor stopped, marked while control runs with what the train is doing. In
edit mode the train is where the [resting state](architecture.md) has it.

The home ring and the symbol are the train's two handles. The symbol selects
the train; the home ring never does. Dragged, the symbol moves the train:
while control runs it is sent
where it is let go, and in edit mode it is
[relocated](architecture.md) there. The home ring dragged moves the train's
home, in either mode. A tap on it takes the train home: while control runs
the train is sent there, and in edit mode it is relocated there.

On the rail, control state shows in the rail itself, on a branch a switch is
not set to cut as the rail's inner part is there. The track a train holds
has the train's colour, stronger in the stretch the train is in: the whole
section of its block while it stands, and while it drives up to the marker
it awaits, from the marker before that one on its way: the one its sensor
passed last. A train that turns around awaits that marker again: its
stretch is from it to the next marker of its block on the side the train's
body is on. Chevrons along the rail point
the way a driving train goes: ahead over all it is committed to, and behind
over the track it still holds.

Elements lie in **element order**, from the bottom: block, track, portal, switch
and open end, marker, train. They are drawn in that order, so a smaller element
lies on top of the larger one it sits on and each can be pointed at on its
own.

## Picking

**Picking** is the core query that answers what lies under a point. It takes
the point and a tolerance and returns the **pick stack**: every element whose
shape lies within the tolerance of the point. The elements whose shape holds
the point come first and those the tolerance alone reaches after them, each
group topmost in element order first. The tolerance thus saves a press that
would hit nothing and never takes one from the element it lands on. The UI
sets the tolerance by the kind of pointer, wider for a finger than for
a mouse.

## Selection

The **selection** is what the user has chosen to inspect or act on: one
element, or a set of tracks. The UI holds it apart from any
[tool](#tools). It stays through a change of tool, until the user clears it or
the layout loses what it names.

The select tool makes it:

- A tap selects the top of the pick stack, and a tap on nothing clears the
  selection. A tap on a train's home ring takes the train home instead, and
  does nothing where it stands there already.
- A drag that starts on a train carries it by the handle it starts on, and
  answers the pick request of that drag where it is let go.
- A drag starts on the first track in the pick stack, whatever lies above it,
  and selects the tracks from that one to the one under the pointer.
- A drag that starts where the pick stack has no track selects every track
  inside the box it spans.

A set of tracks that forms one chain of connected tracks is a section. The
core tells whether a set is one and gives it as a directed section, so the
selection itself carries no direction.

The editor's response to a command names the elements the command created, and
the selection can move to them: the tracks that became a block give way to
that block.

## Selection context

The **selection context** is what the selection means in the layout, derived
by the core. It holds:

- the elements the selection **covers**: a selected element itself, or for a
  set of tracks those tracks, the markers and switches on them, and every
  block whose whole section lies in the set;
- the section the set forms, if it forms one;
- the **related** elements: those one relation away from a covered element.

The relations run both ways:

| Element | Related to |
|---|---|
| Track | its marker, the switches, open ends and portals at its ends, the block it lies in |
| Portal | the two tracks it joins |
| Marker | its track, the block whose endpoint marker it is |
| Switch | the track whose end it is, the tracks its branches lead to |
| Open end | its track |
| Block | its tracks, its markers, the train whose home it is |
| Train | its home block |

Everything the UI offers for a selection is decided from its context.

## Hover and highlights

**Hover** is the element a press would act on. It is a preview and nothing
else: no behaviour depends on it, so a device without a hovering pointer loses
nothing but the preview. Over the canvas the active tool takes it from the
pick stack; a panel sets it for the element one of its controls stands for. A
gesture in progress shows its own preview and no hover.

A **highlight** is an element together with a role: selected, hovered,
[candidate](#actions) or added. The canvas draws an element by its roles, each
role with a look of its own, and an element can carry several. A candidate's
look lies over everything else on the canvas.

A [preview](editing.md) is drawn as the layout it gives, marked by its
difference so that it reads as not yet done: what it adds carries the role
added, and what it removes shows as its shape, where it was, in a look of its
own. Every preview is marked alike, that of a gesture in progress and that of
an action pointed at.

Feedback that names no element belongs to the tool that gives it and is that
tool's **overlay**: the cell and the ways on that the draw tool marks, the box
of a box selection.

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
the elements it would select.

A **pick request** is an action asking for one more choice on the canvas: the
block a train moves to, the open end a portal leads to. It names the kinds of
element it takes. While it stands, the **candidates** are highlighted: the
elements with which the action's command would be accepted. A press on a
candidate gives the action's next effect, a command or a further pick request;
a press anywhere else ends the request. Hovering a candidate whose effect is a
command shows that command's preview. A request that moves a train or its home
shows what dragging that handle of the train shows: it is the same request,
answered by a press where the drag answers it by letting go. The selection
stays as it was throughout.

A request may take several kinds, each candidate standing for a choice of its
own. Sending a train takes a block or one of a block's endpoint markers: the
block is a [destination](train-simulation.md) reached any way round, the
marker one reached so that the train stands facing forward with its sensor
past that marker, out of the block. A train that arrives facing backward has
its sensor at the same marker, inside the block, and reverses where it stands.
Relocating a train and moving its home take a marker only, which says which
way round as it does for sending: a block alone does not.

While a train is dragged to send or relocate it, its symbol shows in the
panel of the block it would come to: with its sensor on a marker, and without
on a block, which leaves the way round open.

## The inspector

The **inspector** is the panel that shows the selection. It holds:

- the fields of the selected element, each change to one a layout command; for
  a set of tracks, the count of what it covers;
- the actions the context offers;
- the related elements, each a control that selects its element when pressed
  and hovers it when pointed at.

The toolbar holds the actions that every context offers.
