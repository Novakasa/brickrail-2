//! Edit walks: seeded random walks of layout commands from each fixture and
//! from an empty layout. The harness checks validity after every command;
//! see `brickrail_core::testing::edit_walk`.

use brickrail_core::layout::Layout;
use brickrail_core::testing::edit_walk::{KINDS, Tally, edit_walk};
use brickrail_core::testing::{oval, oval_with_siding, straight_two_blocks};

const SEEDS: u64 = 300;
const STEPS: usize = 40;

#[test]
fn walks_from_every_fixture_keep_the_layout_valid() {
    let fixtures = [
        Layout::default(),
        straight_two_blocks().layout,
        oval().layout,
        oval_with_siding().layout,
    ];
    let mut tally = Tally::default();
    for layout in &fixtures {
        for seed in 0..SEEDS {
            edit_walk(layout.clone(), seed, STEPS, &mut tally);
        }
    }
    // The walks mean nothing if their commands never land: every kind has
    // to have been both accepted and rejected.
    for kind in KINDS {
        assert!(
            tally.accepted(kind) > 0,
            "no {kind} was accepted: {tally:?}"
        );
        assert!(
            tally.rejected(kind) > 0,
            "no {kind} was rejected: {tally:?}"
        );
    }
    println!("{tally:#?}");
}
