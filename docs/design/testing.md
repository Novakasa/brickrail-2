# Testing

How brickrail-2 is tested: where tests attach, what they check, and what
drives them. The parts under test are described in the
[architecture](architecture.md).

## Where tests attach

Most tests are on the core. Its components are pure, so a test builds one,
feeds it inputs and reads what it emits; time is one of the inputs, and a run
is repeatable from its inputs alone.

A **boundary test** drives a core component through its public inputs only,
layout commands, control commands, marker hits and elapsed time, and judges it
by the changes and events it emits and the state a mirror reaches from them.
This is the boundary a host sits on, so a boundary test sees what a client
would see. [Interaction](interaction.md) has the boundary the UI sits on: its
tests hand it recognised gestures and pressed controls, and judge it by the
commands it gives and by what it shows. Tests beneath a boundary cover the
small pieces whose rule is local: the
primitives, the inverse of each kind of layout change, the motion of the
virtual driver.

Around the core the tests are thinner. The host has integration tests over
its client connection, running a simulation with virtual drivers and a fake
in place of Bluetooth. The WebAssembly wrapper has a smoke test. The UI has
few tests of its own.

## Fixtures and harnesses

A **fixture** is a small hand-built layout of a known shape with its blocks
and trains: a straight with a block at each end, an oval, an oval with a
siding. Tests start from fixtures.

A **drawn layout** is a layout drawn in the editor and kept with the tests
in its stored form. It brings what no fixture has: many blocks, levels, and
more trains than a destination has blocks.

A **harness** is an in-memory host. The control harness holds a
[session](architecture.md) and feeds it commands and elapsed time. The
editing harness holds an editor and a layout mirror that applies what the
editor emits. Both record everything emitted, in order, and both check the
invariants after every input.

## What is checked

Checks come in three kinds, set apart by where they can be stated.

A **local assumption** is something one step of code relies on at the moment
it runs: the entry it names exists, the value it replaces is the one it
expected. The core asserts these where it relies on them, so any test that
reaches a broken one fails.

An **invariant** is a relation over the whole layout or the whole of control
state that no single step relies on, so that breaking it may go unnoticed for
a long time. The harnesses state the invariants and check them between
inputs: that the layout is valid after every accepted layout command, that
each train holds exactly the tracks of the block it stands in or of the
footprints of its queued legs.

A **run property** is a statement about a whole run that holds at no single
moment: every train keeps making progress, and the same inputs produce the
same sequence of state events.

Two properties hold by construction and are guarded, with no test built to
search for their failure. A mirror equals its source because both change
through the one apply function on the same changes or events; the harnesses
assert it on every input. Undo restores the earlier layout because every
change carries both values and applying it checks the one it replaces; each
kind of change has a test of its inverse.

## What drives the tests

A **scenario test** is a hand-written sequence of inputs on a fixture that
asserts one specific outcome. Each behaviour of the simulation and each
validation, cascade and rejection of a layout command has scenario tests.

A **soak run** puts the trains of a fixture or a drawn layout under random
strategies and runs them for many ticks, checking the invariants after every
input and the run properties at the end. The strategies draw from a
destination for every block, or are the ones a drawn layout came with. The
soak run is where the properties that emerge from several trains sharing a
layout are tested: locking, commits, waiting and reversal, and that a pass
ends however the trains crowd the layout. A strategy draws from a seed, so a
soak run is named by its layout and its seeds, and a failing one is rerun
exactly.

An **edit walk** is the soak run's counterpart for editing: a seeded random
walk of layout commands from a fixture, each command generated against the
layout as it stands. A command names mostly what the layout has, so that it
lands, and now and then what the layout may lack, so that rejections are
walked too; batches, undo and redo are among the commands. The walk tests the
resolver's cascades against the layout's validity: the two state the same
rules independently, and the walk finds where they disagree. A rule a walk is
to enforce is therefore a rule in the layout's validity check. Along the way
it checks that an undo restores the layout it undoes and that a batch leaves
the layout its commands leave one by one. Many short walks are run from each
fixture, since removals cascade and a long walk empties its layout. Resolving
is a pure function of layout and command, so a failing step is reproduced by
the layout before it and the one command.

**Generated inputs** come from a property-testing library, which produces
sequences of inputs for the simulation and shrinks a failing sequence to a
short one. They cover what a soak run never produces: control commands at
arbitrary moments, uneven steps of time, and layout commands during a run. A
generated input names its targets as picks, such as the nth block, resolved
against the state as it stands when the input runs.

The layouts under test are the fixtures, the drawn layouts and what edit
walks make of the fixtures.
