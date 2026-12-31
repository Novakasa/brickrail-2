//! The simulation driven through the in-memory harness: commands and marker
//! hits in, state events and driver instructions out.

use std::collections::BTreeSet;

use brickrail_core::editing::LayoutCommand;
use brickrail_core::layout::Layout;
use brickrail_core::layout::destination::Destination;
use brickrail_core::layout::hub::PulseMotorData;
use brickrail_core::layout::strategy::{Strategy, StrategyPolicy};
use brickrail_core::layout::switch::{BranchMapping, SwitchData};
use brickrail_core::layout::train::TrainData;
use brickrail_core::primitives::*;
use brickrail_core::simulation::{
    ControlCommand, ControlCommandError, LayoutChangeRefusal, MarkerHitError, Notice,
    SimulationState, StateEvent, StrategyStatus, TrainState,
};
use brickrail_core::testing::*;
use brickrail_core::time::Duration;

const DT: Duration = Duration::from_millis(100);

fn schedule(destinations: Vec<DestinationID>, dwell: Duration) -> Strategy {
    Strategy {
        name: "schedule".to_string(),
        policy: StrategyPolicy::Schedule {
            destinations,
            dwell,
        },
    }
}

fn random(destinations: Vec<DestinationID>, dwell: Duration, seed: u64) -> Strategy {
    Strategy {
        name: "random".to_string(),
        policy: StrategyPolicy::Random {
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
        .map(|(block, id)| destination(&mut f.layout, id, Destination::for_block(block)))
        .collect()
}

fn start(h: &mut Harness, train: TrainID) {
    h.command(ControlCommand::StartStrategy { train }).unwrap();
}

/// Places a train while control runs by giving it a home block.
fn place(h: &mut Harness, train: TrainID, block: DirectedBlockID) {
    set_home(h, train, Some(block)).unwrap();
}

fn set_home(
    h: &mut Harness,
    train: TrainID,
    home: Option<DirectedBlockID>,
) -> Result<(), LayoutChangeRefusal> {
    let data = TrainData {
        home,
        ..h.simulation().layout().trains[&train].clone()
    };
    h.edit(&LayoutCommand::SetTrain {
        train,
        data: Some(data),
    })
    .map(|_| ())
}

fn relocate(
    h: &mut Harness,
    train: TrainID,
    block: LogicalBlockID,
) -> Result<(), ControlCommandError> {
    h.command(ControlCommand::RelocateTrain { train, block })
}

fn against_backward(block: BlockID) -> LogicalBlockID {
    LogicalBlockID {
        block,
        direction: BlockDirection::Against,
        facing: Facing::Backward,
    }
}

fn aligned_backward(block: BlockID) -> LogicalBlockID {
    LogicalBlockID {
        block,
        direction: BlockDirection::Aligned,
        facing: Facing::Backward,
    }
}

fn recorded<const N: usize>(
    positions: [(TrainID, LogicalBlockID); N],
) -> std::collections::BTreeMap<TrainID, LogicalBlockID> {
    positions.into_iter().collect()
}

fn go_to(h: &mut Harness, train: TrainID, destination: Destination) {
    h.command(ControlCommand::SetDestination { train, destination })
        .unwrap();
}

fn run_until_standing(h: &mut Harness, train: TrainID) -> bool {
    h.run_until(DT, 10_000, |h| {
        h.train(train).is_standing() && h.simulation().plan(train).is_none()
    })
}

#[test]
fn placing_acquires_the_block_section_and_nothing_else() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));

    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.a)));
    let expected: BTreeSet<TrackID> = (0..=2).map(|x| ew(x, 0)).collect();
    assert_eq!(h.simulation().state().tracks_held_by(f.train), expected);
    assert!(matches!(h.events[0], StateEvent::PlaceTrain { .. }));
    h.check_invariants();
}

#[test]
fn placing_into_a_held_block_is_refused() {
    let f = oval();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.bottom));
    go_to(&mut h, f.train_1, Destination::for_block(f.top));
    assert!(run_until_standing(&mut h, f.train_1));

    // The top block is nobody's home, but train 1 stands in it.
    assert_eq!(
        set_home(&mut h, f.train_2, Some(against(f.top))),
        Err(LayoutChangeRefusal::BlockHeld {
            block: f.top,
            held_by: f.train_1
        })
    );
    assert_eq!(h.simulation().layout().trains[&f.train_2].home, None);
    assert!(h.simulation().state().train_state(f.train_2).is_none());
    h.check_invariants();
}

// ---- home blocks ---------------------------------------------------------

#[test]
fn control_begins_with_every_placed_train_in_its_home_block() {
    let mut f = oval();
    home(&mut f.layout, f.train_1, against(f.bottom));
    let h = Harness::new(f.layout.clone());

    assert_eq!(h.standing_in(f.train_1), Some(against(f.bottom).forward()));
    let section: BTreeSet<TrackID> = (1..=4).map(|x| ew(x, 0)).collect();
    assert_eq!(h.simulation().state().tracks_held_by(f.train_1), section);
    // A train with no home block is defined and off the track.
    assert!(h.simulation().state().train_state(f.train_2).is_none());
    assert!(h.simulation().state().notices.is_empty());
    assert!(h.events.is_empty(), "the seeded state is the snapshot");
    h.check_invariants();
}

#[test]
fn a_recorded_position_holds_over_the_home_block() {
    let mut f = oval();
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    home(&mut f.layout, f.train_2, against(f.top));
    let ghost = BlockID::new(ew(1, 0), ew(2, 0));
    let h = Harness::with_recorded_positions(
        f.layout.clone(),
        &recorded([
            (f.train_1, against_backward(f.bottom)),
            // A record of a block the layout has lost counts for nothing.
            (f.train_2, aligned_forward(ghost)),
        ]),
    );
    assert_eq!(h.standing_in(f.train_1), Some(against_backward(f.bottom)));
    assert_eq!(h.standing_in(f.train_2), Some(against_forward(f.top)));
    assert!(h.simulation().state().notices.is_empty());
    h.check_invariants();
}

#[test]
fn a_record_of_a_train_that_is_not_placed_counts_for_nothing() {
    let mut f = oval();
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    let h = Harness::with_recorded_positions(
        f.layout.clone(),
        &recorded([(f.train_2, aligned_forward(f.bottom))]),
    );
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.bottom)));
    assert!(h.simulation().state().train_state(f.train_2).is_none());
    assert!(h.simulation().state().notices.is_empty());
    h.check_invariants();
}

#[test]
fn a_train_whose_home_a_recorded_train_stands_in_is_displaced() {
    let mut f = oval();
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    home(&mut f.layout, f.train_2, aligned(f.top));
    // Train 2 was last seen in train 1's home; train 1 has no record.
    let mut h = Harness::with_recorded_positions(
        f.layout.clone(),
        &recorded([(f.train_2, aligned_forward(f.bottom))]),
    );
    assert_eq!(h.standing_in(f.train_2), Some(aligned_forward(f.bottom)));
    // Train 1 takes train 2's home, travel direction with it.
    assert_eq!(h.standing_in(f.train_1), Some(aligned(f.top).forward()));
    let notice = Notice::TrainDisplaced {
        train: f.train_1,
        block: aligned(f.top).forward(),
    };
    assert_eq!(h.simulation().state().notices, BTreeSet::from([notice]));
    h.check_invariants();

    // The notice says what happened, so relocating the train leaves it.
    relocate(&mut h, f.train_1, against_forward(f.top)).unwrap();
    assert_eq!(h.standing_in(f.train_1), Some(against_forward(f.top)));
    assert_eq!(h.simulation().state().notices, BTreeSet::from([notice]));
    h.check_invariants();
}

#[test]
fn a_displaced_train_follows_the_chain_to_the_first_free_home() {
    let mut f = oval_with_siding();
    let train_3 = train(&mut f.layout, 3, "green");
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    home(&mut f.layout, f.train_2, aligned(f.siding));
    home(&mut f.layout, train_3, against(f.top));
    // Train 2 stands in train 1's home and train 3 in train 2's.
    let h = Harness::with_recorded_positions(
        f.layout.clone(),
        &recorded([
            (f.train_2, aligned_forward(f.bottom)),
            (train_3, aligned_forward(f.siding)),
        ]),
    );
    assert_eq!(h.standing_in(f.train_1), Some(against_forward(f.top)));
    assert_eq!(
        h.simulation().state().notices,
        BTreeSet::from([Notice::TrainDisplaced {
            train: f.train_1,
            block: against_forward(f.top),
        }])
    );
    h.check_invariants();
}

#[test]
fn a_notice_is_dismissed_by_command() {
    let mut f = oval();
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    home(&mut f.layout, f.train_2, against(f.top));
    let mut h = Harness::with_recorded_positions(
        f.layout.clone(),
        &recorded([(f.train_2, aligned_forward(f.bottom))]),
    );
    let notice = *h.simulation().state().notices.first().unwrap();
    h.command(ControlCommand::DismissNotice { notice }).unwrap();
    assert!(h.simulation().state().notices.is_empty());
    assert_eq!(
        h.command(ControlCommand::DismissNotice { notice }),
        Err(ControlCommandError::UnknownNotice(notice))
    );
    // The train stays where it was put.
    assert_eq!(h.standing_in(f.train_1), Some(against_forward(f.top)));
    h.check_invariants();
}

#[test]
fn relocation_moves_a_standing_placed_train_to_a_free_block() {
    let mut f = oval();
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    home(&mut f.layout, f.train_2, against(f.top));
    let mut h = Harness::new(f.layout.clone());

    assert_eq!(
        relocate(&mut h, f.train_1, against_forward(f.top)),
        Err(ControlCommandError::BlockHeld {
            block: f.top,
            held_by: f.train_2
        })
    );
    set_home(&mut h, f.train_2, None).unwrap();
    assert_eq!(
        relocate(&mut h, f.train_2, against_forward(f.top)),
        Err(ControlCommandError::TrainNotPlaced(f.train_2))
    );
    relocate(&mut h, f.train_1, aligned_backward(f.top)).unwrap();
    assert_eq!(h.standing_in(f.train_1), Some(aligned_backward(f.top)));
    let section: BTreeSet<TrackID> = (1..=4).map(|x| ew(x, 2)).collect();
    assert_eq!(h.simulation().state().tracks_held_by(f.train_1), section);
    // The home block stays where the layout has it.
    assert_eq!(
        h.simulation().layout().trains[&f.train_1].home,
        Some(aligned(f.bottom))
    );

    go_to(&mut h, f.train_1, Destination::for_block(f.bottom));
    assert_eq!(
        relocate(&mut h, f.train_1, against_forward(f.top)),
        Err(ControlCommandError::TrainMoving(f.train_1))
    );
    assert!(run_until_standing(&mut h, f.train_1));
    h.check_invariants();
}

#[test]
fn a_new_home_block_leaves_a_placed_train_where_it_stands() {
    let mut f = oval();
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    let mut h = Harness::new(f.layout.clone());
    set_home(&mut h, f.train_1, Some(against(f.top))).unwrap();
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.bottom)));
    assert!(h.events.is_empty());
    h.check_invariants();
}

#[test]
fn clearing_the_home_block_takes_a_standing_train_off_the_track() {
    let mut f = oval();
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    let mut h = Harness::new(f.layout.clone());
    go_to(&mut h, f.train_1, Destination::for_block(f.top));
    assert_eq!(
        set_home(&mut h, f.train_1, None),
        Err(LayoutChangeRefusal::TrainMoving(f.train_1))
    );
    assert!(run_until_standing(&mut h, f.train_1));

    go_to(&mut h, f.train_1, Destination::for_block(f.top));
    set_home(&mut h, f.train_1, None).unwrap();
    assert!(h.simulation().state().train_state(f.train_1).is_none());
    assert!(h.simulation().state().tracks_held_by(f.train_1).is_empty());
    assert!(h.simulation().plan(f.train_1).is_none());
    assert!(h.simulation().layout().trains.contains_key(&f.train_1));
    h.check_invariants();

    // The block is free for another train, and the train can come back.
    place(&mut h, f.train_2, against(f.top));
    place(&mut h, f.train_1, aligned(f.bottom));
    h.check_invariants();
}

#[test]
fn a_destination_commits_a_leg_and_the_train_arrives() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    go_to(&mut h, f.train, Destination::for_block(f.b));

    // The leg is committed with its whole footprint held and handed to the driver.
    assert_eq!(h.train(f.train).committed_legs().count(), 1);
    assert_eq!(h.simulation().state().tracks_held_by(f.train).len(), 10);
    assert!(h.is_moving(f.train));
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.b)));
    let expected: BTreeSet<TrackID> = (7..=9).map(|x| ew(x, 0)).collect();
    assert_eq!(h.simulation().state().tracks_held_by(f.train), expected);
    assert!(!h.is_moving(f.train));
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
    place(&mut h, f.train, aligned(f.a));
    go_to(&mut h, f.train, Destination::for_block(f.b));

    // Run until the Entering marker is passed but not the Entered one.
    assert!(h.run_until(DT, 1000, |h| {
        matches!(
            h.train(f.train),
            TrainState::Driving { progress, .. } if progress.marker_index == 1
        )
    }));
    assert_eq!(h.simulation().state().tracks_held_by(f.train).len(), 10);
    h.check_invariants();
}

#[test]
fn an_unreachable_destination_is_refused() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    // A train keeps its heading on a straight: without a turnaround it
    // never stands in a headed the other way.
    let result = h.command(ControlCommand::SetDestination {
        train: f.train,
        destination: Destination::for_headed_block(against(f.a)),
    });
    assert_eq!(result, Err(ControlCommandError::DestinationUnreachable));
}

#[test]
fn a_reversal_completes_without_moving_and_the_train_comes_back() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    // Set on the track the other way round, the train travels to b facing
    // backward and reverses there to stand with its heading.
    relocate(&mut h, f.train, aligned_backward(f.a)).unwrap();
    let b_reversed = against_forward(f.b);
    go_to(&mut h, f.train, Destination::for_headed_block(against(f.b)));
    // The traversal has no marker of its own for Approaching, so the
    // reversal is committed along with it.
    assert_eq!(h.train(f.train).committed_legs().count(), 2);
    assert!(
        h.train(f.train)
            .committed_legs()
            .nth(1)
            .unwrap()
            .is_reversal()
    );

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

    go_to(&mut h, f.train, Destination::for_block(f.a));
    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(against_forward(f.a)));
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
    place(&mut h, f.train, aligned(f.a));
    relocate(&mut h, f.train, aligned_backward(f.a)).unwrap();
    let b_reversed = against_forward(f.b);
    go_to(&mut h, f.train, Destination::for_headed_block(against(f.b)));
    assert_eq!(h.train(f.train).committed_legs().count(), 1);
    assert_eq!(h.simulation().state().tracks_held_by(f.train).len(), 10);
    h.check_invariants();

    // Passing the travel marker reaches Approaching and commits the reversal.
    assert!(h.run_until(DT, 1000, |h| {
        matches!(
            h.train(f.train),
            TrainState::Driving { progress, .. } if progress.marker_index == 1
        )
    }));
    assert_eq!(h.train(f.train).committed_legs().count(), 2);
    assert!(
        h.train(f.train)
            .committed_legs()
            .nth(1)
            .unwrap()
            .is_reversal()
    );
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(b_reversed));
    h.check_invariants();
}

#[test]
fn a_held_block_makes_the_planner_take_the_alternative() {
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_2, aligned(f.bottom));
    place(&mut h, f.train_1, against(f.top));

    let either = Destination::for_blocks([f.bottom, f.siding]);
    go_to(&mut h, f.train_1, either);
    let TrainState::Driving { front_leg, .. } = h.train(f.train_1) else {
        panic!("train 1 should be driving");
    };
    assert_eq!(front_leg.target_block.block_id, f.siding);
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    assert_eq!(h.standing_in(f.train_2), Some(aligned_forward(f.bottom)));
    h.check_invariants();
}

#[test]
fn trains_that_cannot_arrive_are_unserved_and_stay() {
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_2, aligned(f.bottom));
    place(&mut h, f.train_1, against(f.top));

    // Train 1 wants the bottom block, where train 2 stands with nowhere to
    // go: train 1 is unserved and nothing is committed.
    go_to(&mut h, f.train_1, Destination::for_block(f.bottom));
    assert!(h.train(f.train_1).is_standing());
    assert!(h.simulation().plan(f.train_1).is_some());
    h.run_until(DT, 50, |_| false);
    assert!(h.train(f.train_1).is_standing());
    h.check_invariants();

    // Train 2 wants the siding, round by the top block. Neither train can
    // arrive: whichever goes first, the other is left in its way. Both are
    // unserved and stay.
    go_to(&mut h, f.train_2, Destination::for_block(f.siding));
    h.run_until(DT, 50, |_| false);
    assert!(h.train(f.train_1).is_standing());
    assert!(h.train(f.train_2).is_standing());
    h.check_invariants();

    // Sent to the top block instead, train 2 can arrive once train 1 has
    // left it, and train 1 has the bottom block to go to.
    go_to(
        &mut h,
        f.train_2,
        Destination::for_headed_block(against(f.top)),
    );
    assert!(run_until_standing(&mut h, f.train_2));
    assert_eq!(h.standing_in(f.train_2), Some(against_forward(f.top)));
    h.check_invariants();
}

#[test]
fn a_train_moves_aside_where_that_lets_another_arrive() {
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_2, aligned(f.bottom));
    place(&mut h, f.train_1, against(f.top));

    // Each train wants the block the other stands in. Both cannot arrive:
    // train 1 would have to come round by the top block again. Train 2 can,
    // once train 1 has made way into the siding.
    go_to(&mut h, f.train_1, Destination::for_block(f.bottom));
    go_to(
        &mut h,
        f.train_2,
        Destination::for_headed_block(against(f.top)),
    );
    let TrainState::Driving { front_leg, .. } = h.train(f.train_1) else {
        panic!("train 1 should be driving");
    };
    assert_eq!(front_leg.target_block.block_id, f.siding);
    // Train 2's move waits on train 1's, which is still to be driven.
    assert!(h.train(f.train_2).is_standing());
    h.check_invariants();

    assert!(h.run_until(DT, 10_000, |h| h.train(f.train_1).is_standing()));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    assert!(!h.train(f.train_2).is_standing());
    assert!(run_until_standing(&mut h, f.train_2));
    assert_eq!(h.standing_in(f.train_2), Some(against_forward(f.top)));

    // Train 1 is unserved and keeps its plan where it stands.
    h.run_until(DT, 50, |_| false);
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    assert!(h.simulation().plan(f.train_1).is_some());
    h.check_invariants();
}

#[test]
fn an_unserved_train_stays_where_moving_lets_no_train_arrive() {
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_2, aligned(f.bottom));
    place(&mut h, f.train_1, against(f.top));

    // Both want the siding. Train 1 is nearer and arrives; train 2 would
    // only come closer by moving up into the top block, which serves no
    // train, so it stays.
    go_to(&mut h, f.train_1, Destination::for_block(f.siding));
    go_to(&mut h, f.train_2, Destination::for_block(f.siding));
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    h.run_until(DT, 200, |_| false);
    assert_eq!(h.standing_in(f.train_2), Some(aligned_forward(f.bottom)));
    assert!(h.simulation().plan(f.train_2).is_some());
    h.check_invariants();
}

#[test]
fn two_trains_arrive_one_after_the_other_through_a_block_both_need() {
    let f = oval_with_siding();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_2, aligned(f.siding));
    place(&mut h, f.train_1, against(f.top));

    // Train 2 is given its destination first and waits for the top block;
    // train 1's destination makes a solution in which train 1 goes first.
    go_to(
        &mut h,
        f.train_2,
        Destination::for_headed_block(against(f.top)),
    );
    assert!(h.train(f.train_2).is_standing());
    go_to(&mut h, f.train_1, Destination::for_block(f.bottom));
    assert!(!h.train(f.train_1).is_standing());
    assert!(h.train(f.train_2).is_standing());
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.bottom)));
    assert!(run_until_standing(&mut h, f.train_2));
    assert_eq!(h.standing_in(f.train_2), Some(against_forward(f.top)));
    h.check_invariants();
}

#[test]
fn a_marker_hit_from_a_standing_train_is_a_safety_fault() {
    let f = straight_two_blocks();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    h.marker_hit(brickrail_core::driver::MarkerHit { train: f.train });
    assert_eq!(
        h.marker_hit_errors,
        vec![MarkerHitError::TrainStanding(f.train)]
    );
}

/// The straight with a train standing in `a` and two destinations: one the
/// train cannot reach, `a` headed the other way, and block `b`.
fn straight_with_a_dead_end() -> (StraightTwoBlocks, DestinationID, DestinationID) {
    let mut f = straight_two_blocks();
    let dead = destination(
        &mut f.layout,
        1,
        Destination::for_headed_block(against(f.a)),
    );
    let b = destination(&mut f.layout, 2, Destination::for_block(f.b));
    (f, dead, b)
}

#[test]
fn a_schedule_passes_over_an_unreachable_destination_and_says_so() {
    let (mut f, dead, b) = straight_with_a_dead_end();
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![dead, b], Duration::from_secs(1)),
    );
    assign(&mut f.layout, f.train, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    start(&mut h, f.train);

    // In the one step the train is sent to the next stop of the schedule.
    assert_eq!(
        h.simulation().plan(f.train).unwrap().layout_destination_id,
        Some(b)
    );
    let run = h.simulation().strategy_state_unless_fresh(f.train).unwrap();
    assert_eq!(
        (run.status, run.destinations_assigned),
        (StrategyStatus::Running, 2)
    );
    let notice = Notice::DestinationUnreachable {
        train: f.train,
        destination: dead,
    };
    assert_eq!(h.simulation().state().notices, BTreeSet::from([notice]));
    assert_eq!(h.mirror().notices, BTreeSet::from([notice]));

    // The notice stands though the train got somewhere.
    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.b)));
    assert_eq!(h.simulation().state().notices, BTreeSet::from([notice]));
    h.check_invariants();

    // It goes with the destination it names.
    h.edit(&LayoutCommand::SetDestination {
        destination: dead,
        data: None,
    })
    .unwrap();
    assert!(h.simulation().state().notices.is_empty());
}

#[test]
fn a_destination_that_names_no_block_is_passed_over_as_unreachable() {
    let mut f = straight_two_blocks();
    let nowhere = destination(&mut f.layout, 1, Destination::default());
    let b = destination(&mut f.layout, 2, Destination::for_block(f.b));
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![nowhere, b], Duration::from_secs(1)),
    );
    assign(&mut f.layout, f.train, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));

    // Sent there directly, it is refused.
    let sent = h.command(ControlCommand::SetDestination {
        train: f.train,
        destination: Destination::default(),
    });
    assert_eq!(sent, Err(ControlCommandError::DestinationUnreachable));

    start(&mut h, f.train);
    assert_eq!(
        h.simulation().plan(f.train).unwrap().layout_destination_id,
        Some(b)
    );
    let notice = Notice::DestinationUnreachable {
        train: f.train,
        destination: nowhere,
    };
    assert_eq!(h.simulation().state().notices, BTreeSet::from([notice]));
    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.b)));
    h.check_invariants();
}

#[test]
fn a_strategy_with_nowhere_to_send_its_train_fails() {
    let (mut f, dead, _) = straight_with_a_dead_end();
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![dead, dead], Duration::from_secs(1)),
    );
    assign(&mut f.layout, f.train, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    start(&mut h, f.train);

    // It fails where it was, with the one notice of that.
    let failed = Notice::StrategyFailed { train: f.train };
    let run = |h: &Harness| {
        let run = h.simulation().strategy_state_unless_fresh(f.train).unwrap();
        (run.status, run.destinations_assigned)
    };
    assert_eq!(run(&h), (StrategyStatus::Failed, 0));
    assert_eq!(h.simulation().plan(f.train), None);
    assert_eq!(h.simulation().state().notices, BTreeSet::from([failed]));
    assert_eq!(h.wake_at, None);

    // A failed strategy tries nothing more by itself.
    h.command(ControlCommand::DismissNotice { notice: failed })
        .unwrap();
    let before = h.events.len();
    h.run_until(DT, 20, |_| false);
    assert_eq!(h.events.len(), before, "{:?}", h.events);
    assert_eq!(run(&h), (StrategyStatus::Failed, 0));

    // Started again it tries again, and pausing it ends the failure.
    start(&mut h, f.train);
    assert_eq!(run(&h), (StrategyStatus::Failed, 0));
    assert_eq!(h.simulation().state().notices, BTreeSet::from([failed]));
    h.command(ControlCommand::PauseStrategy { train: f.train })
        .unwrap();
    assert_eq!(h.simulation().strategy_state_unless_fresh(f.train), None);
    h.check_invariants();
}

#[test]
fn a_random_strategy_draws_again_past_an_unreachable_destination() {
    let (f, dead, b) = straight_with_a_dead_end();
    let mut passed_over = 0;
    for seed in 0..16 {
        let mut layout = f.layout.clone();
        let s = strategy(
            &mut layout,
            1,
            random(vec![dead, b], Duration::from_secs(1), seed),
        );
        assign(&mut layout, f.train, s);
        let mut h = Harness::new(layout);
        place(&mut h, f.train, aligned(f.a));
        start(&mut h, f.train);
        assert_eq!(
            h.simulation().plan(f.train).unwrap().layout_destination_id,
            Some(b)
        );
        // A notice exactly where the dead end was drawn first.
        let destinations_assigned = h
            .simulation()
            .strategy_state_unless_fresh(f.train)
            .unwrap()
            .destinations_assigned;
        let notices = &h.simulation().state().notices;
        if destinations_assigned == 2 {
            passed_over += 1;
            let notice = Notice::DestinationUnreachable {
                train: f.train,
                destination: dead,
            };
            assert_eq!(*notices, BTreeSet::from([notice]));
        } else {
            assert_eq!(destinations_assigned, 1);
            assert!(notices.is_empty());
        }
    }
    assert!(0 < passed_over && passed_over < 16, "{passed_over}");
}

#[test]
fn stopping_the_trains_pauses_every_strategy_and_drops_every_plan() {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::for_block(f.bottom));
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![top, bottom], Duration::from_millis(200)),
    );
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.bottom));
    start(&mut h, f.train_1);
    assert!(h.is_moving(f.train_1));

    h.command(ControlCommand::StopTrains).unwrap();
    assert_eq!(h.simulation().plan(f.train_1), None);
    let status = h
        .simulation()
        .strategy_state_unless_fresh(f.train_1)
        .unwrap()
        .status;
    assert_eq!(status, StrategyStatus::Paused);
    // The train ends the leg it has committed and then stays.
    assert!(h.run_until(DT, 10_000, |h| h.train(f.train_1).is_standing()));
    assert_eq!(h.standing_in(f.train_1), Some(against_forward(f.top)));
    h.check_invariants();
    let before = h.events.len();
    h.run_until(DT, 50, |_| false);
    assert_eq!(h.events.len(), before, "{:?}", h.events);
}

#[test]
fn a_schedule_strategy_keeps_a_train_circling_with_dwell() {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::for_block(f.bottom));
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![top, bottom], Duration::from_secs(2)),
    );
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.bottom));
    // Assigned but not started, the strategy assigns nothing.
    h.run_until(DT, 20, |_| false);
    assert!(h.train(f.train_1).is_standing());
    assert_eq!(h.wake_at, None);

    start(&mut h, f.train_1);
    assert!(h.is_moving(f.train_1));
    // A client's mirror sees where the train is going and that its
    // strategy runs.
    let mirror = h.mirror();
    assert_eq!(mirror.plans[&f.train_1].layout_destination_id, Some(top));
    assert_eq!(
        mirror.strategy_states[&f.train_1].status,
        StrategyStatus::Running
    );
    assert_eq!(
        mirror.strategy_states[&f.train_1].next_destination_due,
        None
    );

    // Arrive at the top, dwell, then leave again no earlier than the dwell.
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(against_forward(f.top)));
    // The dwell counts from the instant of arrival, within the last step.
    let due = h.wake_at.expect("a dwelling train has a deadline");
    let dwell = Duration::from_secs(2);
    assert!(due <= h.now + dwell && h.now + dwell < due + DT);
    // While it dwells, the mirror holds the dwell and no plan.
    let mirror = h.mirror();
    assert!(!mirror.plans.contains_key(&f.train_1));
    assert_eq!(
        mirror.strategy_states[&f.train_1].next_destination_due,
        Some(due)
    );
    assert!(h.run_until(DT, 1000, |h| !h.train(f.train_1).is_standing()));
    assert!(h.now >= due);
    assert!(h.now < due + DT);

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
    place(&mut h, f.train_1, against(f.top));
    place(&mut h, f.train_2, aligned(f.bottom));
    start(&mut h, f.train_1);
    start(&mut h, f.train_2);
    for _ in 0..3000 {
        h.advance_by(DT);
        h.check_invariants();
    }
    // Each strategy draws without regard to the other train, so the two can
    // come to hold destinations that no pass can serve together or apart,
    // and then both stand; what to do about that is open. Only the progress
    // up to there is required here.
    let completions = h
        .events
        .iter()
        .filter(|e| matches!(e, StateEvent::CompleteLeg { .. }))
        .count();
    assert!(completions >= 2, "trains barely moved: {completions}");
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
    place(&mut h, f.train_1, against(f.top));
    start(&mut h, f.train_1);
    for _ in 0..3000 {
        h.advance_by(DT);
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
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::for_block(f.bottom));
    let s = strategy(
        &mut f.layout,
        1,
        random(vec![top, bottom], Duration::from_millis(200), 9),
    );
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, against(f.top));
    start(&mut h, f.train_1);
    for _ in 0..2000 {
        h.advance_by(DT);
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
            } => Some(plan.layout_destination_id),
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
fn a_random_strategy_draws_without_regard_to_other_trains() {
    let mut f = oval();
    let stops = [f.top, f.bottom]
        .into_iter()
        .zip(1..)
        .map(|(block, id)| destination(&mut f.layout, id, Destination::for_block(block)))
        .collect();
    let s = strategy(&mut f.layout, 1, random(stops, Duration::ZERO, 1));
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.bottom));
    // Train 2 follows no strategy and stays in the only other block.
    place(&mut h, f.train_2, against(f.top));
    start(&mut h, f.train_1);
    // The strategy draws the block train 2 holds; getting there is the
    // planner's business, and it waits.
    let plan = h
        .simulation()
        .plan(f.train_1)
        .expect("a destination is drawn");
    assert_eq!(
        plan.destination.blocks,
        Destination::for_block(f.top).blocks
    );
    assert_eq!(
        h.simulation()
            .strategy_state_unless_fresh(f.train_1)
            .map(|s| s.destinations_assigned),
        Some(1)
    );
    h.run_until(DT, 50, |_| false);
    assert_eq!(h.standing_in(f.train_2), Some(against_forward(f.top)));
    assert_ne!(h.train(f.train_1).position_block().block, f.top);
    assert_eq!(
        h.simulation()
            .strategy_state_unless_fresh(f.train_1)
            .map(|s| s.destinations_assigned),
        Some(1)
    );
    h.check_invariants();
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
        place(&mut h, f.train_1, against(f.top));
        place(&mut h, f.train_2, aligned(f.bottom));
        start(&mut h, f.train_1);
        start(&mut h, f.train_2);
        for _ in 0..1500 {
            h.advance_by(DT);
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
    place(&mut h, f.train_1, against(f.top));
    go_to(&mut h, f.train_1, Destination::for_block(f.bottom));
    h.run_until(DT, 20, |_| false);

    let json = serde_json::to_string(h.simulation().state()).unwrap();
    let back: SimulationState = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, h.simulation().state());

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
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::for_block(f.bottom));
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![top, bottom], Duration::from_secs(1)),
    );
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.bottom));
    start(&mut h, f.train_1);
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(against_forward(f.top)));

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
    let d = destination(&mut f.layout, 1, Destination::for_block(f.bottom));
    let s = strategy(&mut f.layout, 1, schedule(vec![d], Duration::from_secs(60)));
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, against(f.top));
    start(&mut h, f.train_1);
    assert_eq!(
        h.simulation()
            .plan(f.train_1)
            .unwrap()
            .layout_destination_id,
        Some(d)
    );
    let TrainState::Driving { front_leg, .. } = h.train(f.train_1) else {
        panic!("train 1 should be driving");
    };
    assert_eq!(front_leg.target_block.block_id, f.bottom);

    // Point the destination at the siding: the committed leg is driven to
    // its end and the plan beyond it is rebuilt.
    h.edit(&LayoutCommand::SetDestination {
        destination: d,
        data: Some(Destination {
            name: "siding".to_string(),
            ..Destination::for_block(f.siding)
        }),
    })
    .unwrap();
    let plan = h.simulation().plan(f.train_1).unwrap();
    assert_eq!(plan.layout_destination_id, Some(d));
    assert!(plan.destination.is_satisfied_in(aligned_forward(f.siding)));
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    h.check_invariants();
}

#[test]
fn a_removed_destination_drops_the_plan_but_not_the_committed_legs() {
    let mut f = oval_with_siding();
    let d = destination(&mut f.layout, 1, Destination::for_block(f.bottom));
    let s = strategy(&mut f.layout, 1, schedule(vec![d], Duration::from_secs(60)));
    assign(&mut f.layout, f.train_1, s);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, against(f.top));
    start(&mut h, f.train_1);
    assert!(h.simulation().plan(f.train_1).is_some());

    h.edit(&LayoutCommand::SetDestination {
        destination: d,
        data: None,
    })
    .unwrap();
    assert!(h.simulation().plan(f.train_1).is_none());
    assert!(!h.train(f.train_1).is_standing());
    // The schedule lost its only entry, so nothing follows the committed leg.
    assert_eq!(
        h.simulation().layout().strategies[&s],
        schedule(vec![], Duration::from_secs(60))
    );
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.bottom)));
    h.run_until(DT, 50, |_| false);
    assert!(h.train(f.train_1).is_standing());
    h.check_invariants();
}

#[test]
fn structural_changes_and_removing_a_moving_train_are_refused() {
    let f = oval();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.bottom));

    let result = h.edit(&LayoutCommand::RemoveBlock(f.top));
    assert!(
        matches!(result, Err(LayoutChangeRefusal::StructuralChange(_))),
        "{result:?}"
    );
    let remove = |h: &mut Harness, train| h.edit(&LayoutCommand::SetTrain { train, data: None });
    go_to(&mut h, f.train_1, Destination::for_block(f.top));
    assert_eq!(
        remove(&mut h, f.train_1).map(|_| ()),
        Err(LayoutChangeRefusal::TrainMoving(f.train_1))
    );
    assert!(h.simulation().layout().blocks.contains_key(&f.top));
    assert!(h.simulation().layout().trains.contains_key(&f.train_1));

    // A train that is not placed goes, and so does one that stands.
    remove(&mut h, f.train_2).unwrap();
    assert!(!h.simulation().layout().trains.contains_key(&f.train_2));
    assert_eq!(
        relocate(&mut h, f.train_2, against_forward(f.top)),
        Err(ControlCommandError::UnknownTrain(f.train_2))
    );
    assert!(run_until_standing(&mut h, f.train_1));
    remove(&mut h, f.train_1).unwrap();
    assert!(h.simulation().state().train_states.is_empty());
    assert!(h.simulation().state().track_locks.is_empty());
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
            ..TrainData::default()
        }),
    })
    .unwrap();
    place(&mut h, green, aligned(f.bottom));
    go_to(&mut h, green, Destination::for_block(f.top));
    assert!(run_until_standing(&mut h, green));
    assert_eq!(h.standing_in(green), Some(against_forward(f.top)));
    h.check_invariants();
}

#[test]
fn reassigning_a_strategy_resets_its_state_but_keeps_it_running() {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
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
    place(&mut h, f.train_1, aligned(f.bottom));
    // A fresh strategy has no runtime; starting it assigns the first stop.
    let run = |h: &Harness| {
        h.simulation()
            .strategy_state_unless_fresh(f.train_1)
            .map(|s| (s.status == StrategyStatus::Running, s.destinations_assigned))
    };
    assert_eq!(run(&h), None);
    start(&mut h, f.train_1);
    assert_eq!(run(&h), Some((true, 1)));

    h.edit(&LayoutCommand::SetTrain {
        train: f.train_1,
        data: Some(TrainData {
            name: "red".to_string(),
            strategy: Some(s2),
            home: Some(aligned(f.bottom)),
            ..TrainData::default()
        }),
    })
    .unwrap();
    assert_eq!(
        h.simulation().layout().trains[&f.train_1].strategy,
        Some(s2)
    );
    assert_eq!(run(&h), Some((true, 0)));
    assert!(
        h.simulation().plan(f.train_1).is_some(),
        "the current plan is kept"
    );

    // Removing the strategy unassigns it, and its runtime goes too.
    h.edit(&LayoutCommand::SetStrategy {
        strategy: s2,
        data: None,
    })
    .unwrap();
    assert_eq!(run(&h), None);
    assert_eq!(
        h.command(ControlCommand::StartStrategy { train: f.train_1 }),
        Err(ControlCommandError::TrainFollowsNoStrategy(f.train_1))
    );
    h.check_invariants();
}

#[test]
fn a_train_without_a_strategy_of_its_own_follows_the_default() {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::for_block(f.bottom));
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![top, bottom], Duration::from_secs(1)),
    );
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.bottom));
    assert_eq!(
        h.command(ControlCommand::StartStrategy { train: f.train_1 }),
        Err(ControlCommandError::TrainFollowsNoStrategy(f.train_1))
    );

    h.edit(&LayoutCommand::SetDefaultStrategy(Some(s))).unwrap();
    start(&mut h, f.train_1);
    assert_eq!(
        h.simulation()
            .plan(f.train_1)
            .unwrap()
            .layout_destination_id,
        Some(top)
    );
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(against_forward(f.top)));
    h.check_invariants();
}

#[test]
fn every_strategy_is_started_and_paused_at_once() {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
    let s = strategy(
        &mut f.layout,
        1,
        schedule(vec![top], Duration::from_secs(1)),
    );
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.bottom));
    let running = |h: &Harness| {
        h.simulation()
            .strategy_state_unless_fresh(f.train_1)
            .is_some_and(|run| run.status == StrategyStatus::Running)
    };

    // A train that follows no strategy is passed over.
    h.command(ControlCommand::StartStrategies).unwrap();
    assert!(!running(&h));

    h.edit(&LayoutCommand::SetDefaultStrategy(Some(s))).unwrap();
    h.command(ControlCommand::StartStrategies).unwrap();
    assert!(running(&h));
    assert_eq!(
        h.simulation()
            .plan(f.train_1)
            .unwrap()
            .layout_destination_id,
        Some(top)
    );
    h.command(ControlCommand::PauseStrategies).unwrap();
    assert!(!running(&h));
    h.check_invariants();
}

#[test]
fn a_new_default_starts_afresh_for_the_trains_that_follow_it() {
    let mut f = oval_with_siding();
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
    let siding = destination(&mut f.layout, 2, Destination::for_block(f.siding));
    let s1 = strategy(
        &mut f.layout,
        1,
        schedule(vec![siding, top], Duration::from_secs(60)),
    );
    let s2 = strategy(
        &mut f.layout,
        2,
        schedule(vec![top, siding], Duration::from_secs(60)),
    );
    f.layout.default_strategy = Some(s1);
    // Train 2 has the default's strategy assigned as its own.
    assign(&mut f.layout, f.train_2, s1);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, against(f.top));
    place(&mut h, f.train_2, aligned(f.bottom));
    let run = |h: &Harness, train| {
        h.simulation()
            .strategy_state_unless_fresh(train)
            .map(|s| (s.status == StrategyStatus::Running, s.destinations_assigned))
    };
    start(&mut h, f.train_1);
    start(&mut h, f.train_2);
    assert_eq!(run(&h, f.train_1), Some((true, 1)));
    assert_eq!(run(&h, f.train_2), Some((true, 1)));

    // Assigning a train the strategy it follows by default changes nothing
    // about what it follows.
    let data = h.simulation().layout().trains[&f.train_1].clone();
    let assigned = |strategy| LayoutCommand::SetTrain {
        train: f.train_1,
        data: Some(TrainData {
            strategy,
            ..data.clone()
        }),
    };
    h.edit(&assigned(Some(s1))).unwrap();
    assert_eq!(run(&h, f.train_1), Some((true, 1)));
    h.edit(&assigned(None)).unwrap();
    assert_eq!(run(&h, f.train_1), Some((true, 1)));

    // A new default starts afresh for train 1, still running and with its
    // plan kept, and leaves train 2 to its own strategy.
    let plan = h.simulation().plan(f.train_1).cloned();
    assert!(plan.is_some());
    h.edit(&LayoutCommand::SetDefaultStrategy(Some(s2)))
        .unwrap();
    assert_eq!(run(&h, f.train_1), Some((true, 0)));
    assert_eq!(h.simulation().plan(f.train_1).cloned(), plan);
    assert_eq!(run(&h, f.train_2), Some((true, 1)));

    // With no default train 1 follows nothing and its runtime goes.
    h.edit(&LayoutCommand::SetDefaultStrategy(None)).unwrap();
    assert_eq!(run(&h, f.train_1), None);
    assert_eq!(
        h.command(ControlCommand::StartStrategy { train: f.train_1 }),
        Err(ControlCommandError::TrainFollowsNoStrategy(f.train_1))
    );
    assert_eq!(run(&h, f.train_2), Some((true, 1)));
    h.check_invariants();
}

// ---- switches ------------------------------------------------------------

#[test]
fn a_switch_is_set_by_command_unless_a_committed_leg_holds_its_pulse_motor() {
    let mut f = oval_with_siding();
    pulse_motor_for_each_switch(&mut f.layout);
    let (top, siding, train) = (f.top, f.siding, f.train_1);
    // Eastbound at (0,0) the oval goes on along the bottom or into the
    // siding.
    let switch = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let pulse_motor = f.layout.switches[&switch].pulse_motor_slots[0].unwrap();
    let mut h = Harness::new(f.layout);
    let branches = h.simulation().layout().branches(switch);
    assert_eq!(branches.len(), 2);
    // Its pulse motor is unknown until something sets it.
    assert_eq!(h.simulation().switch_position(switch), None);

    let set = |h: &mut Harness, position| h.command(ControlCommand::SetSwitch { switch, position });
    set(&mut h, branches[1]).unwrap();
    assert_eq!(h.simulation().switch_position(switch), Some(branches[1]));
    assert_eq!(
        h.events.last(),
        Some(&StateEvent::SetPulseMotorState {
            pulse_motor,
            state: Some(PulseState::B)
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
        Err(ControlCommandError::NotABranch {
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
        Err(ControlCommandError::UnknownSwitch(plain))
    );

    // The leg of a train on its way over the switch holds its pulse motor:
    // the switch stays at the leg's branch, and is set to it again freely.
    place(&mut h, train, against(top));
    go_to(&mut h, train, Destination::for_block(siding));
    assert!(!h.train(train).is_standing());
    let taken = h.simulation().switch_position(switch).unwrap();
    let other = if taken == branches[0] {
        branches[1]
    } else {
        branches[0]
    };
    assert_eq!(
        set(&mut h, other),
        Err(ControlCommandError::PulseMotorHeld {
            pulse_motor,
            held_by: train
        })
    );
    set(&mut h, taken).unwrap();
    assert!(run_until_standing(&mut h, train));
    set(&mut h, other).unwrap();
    h.check_invariants();
}

#[test]
fn a_switch_without_a_pulse_motor_has_no_position_and_is_passed_all_the_same() {
    let mut f = oval_with_siding();
    home(&mut f.layout, f.train_1, against(f.top));
    let switch = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let mut h = Harness::new(f.layout);
    let position = h.simulation().layout().branches(switch)[1];
    assert_eq!(h.simulation().switch_position(switch), None);
    assert_eq!(
        h.command(ControlCommand::SetSwitch { switch, position }),
        Err(ControlCommandError::BranchCannotBeSet { switch, position })
    );

    // Nothing moves it: the user sets it by hand, and the train drives.
    go_to(&mut h, f.train_1, Destination::for_block(f.siding));
    assert!(run_until_standing(&mut h, f.train_1));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.siding)));
    assert_eq!(h.simulation().switch_position(switch), None);
    assert!(h.simulation().state().pulse_motor_states.is_empty());
    h.check_invariants();
}

/// Two lines far apart, each a block `a` whose east end leads over a switch
/// straight on into a block `b` or off into a block `c`, with a train at
/// home in each `a`. One pulse motor moves both switches, and has the first
/// switch straight in the state that has the second one off.
struct TwoLinesOnOnePulseMotor {
    layout: Layout,
    pulse_motor: PulseMotorID,
    /// For each line its train, its blocks `b` and `c`, its switch and the
    /// branches of that switch, straight on and off.
    lines: [Line; 2],
}

#[derive(Clone, Copy)]
struct Line {
    train: TrainID,
    b: BlockID,
    c: BlockID,
    switch: SwitchID,
    straight: TrackConnectionID,
    off: TrackConnectionID,
}

fn two_lines_on_one_pulse_motor() -> TwoLinesOnOnePulseMotor {
    let mut layout = Layout::default();
    let pulse_motor = PulseMotorID(1);
    let data = PulseMotorData::unbound("points".to_string());
    layout.pulse_motors.insert(pulse_motor, data);
    let lines =
        [(0, 1, PulseState::A), (5, 2, PulseState::B)].map(|(y, number, straight_state)| {
            let stem = ew(2, y);
            let off_track = track(3, y, Orientation::NW);
            add_chain(&mut layout, &[ew(0, y), ew(1, y), stem, ew(3, y)]);
            add_chain(&mut layout, &[ew(3, y), ew(4, y), ew(5, y)]);
            let siding = [off_track, track(3, y + 1, Orientation::SE)];
            add_chain(&mut layout, &siding);
            add_chain(&mut layout, &[siding[1], ew(4, y + 1), ew(5, y + 1)]);
            let straight = stem.get_connection_to(ew(3, y)).unwrap();
            let off = stem.get_connection_to(off_track).unwrap();
            layout.add_connection(off).unwrap();
            let eastbound =
                |xs: [i32; 2], y: i32| xs.map(|x| toward(ew(x, y), Cardinal::E)).to_vec();
            let a = block(&mut layout, &format!("a{number}"), eastbound([0, 1], y));
            let b = block(&mut layout, &format!("b{number}"), eastbound([4, 5], y));
            let c = block(&mut layout, &format!("c{number}"), eastbound([4, 5], y + 1));
            let train = train(&mut layout, number, &format!("train {number}"));
            home(&mut layout, train, aligned(a));
            let switch = SwitchID(toward(stem, Cardinal::E));
            let mapping = |branch, state| BranchMapping {
                branch,
                slot_states: vec![state],
            };
            let entry = SwitchData {
                pulse_motor_slots: vec![Some(pulse_motor)],
                branch_mappings: vec![
                    mapping(straight, straight_state),
                    mapping(off, straight_state.opposite()),
                ],
            };
            layout
                .switches
                .insert(switch, entry.with_mappings_in_branch_order());
            Line {
                train,
                b,
                c,
                switch,
                straight,
                off,
            }
        });
    layout.validate().expect("a valid layout");
    TwoLinesOnOnePulseMotor {
        layout,
        pulse_motor,
        lines,
    }
}

#[test]
fn switches_on_one_pulse_motor_move_as_one() {
    let f = two_lines_on_one_pulse_motor();
    let [first, second] = f.lines;
    let mut h = Harness::new(f.layout);
    let set = |h: &mut Harness, switch, position| {
        h.command(ControlCommand::SetSwitch { switch, position })
    };
    set(&mut h, first.switch, first.off).unwrap();
    assert_eq!(
        h.simulation().switch_position(first.switch),
        Some(first.off)
    );
    assert_eq!(
        h.simulation().switch_position(second.switch),
        Some(second.straight)
    );
    set(&mut h, second.switch, second.off).unwrap();
    assert_eq!(
        h.simulation().switch_position(first.switch),
        Some(first.straight)
    );
    h.check_invariants();
}

#[test]
fn a_leg_waits_while_a_committed_leg_holds_a_pulse_motor_it_needs_the_other_way() {
    let f = two_lines_on_one_pulse_motor();
    let [first, second] = f.lines;
    let mut h = Harness::new(f.layout);

    // The first train's leg holds the pulse motor in the state that has
    // its own switch off, and with it the second switch straight.
    go_to(&mut h, first.train, Destination::for_block(first.c));
    assert!(!h.train(first.train).is_standing());
    assert_eq!(
        h.simulation()
            .state()
            .held_pulse_motor_states(h.simulation().layout()),
        [(f.pulse_motor, (PulseState::B, first.train))].into()
    );

    // No train holds the second switch's track, and still it stays.
    assert_eq!(
        h.command(ControlCommand::SetSwitch {
            switch: second.switch,
            position: second.off
        }),
        Err(ControlCommandError::PulseMotorHeld {
            pulse_motor: f.pulse_motor,
            held_by: first.train
        })
    );
    go_to(&mut h, second.train, Destination::for_block(second.c));
    assert!(h.train(second.train).is_standing());
    assert_eq!(
        h.simulation().switch_position(first.switch),
        Some(first.off)
    );

    // Once the first leg is driven the second is committed, and throws
    // the first switch along with its own.
    assert!(run_until_standing(&mut h, first.train));
    assert!(run_until_standing(&mut h, second.train));
    assert_eq!(h.standing_in(second.train), Some(aligned_forward(second.c)));
    assert_eq!(
        h.simulation().switch_position(second.switch),
        Some(second.off)
    );
    assert_eq!(
        h.simulation().switch_position(first.switch),
        Some(first.straight)
    );
    h.check_invariants();
}

#[test]
fn legs_that_need_a_pulse_motor_in_one_state_are_driven_together() {
    let f = two_lines_on_one_pulse_motor();
    let [first, second] = f.lines;
    let mut h = Harness::new(f.layout);
    go_to(&mut h, first.train, Destination::for_block(first.c));
    go_to(&mut h, second.train, Destination::for_block(second.b));
    assert!(!h.train(first.train).is_standing());
    assert!(!h.train(second.train).is_standing());
    h.check_invariants();
}

// ---- passthrough-only blocks ---------------------------------------------

/// The straight with a block `m` on tracks 4..=5 between `a` and `b`,
/// passthrough-only for a train heading east, and a second train.
fn straight_with_a_passthrough_block() -> (StraightTwoBlocks, BlockID, TrainID) {
    let mut f = straight_two_blocks();
    let east = |x| toward(ew(x, 0), Cardinal::E);
    let m = block(&mut f.layout, "m", (4..=5).map(east).collect());
    f.layout
        .blocks
        .get_mut(&m)
        .unwrap()
        .passthrough_only
        .insert(BlockDirection::Aligned);
    let other = train(&mut f.layout, 2, "blue");
    (f, m, other)
}

#[test]
fn a_leg_into_a_passthrough_only_block_is_committed_with_the_leg_out_of_it() {
    let (f, m, _) = straight_with_a_passthrough_block();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    go_to(&mut h, f.train, Destination::for_block(f.b));

    let targets: Vec<BlockID> = h
        .train(f.train)
        .committed_legs()
        .map(|leg| leg.target_block.block_id)
        .collect();
    assert_eq!(targets, vec![m, f.b]);
    assert_eq!(h.simulation().state().tracks_held_by(f.train).len(), 10);
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.b)));
    h.check_invariants();
}

#[test]
fn a_train_does_not_enter_a_passthrough_only_block_it_cannot_leave() {
    let (f, _, other) = straight_with_a_passthrough_block();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    place(&mut h, other, aligned(f.b));

    // The way out of `m` is held, so the train waits in `a`, not in `m`.
    go_to(&mut h, f.train, Destination::for_block(f.b));
    h.run_until(DT, 50, |_| false);
    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.a)));
    assert!(h.simulation().plan(f.train).is_some());
    h.check_invariants();
}

#[test]
fn a_passthrough_only_block_satisfies_no_destination() {
    let (mut f, m, _) = straight_with_a_passthrough_block();
    f.layout
        .blocks
        .get_mut(&m)
        .unwrap()
        .passthrough_only
        .insert(BlockDirection::Against);
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));

    let result = h.command(ControlCommand::SetDestination {
        train: f.train,
        destination: Destination::for_block(m),
    });
    assert_eq!(result, Err(ControlCommandError::DestinationUnreachable));

    // Named beside a block a train may wait in, it is passed through.
    go_to(&mut h, f.train, Destination::for_blocks([m, f.b]));
    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(aligned_forward(f.b)));
    h.check_invariants();
}

#[test]
fn a_train_is_not_relocated_into_a_block_that_is_passthrough_only_for_its_heading() {
    let (f, m, _) = straight_with_a_passthrough_block();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));

    // Heading east, whichever way the train would travel.
    for block in [aligned_forward(m), against_backward(m)] {
        assert_eq!(
            relocate(&mut h, f.train, block),
            Err(ControlCommandError::BlockIsPassthroughOnly(block))
        );
    }
    relocate(&mut h, f.train, against_forward(m)).unwrap();
    assert_eq!(h.standing_in(f.train), Some(against_forward(m)));
    h.check_invariants();
}

#[test]
fn a_destination_that_takes_a_reversal_in_a_non_reversible_block_is_unreachable() {
    let mut f = straight_two_blocks();
    f.layout.blocks.get_mut(&f.b).unwrap().non_reversible = true;
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train, aligned(f.a));
    relocate(&mut h, f.train, aligned_backward(f.a)).unwrap();

    // The train backs east into `b` and would have to turn round there to
    // stand in it heading west.
    let result = h.command(ControlCommand::SetDestination {
        train: f.train,
        destination: Destination::for_headed_block(against(f.b)),
    });
    assert_eq!(result, Err(ControlCommandError::DestinationUnreachable));
    // It still reaches the block as it comes.
    go_to(&mut h, f.train, Destination::for_block(f.b));
    assert!(run_until_standing(&mut h, f.train));
    assert_eq!(h.standing_in(f.train), Some(aligned_backward(f.b)));
    h.check_invariants();
}

/// Two lines that cross in cell (3,3) without a connection: one along y = 3
/// with the blocks `west` and `east`, one along x = 3 with the blocks
/// `south` and `north`, each block two tracks at an end of its line. Two
/// trains.
struct Crossing {
    layout: brickrail_core::layout::Layout,
    west: BlockID,
    east: BlockID,
    south: BlockID,
    north: BlockID,
    train_1: TrainID,
    train_2: TrainID,
}

fn crossing() -> Crossing {
    let mut layout = brickrail_core::layout::Layout::default();
    add_chain(&mut layout, &(0..7).map(|x| ew(x, 3)).collect::<Vec<_>>());
    add_chain(&mut layout, &(0..7).map(|y| ns(3, y)).collect::<Vec<_>>());
    let east = |x| toward(ew(x, 3), Cardinal::E);
    let north = |y| toward(ns(3, y), Cardinal::N);
    Crossing {
        west: block(&mut layout, "west", (0..=1).map(east).collect()),
        east: block(&mut layout, "east", (5..=6).map(east).collect()),
        south: block(&mut layout, "south", (0..=1).map(north).collect()),
        north: block(&mut layout, "north", (5..=6).map(north).collect()),
        train_1: train(&mut layout, 1, "red"),
        train_2: train(&mut layout, 2, "blue"),
        layout,
    }
}

#[test]
fn a_train_waits_for_another_to_clear_a_crossing() {
    let f = crossing();
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.west));
    place(&mut h, f.train_2, aligned(f.south));

    go_to(&mut h, f.train_1, Destination::for_block(f.east));
    go_to(&mut h, f.train_2, Destination::for_block(f.north));
    assert!(!h.train(f.train_1).is_standing());
    assert!(h.train(f.train_2).is_standing());
    h.check_invariants();

    assert!(run_until_standing(&mut h, f.train_1));
    assert!(!h.train(f.train_2).is_standing());
    assert!(run_until_standing(&mut h, f.train_2));
    assert_eq!(h.standing_in(f.train_1), Some(aligned_forward(f.east)));
    assert_eq!(h.standing_in(f.train_2), Some(aligned_forward(f.north)));
    h.check_invariants();
}

#[test]
fn a_train_is_not_placed_in_a_block_another_train_fouls() {
    // A block across the crossing fouls the line it crosses.
    let mut f = crossing();
    let across = block(
        &mut f.layout,
        "across",
        vec![toward(ns(3, 3), Cardinal::N), toward(ns(3, 4), Cardinal::N)],
    );
    let mut h = Harness::new(f.layout.clone());
    place(&mut h, f.train_1, aligned(f.west));
    go_to(&mut h, f.train_1, Destination::for_block(f.east));
    assert_eq!(
        set_home(&mut h, f.train_2, Some(aligned(across))),
        Err(LayoutChangeRefusal::BlockHeld {
            block: across,
            held_by: f.train_1
        })
    );
    assert!(run_until_standing(&mut h, f.train_1));
    place(&mut h, f.train_2, aligned(across));
    h.check_invariants();
}

#[test]
fn a_move_that_needs_one_pulse_motor_in_both_states_is_never_driven() {
    // Block a leads east over two switches in a row. The first goes
    // straight on or off north into d, the second straight on into b or
    // off south into c. One pulse motor moves both, and has the first
    // switch straight in the state that has the second one off.
    let y = 2;
    let mut layout = Layout::default();
    let (first_stem, second_stem) = (ew(2, y), ew(4, y));
    add_chain(&mut layout, &[ew(0, y), ew(1, y), first_stem, ew(3, y)]);
    add_chain(&mut layout, &[ew(3, y), second_stem, ew(5, y), ew(6, y)]);
    add_chain(&mut layout, &[ew(6, y), ew(7, y)]);
    let north = [
        track(3, y, Orientation::NW),
        track(3, y + 1, Orientation::SE),
        ew(4, y + 1),
        ew(5, y + 1),
    ];
    let south = [
        track(5, y, Orientation::SW),
        track(5, y - 1, Orientation::NE),
        ew(6, y - 1),
        ew(7, y - 1),
    ];
    add_chain(&mut layout, &north);
    add_chain(&mut layout, &south);
    let first_straight = first_stem.get_connection_to(ew(3, y)).unwrap();
    let first_off = first_stem.get_connection_to(north[0]).unwrap();
    let second_straight = second_stem.get_connection_to(ew(5, y)).unwrap();
    let second_off = second_stem.get_connection_to(south[0]).unwrap();
    layout.add_connection(first_off).unwrap();
    layout.add_connection(second_off).unwrap();
    let eastbound = |xs: [i32; 2], y: i32| xs.map(|x| toward(ew(x, y), Cardinal::E)).to_vec();
    let a = block(&mut layout, "a", eastbound([0, 1], y));
    let b = block(&mut layout, "b", eastbound([6, 7], y));
    let c = block(&mut layout, "c", eastbound([6, 7], y - 1));
    block(&mut layout, "d", eastbound([4, 5], y + 1));
    let train = train(&mut layout, 1, "red");
    home(&mut layout, train, aligned(a));
    let pulse_motor = PulseMotorID(1);
    let data = PulseMotorData::unbound("points".to_string());
    layout.pulse_motors.insert(pulse_motor, data);
    let mapping = |branch, state| BranchMapping {
        branch,
        slot_states: vec![state],
    };
    let entries = [
        (first_stem, first_straight, first_off),
        (second_stem, second_off, second_straight),
    ];
    for (stem, at_a, at_b) in entries {
        let entry = SwitchData {
            pulse_motor_slots: vec![Some(pulse_motor)],
            branch_mappings: vec![mapping(at_a, PulseState::A), mapping(at_b, PulseState::B)],
        };
        let switch = SwitchID(toward(stem, Cardinal::E));
        layout
            .switches
            .insert(switch, entry.with_mappings_in_branch_order());
    }
    layout.validate().expect("a valid layout");
    let mut h = Harness::new(layout);

    // Straight on over both switches takes the pulse motor in both its
    // states at once: the train stays where it is, with nothing set.
    go_to(&mut h, train, Destination::for_block(b));
    assert!(!h.run_until(DT, 100, |h| !h.train(train).is_standing()));
    assert!(h.simulation().state().pulse_motor_states.is_empty());

    // Off at the second switch takes it in one state for both. With either
    // block for a destination the planner takes that way, though it is the
    // longer one.
    go_to(&mut h, train, Destination::for_blocks([b, c]));
    assert!(run_until_standing(&mut h, train));
    assert_eq!(h.standing_in(train), Some(aligned_forward(c)));
    h.check_invariants();
}
