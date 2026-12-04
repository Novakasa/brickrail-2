//! The simulation driven through the in-memory harness: commands and marker
//! hits in, state events and driver instructions out.

use std::collections::BTreeSet;

use brickrail_core::primitives::*;
use brickrail_core::simulation::{
    CommandError, ControlCommand, Destination, MarkerHitError, SimulationState, StateEvent,
    Strategy, TrainState,
};
use brickrail_core::testing::*;
use brickrail_core::time::Duration;

const DT: Duration = Duration::from_millis(100);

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

    let either = Destination {
        blocks: BTreeSet::from([f.bottom, f.siding]),
        direction: None,
        facing: None,
    };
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
    let f = oval();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.bottom));
    h.command(ControlCommand::SetStrategy {
        train: f.train_1,
        strategy: Some(Strategy::Schedule {
            destinations: vec![Destination::block(f.top), Destination::block(f.bottom)],
            dwell: Duration::from_secs(2),
        }),
    })
    .unwrap();
    assert!(h.drivers[&f.train_1].is_moving());

    // Arrive at the top, dwell, then leave again no earlier than the dwell.
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.top)));
    let arrived = h.now;
    assert_eq!(h.wake_at, Some(arrived + Duration::from_secs(2)));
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
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.top));
    place(&mut h, f.train_2, aligned_forward(f.bottom));
    for (train, seed) in [(f.train_1, 1), (f.train_2, 2)] {
        h.command(ControlCommand::SetStrategy {
            train,
            strategy: Some(Strategy::Random {
                dwell: Duration::from_millis(500),
                seed,
            }),
        })
        .unwrap();
    }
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
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned_forward(f.top));
    h.command(ControlCommand::SetStrategy {
        train: f.train_1,
        strategy: Some(Strategy::Random {
            dwell: Duration::from_millis(500),
            seed: 3,
        }),
    })
    .unwrap();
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
fn the_same_inputs_yield_the_same_events() {
    let run = || {
        let f = oval_with_siding();
        let mut h = Harness::new(f.layout.clone());
        place(&mut h, f.train_1, aligned_forward(f.top));
        place(&mut h, f.train_2, aligned_forward(f.bottom));
        for (train, seed) in [(f.train_1, 7), (f.train_2, 11)] {
            h.command(ControlCommand::SetStrategy {
                train,
                strategy: Some(Strategy::Random {
                    dwell: Duration::from_millis(300),
                    seed,
                }),
            })
            .unwrap();
        }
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
