//! The simulation driven through the in-memory harness: commands and marker
//! hits in, state events and driver instructions out.

use std::collections::BTreeSet;

use brickrail_core::editing::LayoutCommand;
use brickrail_core::layout::destination::Destination;
use brickrail_core::layout::strategy::{Policy, Strategy};
use brickrail_core::layout::train::TrainData;
use brickrail_core::primitives::*;
use brickrail_core::simulation::{
    ChangeRefusal, CommandError, ControlCommand, MarkerHitError, SimulationState, StateEvent,
    TrainState,
};
use brickrail_core::testing::*;
use brickrail_core::time::Duration;

const DT: Duration = Duration::from_millis(100);

fn schedule(destinations: Vec<DestinationID>, dwell: Duration) -> Strategy {
    Strategy {
        name: "schedule".to_string(),
        policy: Policy::Schedule {
            destinations,
            dwell,
        },
    }
}

fn random(destinations: Vec<DestinationID>, dwell: Duration, seed: u64) -> Strategy {
    Strategy {
        name: "random".to_string(),
        policy: Policy::Random {
            destinations,
            dwell,
            seed,
        },
    }
}

/// A destination for each block of the oval with siding.
fn every_block(f: &mut OvalWithSiding) -> Vec<DestinationID> {
    [f.top, f.bottom, f.siding]
        .into_iter()
        .zip(1..)
        .map(|(block, id)| destination(&mut f.layout, id, Destination::block(block)))
        .collect()
}

fn start(h: &mut Harness, train: TrainID) {
    h.command(ControlCommand::StartStrategy { train }).unwrap();
}

fn place(h: &mut Harness, train: TrainID, block: LogicalBlockID) {
    h.command(ControlCommand::PlaceTrain { train, block })
        .unwrap();
}

fn go_to(h: &mut Harness, train: TrainID, destination: Destination) {
    h.command(ControlCommand::SetDestination { train, destination })
        .unwrap();
}

fn run_until_standing(h: &mut Harness, train: TrainID) -> bool {
    h.run_until(DT, 10_000, |h| {
        h.train(train).is_standing() && h.sim.plan(train).is_none()
    })
}

#[test]
fn placing_acquires_the_block_section_and_nothing_else() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned_forward(f.a));

    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.a)));
    let expected: BTreeSet<TrackID> = (0..=2).map(|x| ew(x, 0)).collect();
    assert_eq!(h.sim.state().holdings(f.train), expected);
    assert!(matches!(h.events[0], StateEvent::PlaceTrain { .. }));
    h.check_invariants();
}

#[test]
fn placing_into_a_held_block_is_refused() {
    let f = oval();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.bottom));
    let result = h.command(ControlCommand::PlaceTrain {
        train: f.train_2,
        block: aligned_forward(f.bottom),
    });
    assert_eq!(
        result,
        Err(CommandError::BlockHeld {
            block: f.bottom,
            by: f.train_1
        })
    );
    h.check_invariants();
}

#[test]
fn a_destination_commits_a_leg_and_the_train_arrives() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned_forward(f.a));
    go_to(&mut h, f.train, Destination::block(f.b));

    // The leg is committed with its whole footprint held and handed to the driver.
    assert_eq!(h.train(f.train).legs().count(), 1);
    assert_eq!(h.sim.state().holdings(f.train).len(), 10);
    assert!(h.drivers[&f.train].is_moving());
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.b)));
    let expected: BTreeSet<TrackID> = (7..=9).map(|x| ew(x, 0)).collect();
    assert_eq!(h.sim.state().holdings(f.train), expected);
    assert!(!h.drivers[&f.train].is_moving());
    h.check_invariants();

    let hits = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::TrainMarkerHit { .. }))
        .count();
    let completions = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::CompleteLeg { .. }))
        .count();
    assert_eq!((hits, completions), (2, 1));
}

#[test]
fn locks_release_only_on_leg_completion() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned_forward(f.a));
    go_to(&mut h, f.train, Destination::block(f.b));

    // Run until the Entering marker is passed but not the Entered one.
    assert!(h.run_until(DT, 1000, |h| {
        matches!(
            h.train(f.train),
            TrainState::Driving { progress, .. } if progress.marker_index == 1
        )
    }));
    assert_eq!(h.sim.state().holdings(f.train).len(), 10);
    h.check_invariants();
}

#[test]
fn an_unreachable_destination_is_refused() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned_forward(f.a));
    // Facing forward and aligned, a can only be re-entered after two reversals
    // and a trip to b; a aligned backward is unreachable without a turnaround.
    let unreachable = LogicalBlockID {
        block: f.a,
        direction: BlockDirection::Aligned,
        facing: Facing::Backward,
    };
    let result = h.command(ControlCommand::SetDestination {
        train: f.train,
        destination: Destination::logical_block(unreachable),
    });
    assert_eq!(result, Err(CommandError::Unreachable));
}

#[test]
fn a_reversal_completes_without_moving_and_the_train_comes_back() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned_forward(f.a));

    let b_reversed = LogicalBlockID {
        block: f.b,
        direction: BlockDirection::Against,
        facing: Facing::Backward,
    };
    go_to(&mut h, f.train, Destination::logical_block(b_reversed));
    // The traversal has no marker of its own for Approaching, so the
    // reversal is committed along with it.
    assert_eq!(h.train(f.train).legs().count(), 2);
    assert!(h.train(f.train).legs().nth(1).unwrap().is_reversal());

    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(b_reversed));
    h.check_invariants();
    // The reversal completed on a marker hit of its own, as a hub would
    // report it: two hits for the traversal, one for the reversal.
    let hits = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::TrainMarkerHit { .. }))
        .count();
    let completions = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::CompleteLeg { .. }))
        .count();
    assert_eq!((hits, completions), (3, 2));

    go_to(&mut h, f.train, Destination::block(f.a));
    assert!(run_until_standing(&mut h, f.train));
    let a_reversed = LogicalBlockID {
        block: f.a,
        direction: BlockDirection::Against,
        facing: Facing::Backward,
    };
    assert_eq!(h.standing_in(f.train), Some(a_reversed));
    h.check_invariants();
}

#[test]
fn the_next_leg_is_committed_once_the_train_is_approaching() {
    let mut f = straight_two_blocks();
    // A travel marker gives the leg a to b four markers, so Approaching has
    // a marker of its own: the one the train passes first.
    f.layout
        .add_marker(
            ew(4, 0),
            brickrail_core::layout::marker::MarkerData::default(),
        )
        .unwrap();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned_forward(f.a));

    let b_reversed = LogicalBlockID {
        block: f.b,
        direction: BlockDirection::Against,
        facing: Facing::Backward,
    };
    go_to(&mut h, f.train, Destination::logical_block(b_reversed));
    assert_eq!(h.train(f.train).legs().count(), 1);
    assert_eq!(h.sim.state().holdings(f.train).len(), 10);
    h.check_invariants();

    // Passing the travel marker reaches Approaching and commits the reversal.
    assert!(h.run_until(DT, 1000, |h| {
        matches!(
            h.train(f.train),
            TrainState::Driving { progress, .. } if progress.marker_index == 1
        )
    }));
    assert_eq!(h.train(f.train).legs().count(), 2);
    assert!(h.train(f.train).legs().nth(1).unwrap().is_reversal());
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(b_reversed));
    h.check_invariants();
}

#[test]
fn a_held_block_makes_the_planner_take_the_alternative() {
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_2, aligned_forward(f.bottom));
    place(&mut h, f.train_1, aligned_forward(f.top));

    let either = Destination::blocks([f.bottom, f.siding]);
    go_to(&mut h, f.train_1, either);
    let TrainState::Driving { front, .. } = h.train(f.train_1) else {
        panic!("train 1 should be driving");
    };
    assert_eq!(front.target_block.block_id, f.siding);
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    assert_eq!(h.standing_in(f.train_2), Some(aligned_forward(f.bottom)));
    h.check_invariants();
}

#[test]
fn a_fully_held_route_commits_nothing_until_it_frees() {
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_2, aligned_forward(f.bottom));
    place(&mut h, f.train_1, aligned_forward(f.top));

    // Train 1 wants the bottom block, which train 2 holds: nothing to commit.
    go_to(&mut h, f.train_1, Destination::block(f.bottom));
    assert!(h.train(f.train_1).is_standing());
    assert!(h.sim.plan(f.train_1).is_some());
    h.run_until(DT, 50, |_| false);
    assert!(h.train(f.train_1).is_standing());

    // Train 2 wants the top block, which train 1 holds: a head-to-head on a
    // loop, and both stay put.
    go_to(
        &mut h,
        f.train_2,
        Destination::logical_block(aligned_forward(f.top)),
    );
    assert!(h.train(f.train_2).is_standing());
    h.run_until(DT, 50, |_| false);
    assert!(h.train(f.train_1).is_standing());
    assert!(h.train(f.train_2).is_standing());
    h.check_invariants();

    // Send train 1 to the free siding instead. Once it has fully entered,
    // the top block is released and train 2 commits on the spot.
    go_to(&mut h, f.train_1, Destination::block(f.siding));
    assert!(!h.train(f.train_1).is_standing());
    assert!(h.train(f.train_2).is_standing());
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    assert!(!h.train(f.train_2).is_standing());
    assert!(run_until_standing(&mut h, f.train_2));
    assert_eq!(h.standing_in(f.train_2), Some(aligned_forward(f.top)));
    h.check_invariants();
}

#[test]
fn a_marker_hit_from_a_standing_train_is_a_safety_fault() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned_forward(f.a));
    h.marker_hit(brickrail_core::driver::MarkerHit { train: f.train });
    assert_eq!(h.faults, vec![MarkerHitError::TrainStanding(f.train)]);
}

#[test]
fn a_schedule_strategy_keeps_a_train_circling_with_dwell() {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::block(f.bottom));
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![top, bottom], Duration::from_secs(2)),
    );
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.bottom));
    // Assigned but not started, the strategy assigns nothing.
    h.run_until(DT, 20, |_| false);
    assert!(h.train(f.train_1).is_standing());
    assert_eq!(h.wake_at, None);

    start(&mut h, f.train_1);
    assert!(h.drivers[&f.train_1].is_moving());
    // A client's mirror sees where the train is going and that its
    // strategy runs.
    let mirror = h.mirror();
    assert_eq!(mirror.plans[&f.train_1].source, Some(top));
    assert!(mirror.strategies[&f.train_1].running);
    assert_eq!(mirror.strategies[&f.train_1].due, None);

    // Arrive at the top, dwell, then leave again no earlier than the dwell.
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.top)));
    let arrived = h.now;
    assert_eq!(h.wake_at, Some(arrived + Duration::from_secs(2)));
    // While it dwells, the mirror holds the dwell and no plan.
    let mirror = h.mirror();
    assert!(!mirror.plans.contains_key(&f.train_1));
    assert_eq!(
        mirror.strategies[&f.train_1].due,
        Some(arrived + Duration::from_secs(2))
    );
    assert!(h.run_until(DT, 1000, |h| !h.train(f.train_1).is_standing()));
    assert!(h.now >= arrived + Duration::from_secs(2));
    assert!(h.now < arrived + Duration::from_secs(3));

    for _ in 0..3 {
        assert!(run_until_standing(&mut h, f.train_1));
        h.check_invariants();
        assert!(h.run_until(DT, 1000, |h| !h.train(f.train_1).is_standing()));
    }
}

#[test]
fn random_strategies_on_two_trains_keep_every_invariant() {
    let mut f = oval_with_siding();
    let stops = every_block(&mut f);
    for (train, seed) in [(f.train_1, 1), (f.train_2, 2)] {
        let s = strategy(
            &mut f.layout,
            seed as u32,
            random(stops.clone(), Duration::from_millis(500), seed),
        );
        assign(&mut f.layout, train, s);
    }
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.top));
    place(&mut h, f.train_2, aligned_forward(f.bottom));
    start(&mut h, f.train_1);
    start(&mut h, f.train_2);
    for _ in 0..3000 {
        h.step(DT);
        h.check_invariants();
    }
    // Two trains with fixed destinations on a loop can end up head to head,
    // so only some progress is required here; deadlock handling is open.
    let completions = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::CompleteLeg { .. }))
        .count();
    assert!(completions >= 4, "trains barely moved: {completions}");
}

#[test]
fn a_lone_random_train_keeps_moving() {
    let mut f = oval_with_siding();
    let stops = every_block(&mut f);
    let s = strategy(
        &mut f.layout,
        1,
        random(stops, Duration::from_millis(500), 3),
    );
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.top));
    start(&mut h, f.train_1);
    for _ in 0..3000 {
        h.step(DT);
        h.check_invariants();
    }
    let completions = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::CompleteLeg { .. }))
        .count();
    assert!(completions > 10, "train barely moved: {completions}");
}

#[test]
fn a_random_strategy_draws_from_its_destinations_and_never_where_it_stands() {
    let mut f = oval_with_siding();
    let top = destination(&mut f.layout, 1, Destination::block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::block(f.bottom));
    let s = strategy(
        &mut f.layout,
        1,
        random(vec![top, bottom], Duration::from_millis(200), 9),
    );
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.top));
    start(&mut h, f.train_1);
    for _ in 0..2000 {
        h.step(DT);
        h.check_invariants();
        // The siding is no destination of this strategy.
        assert_ne!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    }

    // Every plan serves a listed destination, and never the one the train
    // has just reached, so the two alternate.
    let sources: Vec<Option<DestinationID>> = h
        .events
        .iter()
        .filter_map(|e| match e {
            StateEvent::SetPlan {
                plan: Some(plan), ..
            } => Some(plan.source),
            _ => None,
        })
        .collect();
    assert!(sources.len() >= 4, "{sources:?}");
    assert_eq!(sources[0], Some(bottom));
    for pair in sources.windows(2) {
        assert!(pair[0].is_some() && pair[0] != pair[1], "{sources:?}");
    }
}

#[test]
fn the_same_inputs_yield_the_same_events() {
    let run = || {
        let mut f = oval_with_siding();
        let stops = every_block(&mut f);
        for (train, seed) in [(f.train_1, 7), (f.train_2, 11)] {
            let s = strategy(
                &mut f.layout,
                seed as u32,
                random(stops.clone(), Duration::from_millis(300), seed),
            );
            assign(&mut f.layout, train, s);
        }
        let mut h = Harness::new(f.layout.clone());
        place(&mut h, f.train_1, aligned_forward(f.top));
        place(&mut h, f.train_2, aligned_forward(f.bottom));
        start(&mut h, f.train_1);
        start(&mut h, f.train_2);
        for _ in 0..1500 {
            h.step(DT);
        }
        h.events
    };
    let a = run();
    let b = run();
    assert_eq!(a.len(), b.len());
    assert_eq!(a, b);
}

#[test]
fn the_snapshot_round_trips_through_json() {
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.top));
    go_to(&mut h, f.train_1, Destination::block(f.bottom));
    h.run_until(DT, 20, |_| false);

    let json = serde_json::to_string(h.sim.state()).unwrap();
    let back: SimulationState = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, h.sim.state());

    let events = serde_json::to_string(&h.events).unwrap();
    let back: Vec<StateEvent> = serde_json::from_str(&events).unwrap();
    assert_eq!(back, h.events);

    let layout = serde_json::to_string(&f.layout).unwrap();
    let back: brickrail_core::layout::Layout = serde_json::from_str(&layout).unwrap();
    assert_eq!(back, f.layout);
}

// ---- strategies as layout entities, and the layout changing under control --

#[test]
fn a_paused_strategy_keeps_the_train_standing_until_started_again() {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::block(f.bottom));
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![top, bottom], Duration::from_secs(1)),
    );
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.bottom));
    start(&mut h, f.train_1);
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.top)));

    h.command(ControlCommand::PauseStrategy { train: f.train_1 })
        .unwrap();
    assert_eq!(h.wake_at, None);
    h.run_until(DT, 100, |_| false);
    assert!(h.train(f.train_1).is_standing());

    start(&mut h, f.train_1);
    assert!(h.run_until(DT, 100, |h| !h.train(f.train_1).is_standing()));
    h.check_invariants();
}

#[test]
fn a_destination_edit_reaches_the_plan_that_serves_it() {
    let mut f = oval_with_siding();
    let d = destination(&mut f.layout, 1, Destination::block(f.bottom));
    let s = strategy(&mut f.layout, 1, schedule(vec![d], Duration::from_secs(60)));
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.top));
    start(&mut h, f.train_1);
    assert_eq!(h.sim.plan(f.train_1).unwrap().source, Some(d));
    let TrainState::Driving { front, .. } = h.train(f.train_1) else {
        panic!("train 1 should be driving");
    };
    assert_eq!(front.target_block.block_id, f.bottom);

    // Point the destination at the siding: the committed leg is driven to
    // its end and the plan beyond it is rebuilt.
    h.edit(&LayoutCommand::SetDestination {
        destination: d,
        data: Some(Destination::block(f.siding)),
    })
    .unwrap();
    let plan = h.sim.plan(f.train_1).unwrap();
    assert_eq!(plan.source, Some(d));
    assert!(plan.destination.matches(aligned_forward(f.siding)));
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    h.check_invariants();
}

#[test]
fn a_removed_destination_drops_the_plan_but_not_the_committed_legs() {
    let mut f = oval_with_siding();
    let d = destination(&mut f.layout, 1, Destination::block(f.bottom));
    let s = strategy(&mut f.layout, 1, schedule(vec![d], Duration::from_secs(60)));
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.top));
    start(&mut h, f.train_1);
    assert!(h.sim.plan(f.train_1).is_some());

    h.edit(&LayoutCommand::SetDestination {
        destination: d,
        data: None,
    })
    .unwrap();
    assert!(h.sim.plan(f.train_1).is_none());
    assert!(!h.train(f.train_1).is_standing());
    // The schedule lost its only entry, so nothing follows the committed leg.
    assert_eq!(
        h.sim.layout().strategies[&s],
        schedule(vec![], Duration::from_secs(60))
    );
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.bottom)));
    h.run_until(DT, 50, |_| false);
    assert!(h.train(f.train_1).is_standing());
    h.check_invariants();
}

#[test]
fn structural_changes_and_removing_a_placed_train_are_refused() {
    let f = oval();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.bottom));

    let result = h.edit(&LayoutCommand::RemoveBlock(f.top));
    assert!(
        matches!(result, Err(ChangeRefusal::Structural(_))),
        "{result:?}"
    );
    assert_eq!(
        h.edit(&LayoutCommand::SetTrain {
            train: f.train_1,
            data: None,
        }),
        Err(ChangeRefusal::TrainPlaced(f.train_1))
    );
    assert!(h.sim.layout().blocks.contains_key(&f.top));
    assert!(h.sim.layout().trains.contains_key(&f.train_1));

    // A train that is not placed goes.
    h.edit(&LayoutCommand::SetTrain {
        train: f.train_2,
        data: None,
    })
    .unwrap();
    assert!(!h.sim.layout().trains.contains_key(&f.train_2));
    assert_eq!(
        h.command(ControlCommand::PlaceTrain {
            train: f.train_2,
            block: aligned_forward(f.top),
        }),
        Err(CommandError::UnknownTrain(f.train_2))
    );
    h.check_invariants();
}

#[test]
fn a_train_defined_while_control_runs_is_placed_and_driven() {
    let f = oval();
    let mut h = Harness::new(f.layout.clone());
    let green = TrainID(3);
    h.edit(&LayoutCommand::SetTrain {
        train: green,
        data: Some(TrainData {
            name: "green".to_string(),
            strategy: None,
        }),
    })
    .unwrap();
    place(&mut h, green, aligned_forward(f.bottom));
    go_to(&mut h, green, Destination::block(f.top));
    assert!(run_until_standing(&mut h, green));
    assert_eq!(h.standing_in(green), Some(aligned_forward(f.top)));
    h.check_invariants();
}

#[test]
fn reassigning_a_strategy_resets_its_state_but_keeps_it_running() {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::block(f.top));
    let s1 = strategy(
        &mut f.layout,
        1,
        schedule(vec![top], Duration::from_secs(1)),
    );
    let s2 = strategy(
        &mut f.layout,
        2,
        random(vec![top], Duration::from_secs(1), 5),
    );
    assign(&mut f.layout, f.train_1, s1);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.bottom));
    // A fresh strategy has no runtime; starting it assigns the first stop.
    let run = |h: &Harness| h.sim.strategy(f.train_1).map(|s| (s.running, s.step));
    assert_eq!(run(&h), None);
    start(&mut h, f.train_1);
    assert_eq!(run(&h), Some((true, 1)));

    h.edit(&LayoutCommand::SetTrain {
        train: f.train_1,
        data: Some(TrainData {
            name: "red".to_string(),
            strategy: Some(s2),
        }),
    })
    .unwrap();
    assert_eq!(h.sim.layout().trains[&f.train_1].strategy, Some(s2));
    assert_eq!(run(&h), Some((true, 0)));
    assert!(h.sim.plan(f.train_1).is_some(), "the current plan is kept");

    // Removing the strategy unassigns it, and its runtime goes too.
    h.edit(&LayoutCommand::SetStrategy {
        strategy: s2,
        data: None,
    })
    .unwrap();
    assert_eq!(run(&h), None);
    assert_eq!(
        h.command(ControlCommand::StartStrategy { train: f.train_1 }),
        Err(CommandError::NoStrategy(f.train_1))
    );
    h.check_invariants();
}

// ---- switches ------------------------------------------------------------

#[test]
fn a_switch_is_set_by_command_unless_a_train_holds_its_track() {
    let f = oval_with_siding();
    let (top, siding, train) = (f.top, f.siding, f.train_1);
    // Eastbound at (0,0) the oval goes on along the bottom or into the
    // siding.
    let switch = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let mut h = Harness::new(f.layout);
    let branches = h.sim.layout().branches(switch);
    assert_eq!(branches.len(), 2);
    assert_eq!(h.sim.switch_position(switch), Some(branches[0]));

    let set = |h: &mut Harness, position| h.command(ControlCommand::SetSwitch { switch, position });
    set(&mut h, branches[1]).unwrap();
    assert_eq!(h.sim.switch_position(switch), Some(branches[1]));
    assert_eq!(
        h.events.last(),
        Some(&StateEvent::SetSwitch {
            switch,
            position: branches[1]
        })
    );
    // Setting it to where it is changes nothing.
    let events = h.events.len();
    set(&mut h, branches[1]).unwrap();
    assert_eq!(h.events.len(), events);
    h.check_invariants();

    // Only a branch of the switch is a position, and only a switch has one.
    let elsewhere = ew(3, 0).get_connection_to(ew(4, 0)).unwrap();
    assert_eq!(
        set(&mut h, elsewhere),
        Err(CommandError::NotABranch {
            switch,
            position: elsewhere
        })
    );
    let plain = SwitchID(toward(ew(3, 0), Cardinal::E));
    assert_eq!(
        h.command(ControlCommand::SetSwitch {
            switch: plain,
            position: elsewhere
        }),
        Err(CommandError::UnknownSwitch(plain))
    );

    // A train on its way over the switch holds it where it is.
    place(&mut h, train, aligned_forward(top));
    go_to(&mut h, train, Destination::block(siding));
    assert!(!h.train(train).is_standing());
    assert_eq!(
        set(&mut h, branches[0]),
        Err(CommandError::SwitchHeld { switch, by: train })
    );
    assert!(run_until_standing(&mut h, train));
    set(&mut h, branches[0]).unwrap();
    h.check_invariants();
}
