# Planner

The planner chooses the legs it commits by searching for a way to bring all
trains to their destinations together. The
[train simulation](train-simulation.md) says what a plan is, what a commit
guarantees and how locks are held; this file says how the planner chooses.

## Passes

A **pass** is one run of the planner over control state: every placed train's
position, leg queue and plan. It searches for a way to bring every train to
its destination and commits the legs that way begins with.

A pass leaves nothing behind for the next. Each starts from control state
alone, so the same control state gives the same commits, and what a train has
already driven or waited for does not weigh on what it does next.

The planner sees plans and nothing behind them. A strategy acts on it only by
giving a train a destination, which changes what the next pass starts from.

## The Search

The search runs over **search states**. A search state says, for every placed
train, which logical block it stands in, together with the costs of getting
there (see [Cost](#cost)). In the first state every train stands at its plan
root: a train with legs in its queue is taken to have driven them, which it
will do whatever else happens.

A **move** takes one train out of the block it stands in: across one leg, or
through [passthrough-only](train-simulation.md#passthrough-only-and-non-reversible-blocks)
blocks across as many legs as it takes to end in a block the train may wait
in. A move is offered only when no block holds another train whose section a
footprint of its legs touches, or a track the move acquires
[fouls](layout.md#fouling). A move whose legs need one
[pulse motor](train-simulation.md#switch-positions) in both its states
cannot be driven and is never offered. The search goes from state to state one
move at a time, so a train that has moved always stands where it may wait.

A train with a plan moves in the search. A train without one stands where it
is, an obstacle to the others.

A train **arrives** when a move ends in a logical block that satisfies its
destination. An arrived train stands there for the rest of the search.

The moves that lead to a search state are in an order, not on a timetable.
Moves that do not wait on each other are driven at the same time.

## Cost

Cost stands in for time. Mostly it follows how long things take, but it is the
planner's own measure, and it also carries preferences that have nothing to do
with time.

A leg has, for each train, a **travel cost**, which stands in for how long
that train takes to drive it, and a **penalty**, a charge for something that
train would rather not do, such as reversing.

Each train has a **running cost**: the travel cost of its moves so far. A
train that stands starts at zero; a train with legs in its queue starts at the
travel cost of what it has left to drive.

Two legs **conflict** when their footprints share a track, a track of one
fouls a track of the other, or they need one pulse motor in different
states. The **release
cost** of a leg driven in the search is its train's running cost at the leg's
end. A move begins at the larger of its train's running cost and the release
cost of every leg driven before it that conflicts with one of its own, and
the train's running cost after the move is that plus the travel cost of its
legs. Waiting has no cost of its
own: a train that needs what another frees late cannot be ahead of it.

Penalties are summed apart from the running costs. A penalty is charged once,
to the train it belongs to, and never passes to the trains that wait on that
train.

The cost of a search state is the sum of every train's running cost plus the
penalties.

## Solutions

Where the trains stand decides whether a move is offered; costs only say when
it begins. So how many trains can arrive together is a matter of positions
alone. Before it looks at costs, a pass searches the positions the moves lead
to for the most moving trains that stand arrived together. That number is the
pass's **goal**.

The search then looks for the cheapest search state in which as many moving
trains have arrived as the goal says. A train's **remaining distance** is the
least travel cost and penalty that takes it from where it stands to its
destination with no other train on the layout. The search takes states in the
order of their cost plus the least remaining distance the arrivals still
missing come to, so the first state it takes at the goal is the cheapest
there is. A state is dropped when another with the same positions is no
costlier in any running cost, any release cost or the penalties.

Each of the two searches has a **budget**: a number of states it may come to,
so a pass ends whatever the layout and the plans.

- A search over positions that runs out of budget takes the most arrivals it
  has seen as the goal.
- A search for the cheapest state that runs out of budget starts again and
  gives the remaining distance more weight than the cost so far. That reaches
  the goal in fewer states, and the state it takes may not be the cheapest.
- When that runs out as well, the pass takes the moves by which the search
  over positions reached the goal.

A pass **serves** a train when the search brings it to arrive; a train with a
destination that the pass does not serve is **unserved**. There are two ways
to be unserved:

- Before the search, a train whose destination cannot be reached past the
  trains that stand as obstacles is unserved, and stands as an obstacle
  itself.
- When the goal is fewer trains than move, the trains that have not arrived
  in the state the pass takes are unserved. Their moves cost like any other,
  so in the cheapest state an unserved train has moved only where that let
  another train arrive.

The moves that lead to the state a pass takes are its **solution**.

## Commits

The planner commits from a solution and from nothing else. It goes through
the solution in order and commits a train's first move when the train is
ready for its [next leg](train-simulation.md#leg-queue), no earlier move
that conflicts with it is still to be driven and no pulse motor it needs is
[held](train-simulation.md#switch-positions) in its other state. A move that
waits is left for a later pass, which searches again from where the trains
then are.

Every committed leg begins a solution, so a commit never closes off an
arrival the pass had found. A pass without a solution commits nothing, and
the trains stand in their blocks once their queues are driven.

While the plans stay as they are and the searches stay within their budgets,
the solution of a pass costs no more than what was left of the solution
before it, so trains are not sent back and forth.
