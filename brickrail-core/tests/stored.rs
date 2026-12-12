//! The stored form of a layout and of persistent state: what is written
//! reads back the same, and what cannot be read is rejected.

use brickrail_core::layout::marker::MarkerData;
use brickrail_core::layout::{InvalidLayout, Layout};
use brickrail_core::persistent::PersistentState;
use brickrail_core::primitives::StrategyID;
use brickrail_core::stored::{
    DecodeError, VERSION, decode_layout, decode_state, encode_layout, encode_state,
};
use brickrail_core::testing::edit_walk::{Tally, edit_walk};
use brickrail_core::testing::{aligned_forward, ew, oval, oval_with_siding, straight_two_blocks};

fn fixtures() -> Vec<Layout> {
    vec![
        Layout::default(),
        straight_two_blocks().layout,
        oval().layout,
        oval_with_siding().layout,
    ]
}

#[test]
fn a_layout_reads_back_as_it_was_written() {
    for layout in fixtures() {
        assert_eq!(decode_layout(&encode_layout(&layout)), Ok(layout));
    }
}

#[test]
fn layouts_an_edit_walk_makes_read_back_as_written() {
    let mut tally = Tally::default();
    for layout in fixtures() {
        for seed in 0..40 {
            let client = edit_walk(layout.clone(), seed, 30, &mut tally);
            let walked = client.layout().clone();
            assert_eq!(decode_layout(&encode_layout(&walked)), Ok(walked));
        }
    }
}

#[test]
fn persistent_state_reads_back_as_it_was_written() {
    let fixture = oval();
    let state = PersistentState {
        trains: [(fixture.train_1, aligned_forward(fixture.bottom))].into(),
        ..PersistentState::default()
    };
    assert_eq!(decode_state(&encode_state(&state)), Ok(state));
}

#[test]
fn another_version_is_rejected_by_its_number() {
    let text = encode_layout(&oval().layout).replacen(
        &format!("\"version\": {VERSION}"),
        "\"version\": 7",
        1,
    );
    assert_eq!(decode_layout(&text), Err(DecodeError::Version(7)));
}

#[test]
fn an_invalid_layout_is_rejected() {
    let mut layout = straight_two_blocks().layout;
    layout.markers.insert(ew(50, 50), MarkerData::default());
    assert_eq!(
        decode_layout(&encode_layout(&layout)),
        Err(DecodeError::Invalid(InvalidLayout::MarkerWithoutTrack(ew(
            50, 50
        ))))
    );
}

#[test]
fn a_default_strategy_the_layout_lacks_is_invalid() {
    let mut layout = straight_two_blocks().layout;
    layout.default_strategy = Some(StrategyID(3));
    assert_eq!(
        decode_layout(&encode_layout(&layout)),
        Err(DecodeError::Invalid(InvalidLayout::DefaultWithoutStrategy(
            StrategyID(3)
        )))
    );
}

#[test]
fn text_that_is_no_document_is_an_error() {
    for text in ["", "{}", "[]", "{\"version\": 0}", "{\"layout\": {}}", "x"] {
        assert!(
            matches!(decode_layout(text), Err(DecodeError::Malformed(_))),
            "{text:?}"
        );
    }
}

#[test]
fn a_damaged_document_is_an_error_wherever_it_breaks() {
    let text = encode_layout(&oval_with_siding().layout);
    for (cut, _) in text.char_indices() {
        assert!(decode_layout(&text[..cut]).is_err());
    }
    // A track ID cut short inside an otherwise well-formed document.
    let short = text.replacen("|EW\"", "\"", 1);
    assert!(matches!(
        decode_layout(&short),
        Err(DecodeError::Malformed(_))
    ));
}
