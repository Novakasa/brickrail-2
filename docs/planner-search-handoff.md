# Planner search: handoff

Written 2027-01-01 to carry a design discussion to another machine. It is a
working note, not part of the design; delete it once the discussion has
landed in `docs/design/planner.md` and `docs/STATUS.md`.

Nothing in the code has changed. The only edits so far are two inbox rows in
`docs/STATUS.md` and this note with its folder.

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

Run it with a limit, since it does not return:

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

Two fixes for two different costs of shuffling. Neither is prototyped.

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

## What this means for the inbox items

- **A price per unserved train.** No longer needed to end the search. What is
  left of it is a preference: today the most arrivals win and cost decides
  among those, and a price would let cost outweigh an arrival. That is the
  plan metadata idea, whether a plan may be given up and what being late
  costs, and it can be decided apart from the search.
- **A node or cost budget.** Stays, as the backstop for the positions-only
  search, with a result that tells a proven answer from giving up.
- **A passive plan.** Fits the same frame as a plan with no destination that
  the planner may still move.

## Open questions

- Is being unserved a priced property of the plan, or does the strict order
  stay: most arrivals first, then cost?
- Does each train draw from its own seed, or does a strategy keep one?
- Does an unserved train raise a notice?
- Do strategies publish an upcoming destination, so the planner sees that an
  arrived train will leave?
- What happens when two random strategies draw destinations that no pass can
  serve, and both trains stand for good?
- Does a pass still rerun on every input while an unserved train stands
  ready, once a pass is cheap?
- Settle this in conversation, or open an RFC for it?

## Next steps

1. Prototype both fixes against the frozen layout and against a goal that is
   far off but reachable, and compare state counts with the table above.
2. Decide the open questions the prototype does not answer.
3. Once confirmed, rewrite "The Search" and "Solutions" in
   `docs/design/planner.md`, then change `search_solution`.
4. Turn the repro into a kept test on a small fixture: more trains sent to a
   destination than it has blocks.
