//! Soak runs: the trains of each fixture, and of a stored layout, under
//! random strategies for many ticks. The run checks the invariants after
//! every input; see `brickrail_core::testing::soak`.

use brickrail_core::layout::Layout;
use brickrail_core::primitives::*;
use brickrail_core::stored::decode_layout;
use brickrail_core::testing::soak::{SoakReport, soak_run, with_random_strategies};
use brickrail_core::testing::*;
use brickrail_core::time::Duration;

const DWELL: Duration = Duration::from_millis(500);

/// Each fixture with its trains in home blocks, and whether its trains can
/// move at all under a destination for every block.
fn fixtures() -> Vec<(&'static str, Layout, bool)> {
    let mut straight = straight_two_blocks();
    home(&mut straight.layout, straight.train, aligned(straight.a));
    let mut oval = oval();
    home(&mut oval.layout, oval.train_1, aligned(oval.bottom));
    home(&mut oval.layout, oval.train_2, against(oval.top));
    let mut siding = oval_with_siding();
    home(&mut siding.layout, siding.train_1, against(siding.top));
    home(&mut siding.layout, siding.train_2, aligned(siding.bottom));
    vec![
        ("straight with two blocks", straight.layout, true),
        // Two trains on two blocks: each is only ever sent to the block the
        // other stands in, and a move needs its end block clear, so neither
        // is served.
        ("oval", oval.layout, false),
        ("oval with siding", siding.layout, true),
    ]
}

/// A layout drawn in the editor: 13 blocks on two levels joined by a ramp
/// and a bridge, three trains in a three-block storage yard, and one random
/// strategy that all three follow, which draws from a two-block city, a
/// three-block harbour and the storage yard.
fn bridge_and_layers() -> Layout {
    decode_layout(include_str!("layouts/bridge_and_layers_trains.json")).unwrap()
}

/// Defines trains until `count` are placed, each in the first block that
/// has no train and that a train may stand in.
fn place_trains(layout: &mut Layout, count: usize) {
    let blocks: Vec<BlockID> = layout.blocks.keys().copied().collect();
    let mut free = blocks.into_iter().filter(|&block| {
        let homes = &mut layout.trains.values().filter_map(|train| train.home);
        !homes.any(|home| home.block == block)
    });
    let free: Vec<BlockID> = free.by_ref().collect();
    let mut free = free.into_iter();
    while layout.trains.values().filter(|t| t.home.is_some()).count() < count {
        let id = layout.trains.keys().map(|id| id.0 + 1).max().unwrap_or(0);
        let train = train(layout, id, &format!("Train {}", id + 1));
        loop {
            let block = free.next().expect("a free block for the train");
            let mut data = layout.trains[&train].clone();
            data.home = Some(aligned(block));
            if layout.check_train(train, &data).is_ok() {
                layout.trains.insert(train, data);
                break;
            }
        }
    }
}

fn summary(report: &SoakReport) -> String {
    format!(
        "destinations given {:?}, legs driven {:?}",
        report.destinations_given.values().collect::<Vec<_>>(),
        report.legs_driven.values().collect::<Vec<_>>()
    )
}

#[test]
fn soak_runs_on_every_fixture_keep_the_invariants() {
    for (name, layout, trains_can_move) in fixtures() {
        let trains = layout.trains.len() as u64;
        let mut legs_driven = 0;
        for run in 0..8 {
            let seeds: Vec<u64> = (0..trains).map(|train| run * trains + train).collect();
            let report = soak_run(with_random_strategies(layout.clone(), &seeds, DWELL), 1500);
            println!("{name}, seeds {seeds:?}: {}", summary(&report));
            legs_driven += report.total_legs_driven();
        }
        // Strategies draw without regard to each other, so the trains of
        // one run may come to stand for good. Over all the runs they move.
        assert_eq!(
            legs_driven > 0,
            trains_can_move,
            "{name}: {legs_driven} legs"
        );
    }
}

#[test]
fn a_soak_run_is_repeated_exactly_from_its_layout_and_seeds() {
    let (_, layout, _) = fixtures().pop().unwrap();
    let run = || {
        soak_run(
            with_random_strategies(layout.clone(), &[7, 11], DWELL),
            1500,
        )
    };
    assert_eq!(run(), run());
}

/// With the search unbounded, the pass 489 seconds into this run did not
/// end: all three trains had drawn the two-block city.
#[test]
fn three_trains_on_one_seed_keep_arriving_on_a_drawn_layout() {
    let report = soak_run(bridge_and_layers(), 8000);
    println!("{}", summary(&report));
    for (train, &given) in &report.destinations_given {
        assert!(given > 10, "{train:?} was given {given} destinations");
    }
}

#[test]
fn soak_runs_on_a_drawn_layout_keep_the_invariants() {
    for (trains, seeds, ticks) in [
        (3, vec![1, 2, 3], 6000),
        (3, vec![4, 5, 6], 6000),
        (5, vec![1, 2, 3, 4, 5], 3000),
        (7, vec![1, 2, 3, 4, 5, 6, 7], 1000),
    ] {
        let mut layout = bridge_and_layers();
        place_trains(&mut layout, trains);
        let report = soak_run(with_random_strategies(layout, &seeds, DWELL), ticks);
        println!("{trains} trains, seeds {seeds:?}: {}", summary(&report));
        assert!(report.total_legs_driven() > 0, "no train moved");
    }
}
