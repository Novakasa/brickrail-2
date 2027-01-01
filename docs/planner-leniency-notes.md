# Planner leniency and feedback: notes

Written 2027-01-01. A scratch record of a discussion that followed the
prototype of the planner's two searches and their budgets
([planner design](design/planner.md)). Nothing here is decided or part of
the design. None of it is prototyped or measured.

## Where the discussion stands

The search changes are in the design and the code. The ideas below are set
aside.

## Leniency belongs to strategies, in time

The question was whether giving plans leniency, such as patience or a price
for being unserved, would keep the search within its budgets and give users
more control.

- The cost search grows with the number of trains that must arrive together.
  Leniency saves search only where it lets a pass solve for fewer trains.
- A price per unserved train gives the search a ceiling in cost, but the
  states below the ceiling grow as before.
- Arrival times and lateness penalties change which solution is cheapest, not
  how many states there are.
- On the layouts tried, the budgets are hit regularly only from eight trains
  in 13 blocks, so search savings are a weak reason for any of this.

Parameters the planner would use are per pass, and a pass runs on every
input and starts from control state alone. A train deferred in one pass may
be served in the next, which a user cannot follow and which may send trains
back and forth. A price in cost units is hard to picture.

Users think in time and in what a train does next. So leniency would sit in
the strategy, in seconds: "unserved for 30 seconds, draw another
destination". The planner keeps its rule, most arrivals first and then cost,
and its budgets stay internal.

## What a strategy would need from the planner

A strategy cannot tell a train that waits its turn from an unserved one:
both stand with a plan and no committed legs. It would need one fact per
train: unserved, and since when.

- Being served is a statement about one pass. Only a committed leg is a
  promise. A served train becomes unserved when another plan changes, when
  the layout or a train's position changes, on a tie between solutions, or
  when a search ran out of budget.
- So the fact reads "continuously unserved since T". A patience timer runs
  while it holds and stops when it ends. Nothing is built on "served".
- It makes a pass leave something behind, and information flow from the
  planner back to strategies. Both are design changes.
- The same fact would feed a notice for an unserved train.

## Who has to act

What the planner can say about a train that does not arrive, by who could
change it:

| Case | Holds until | Fits |
|---|---|---|
| The destination cannot be reached on the track | a layout edit | refused when the plan is set, as today |
| Blocked by a train without a plan | the user acts | a notice |
| No reachable positions have it arrived | a plan changes | a notice |
| Blocked by trains that will move on | another train leaves | patience |

- The check before the search finds the second case, but counts trains that
  have arrived and dwell as standing. Those leave by themselves and would
  have to be told apart.
- The third case needs the positions-only search to finish and to report per
  train, not only a count.
- A case can turn into another, so each is derived again every pass.

## Smaller ideas

- A strategy does not draw a destination whose blocks are all held. It can
  check that from where the trains stand, with no feedback.
- A train the check before the search rules out stays a mover that cannot
  arrive: given no seat and no remaining distance, but moved aside
  where that lets another train arrive. The same shape as a passive plan.
- Whether a train that has arrived may be moved aside is a separate question
  and changes what arriving means.
- Deferring patient plans so that a pass solves for a few trains at a time
  would cut the search on crowded layouts, at the price of solutions that are
  not the best for all trains together.
