# Planner search: handoff

Written 2027-01-01 to carry a design discussion to another machine. It is a
working note, not part of the design; delete it once the discussion has
landed in `docs/design/planner.md` and `docs/STATUS.md`.

Both fixes are prototyped; see [Prototype results](#prototype-results). The
prototype is uncommitted: `brickrail-core/src/simulation/planner.rs`, every
addition marked `PROTOTYPE`, and the throwaway test
`brickrail-core/tests/zz_repro.rs`. The design is unchanged.

## The problem

With several trains on the default strategy, the app freezes for good on the
layout `bridge_and_layers_trains`. It is not an infinite loop. One planner
pass runs a search that cannot finish in practice.

The situation at the freeze:

- All three trains follow the default random strategy and have all drawn the
  destination `city`, which has two blocks.
- No search state exists in which all three have arrived, so the search in
  `search_solution` (`brickrail-core/src/simulation/planner.rs`) has to
  exhaust before it falls back to the state in which the most have arrived.
- It has that state, two of three arrived at cost 69, after 181 states and
  under a millisecond. Everything after that is the attempt to prove the
  third train cannot arrive.

How the exhaustion grows, measured in a release build:

| Frontier cost | States | Time |
|---|---|---|
| 100 | 2,720 | 11 ms |
| 150 | 57,066 | 0.4 s |
| 180 | 239,728 | 4 s |
| 210 | 907,359 | 46 s |

The run was cut off past 1.25 million states with the frontier still rising
by one cost unit at a time. Memory grows with the state count, which is why
this moves to a machine with more of it.

The design says the search "ends without a bound set on it". That holds in
theory only. A state is dropped when another with the same positions is no
costlier in every running cost, every release cost and the penalties. Trains
that shuffle around trade those costs against each other, so the states that
no other state beats keep multiplying.

Each train has its own running cost, its own clock in effect. A train that
has not moved keeps every release cost the others leave behind relevant, so
two shuffle histories that end in the same positions are rarely comparable.

Two things make the freeze more likely:

- Every train on the default strategy draws from the strategy's one seed, so
  they tend to draw the same destination.
- A pass reruns on every input while an unserved train stands ready, so even
  a slow but finite exhaustion would be paid at every marker hit.

There is little middle ground, which matches what was seen in the app: a
pass with a full solution takes a few dozen states, one without never
returns on this layout.

## Reproducing it

The layout store is not in git, so the layout and its recorded state are
copied to `docs/planner-search-handoff/`.

Save this as `brickrail-core/tests/zz_repro.rs`. It is throwaway and must not
be committed.

```rust
use brickrail_core::simulation::ControlCommand;
use brickrail_core::stored::{decode_layout, decode_state};
use brickrail_core::testing::*;
use brickrail_core::time::Duration;

#[test]
fn repro() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/planner-search-handoff/");
    let name = "bridge_and_layers_trains";
    let read = |part: &str| std::fs::read_to_string(format!("{dir}{name}.{part}.json")).unwrap();
    let layout = decode_layout(&read("saved")).unwrap();
    let state = decode_state(&read("state")).unwrap();
    let trains: Vec<_> = layout.trains.keys().copied().collect();
    let mut h = Harness::with_persistent_state(layout, state);
    for &train in &trains {
        h.command(ControlCommand::StartStrategy { train }).unwrap();
    }
    for step in 0..20000 {
        let started = std::time::Instant::now();
        h.advance_by(Duration::from_millis(100));
        let elapsed = started.elapsed();
        if elapsed.as_millis() > 20 {
            eprintln!("step {step} took {elapsed:?}");
        }
    }
}
```

Run it with a limit, since it does not return. The file now in the working
tree is the comparison of the variants, not this one:

```sh
timeout 120 nix develop -c cargo test --release -p brickrail-core \
    --test zz_repro -- --nocapture
```

It hangs in the pass after step 4888, about 489 simulated seconds in. The
path inside the test was adjusted for this note and not run in this form;
the original read the same two files from the layout store.

The numbers above came from temporary `eprintln!` lines in `search_solution`:
the moving trains with their positions before the search loop, and the state
count, elapsed time and best state each time the popped state's cost crossed
a multiple of ten.

## Proposed direction

Two fixes for two different costs of shuffling.

### A positions-only search sets the goal

Whether a move is offered depends only on where the trains stand. Costs
decide when a move begins, never whether it can happen. So how many trains
can arrive together is a question about positions alone.

A first search over positions, with no costs, answers it exactly. Its states
are equal or not, so a shuffle back to the same positions is a plain revisit.
The cost search then takes that number as its goal, and the first state it
takes with that many arrived is the cheapest. It never has to exhaust. In the
frozen case it would stop at state 181.

This is the positions-only viability search already in the inbox. It is
exact, and it takes the place of the check before the search that asks
whether a train can reach its destination past the trains that stand.

Its own space is blocks to the power of trains: about 15,000 states for three
trains here, millions for five or six with a draw that cannot be served. A
budget stays as a backstop for that.

### The cost search is ordered by cost plus remaining distance

The first fix does nothing for a goal that exists but lies far off. The
search is cheapest first with no sense of direction, so every way of
wandering that costs less than the solution is expanded. By the table, that
is some 600,000 states below cost 200, and a solution of cost 200 for three
trains is plausible on a larger layout.

The fix is A\*: order the states by cost so far plus each train's own
shortest remaining distance to its destination, penalties included. The leg
graph already gives that distance through `distances_to`.

The cheapest cost is not affected:

- The distance never overestimates. It ignores every other train, and
  conflicts only add.
- It is consistent. A move lowers its train's remaining distance by at most
  what the move costs. States with the same positions have the same estimate,
  so dropping the costlier of them stays valid.

What needs care:

- When fewer trains can arrive than move, the estimate sums only as many of
  the smallest remaining distances as arrivals are still missing. Summing all
  would overestimate, since one train never arrives.
- Among solutions of equal cost, a different one may win than today. It stays
  deterministic, and a later pass still costs no more than what was left of
  the one before.

### Left alone for now

One clock for all trains in place of a running cost each would make states
with the same positions exactly comparable. It redefines the search state in
the design and multiplies the states by timing offsets. With the two fixes
above it is probably not needed.

## Prototype results

Measured on 2027-01-01 in a release build, on `bridge_and_layers_trains` run
for 2,000 simulated seconds with every train on the default strategy. Each
pass ran every variant on the same control state. Extra trains are copies of
train 0 placed in free blocks; the layout has 13 blocks.

### The two fixes, three trains

1,208 passes, 35 of them with a train that cannot arrive. The old search and
the ordering alone were cut off at 50,000 states.

| Variant | States, all passes | Most in a pass | Cut off | Slowest pass |
|---|---|---|---|---|
| Old | 2,313,421 | 50,003 | 35 | 1.4 s |
| Goal from positions | 564,431 | 41,431 | 0 | 0.37 s |
| Ordered by remaining distance | 1,779,262 | 50,004 | 35 | 1.3 s |
| Both | 29,611 | 860 | 0 | 0.16 s |
| Both, with the matching bound | 29,611 | 860 | 0 | 5 ms |

- Each fix covers a different case, as expected. The goal ends the passes
  that cannot serve every train; the ordering shrinks the passes that can,
  the worst from 38,661 states to 860.
- Every variant that ran to its end found the same arrivals and the same
  cost, in every pass of every run.
- The existing tests of `brickrail-core` pass with the proposed search in
  use.

### The positions-only search needs a bound to stop at

Exhausting the positions took up to 63,360 positions and 0.15 s with three
trains: a logical block has a direction and a facing, so the space is larger
than blocks to the power of trains.

A **matching bound** removes that. No more trains can arrive than a matching
seats, each in a block of its own that satisfies its destination and that no
standing train holds. Three trains drawn to the two-block city give two. The
positions search stops at the first positions with that many arrived, and
looks for them nearest first. It then saw at most 37 positions.

In no pass of any run did the matching allow more arrivals than the positions
search found. Where it does, as with two trains head on with no way past each
other, the positions search still has to exhaust, and needs its budget. That
case was not built or measured.

### More trains: the cost search needs a budget too

With both fixes and the matching bound, the search exact:

| Trains | Most states in a pass | Slowest pass |
|---|---|---|
| 3 | 860 | 5 ms |
| 4 | 9,190 | 64 ms |
| 5 | 15,018 | 0.14 s |
| 6 | 324,148 | 4.1 s |

The states kept for one set of positions stay few, at most 12. What grows is
the number of positions: the estimate ignores waiting, and every combination
of progress that costs less than the solution is expanded. The per-train
running costs are not what limits the search once it is ordered.

Weighting the estimate trades cost for states. Against the exact search on
the same passes, with five trains:

| Weight | States, all passes | Costlier solutions | Mean cost | Worst cost |
|---|---|---|---|---|
| 1.5 | 1,197,405 | 225 of 2,038 | +0.3 % | +13 % |
| 2 | 217,690 | 537 | +1.4 % | +24 % |
| 3 | 74,952 | 765 | +4.0 % | +50 % |

Committing from weighted solutions throughout costs arrivals. Destinations
given in the 2,000 seconds, three trains: 225 exact, 213 at weight 1.5 and 2,
197 at weight 3.

An **escalating budget** keeps the exact answer where it is affordable: the
search runs exact with a state budget, and when it hits the budget it runs
again at weight 1.5, then 2, 3 and 5. With a budget of 2,000 states:

| Trains | Passes not exact | Slowest pass | Destinations given |
|---|---|---|---|
| 3 | 0 of 1,208 | 6 ms | 225 |
| 5 | 136 of 2,477 | 26 ms | 278 |
| 6 | 463 of 2,715 | 46 ms | 297 |
| 7 | 1,080 of 2,669 | 0.23 s | 280 |

No pass hit the budget at its last weight. Exact with six trains gave 285
destinations, so the escalation cost no arrivals here. A budget of 5,000
states doubled the slowest pass and changed the arrivals by a few either way.
With seven trains most of the slowest pass is the positions search, which saw
up to 35,542 positions.

### What the prototype came to

`SearchOptions::PROPOSED`, which the working tree has in use:

1. The matching bound, from the destinations alone.
2. The positions-only search, nearest first, until that many have arrived or
   it has seen every position, within 50,000 positions. Cut short, the goal
   is the matching bound.
3. The cost search ordered by cost plus remaining distance, to that goal,
   within 2,000 states, escalating the weight.
4. Out of budget at the last weight, the state with the most arrived, the
   cheapest of those, as today.

Set `SearchOptions::IN_USE` to `OLD` for the search as it was.

A state takes about 9 µs. The search clones a map of release costs per state
and keys its fronts by a vector of positions, so there is room to make it
faster; none of that was tried.

## What this means for the inbox items

- **A price per unserved train.** No longer needed to end the search. What is
  left of it is a preference: today the most arrivals win and cost decides
  among those, and a price would let cost outweigh an arrival. That is the
  plan metadata idea, whether a plan may be given up and what being late
  costs, and it can be decided apart from the search.
- **A node or cost budget.** Stays, for both searches. The cost search needs
  one from six trains on this layout. Its result tells a proven answer from a
  weighted one and from giving up.
- **A passive plan.** Fits the same frame as a plan with no destination that
  the planner may still move.

## Open questions

From the prototype:

- Is a solution that is not the cheapest acceptable when the budget runs
  out? The design promises the cheapest, and that a later pass costs no more
  than what was left of the one before. A weighted solution keeps neither,
  and the second is what keeps trains from being sent back and forth. No
  shuffling showed in the arrivals counted, but it was not looked for
  directly.
- Which budget: a count of states, as prototyped, stays deterministic. The
  numbers 2,000 and 50,000 are first guesses.
- Does the positions-only search take the place of the check before the
  search? The prototype keeps the check, so a train that cannot reach its
  destination past the standing trains still stands as an obstacle.
- Does the design name the matching bound, or is it a detail of how the
  positions-only search stops?

From before:

- Is being unserved a priced property of the plan, or does the strict order
  stay: most arrivals first, then cost?
- Does each train draw from its own seed, or does a strategy keep one?
- Does an unserved train raise a notice?
- Do strategies publish an upcoming destination, so the planner sees that an
  arrived train will leave?
- What happens when two random strategies draw destinations that no pass can
  serve, and both trains stand for good?
- Does a pass still rerun on every input while an unserved train stands
  ready, once a pass is cheap? With five trains the passes took 5 s of the
  2,000 in all.
- Settle this in conversation, or open an RFC for it?

## Next steps

1. Decide the open questions.
2. Build a fixture where the matching allows more arrivals than the
   positions allow, and measure the positions-only search exhausting.
3. Once confirmed, rewrite "The Search" and "Solutions" in
   `docs/design/planner.md`, then write the search for keeping: the
   prototype's switches, records and statistics go.
4. Turn the repro into a kept test on a small fixture: more trains sent to a
   destination than it has blocks.
