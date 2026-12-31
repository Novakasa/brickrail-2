//! The stored form of a layout and of persistent state: what is written
//! reads back the same, and what cannot be read is rejected.

use brickrail_core::layout::marker::MarkerData;
use brickrail_core::layout::{InvalidLayout, Layout};
use brickrail_core::persistent::PersistentState;
use brickrail_core::primitives::{StrategyID, TrainID};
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
        Err(DecodeError::Invalid(InvalidLayout::DefaultStrategyUnknown(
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

#[test]
fn a_document_from_before_the_rule_for_names_is_read_with_names_that_fit_it() {
    let mut fixture = straight_two_blocks();
    let train = fixture.train;
    let (a, b) = (fixture.a, fixture.b);
    // Written with a block that has no name, as `null`, and with two trains
    // of one name.
    let name = fixture.layout.trains[&train].name.clone();
    let mut twin = fixture.layout.trains[&train].clone();
    twin.home = None;
    fixture.layout.trains.insert(TrainID(train.0 + 1), twin);
    fixture.layout.blocks.get_mut(&b).unwrap().name.clear();
    let written = encode_layout(&fixture.layout);
    let mut document: serde_json::Value = serde_json::from_str(&written).unwrap();
    document["layout"]["blocks"][b.to_string()]["name"] = serde_json::Value::Null;

    let read = decode_layout(&document.to_string()).unwrap();
    // The block is named by its id; the later train has a number after its
    // name. What had a name of its own keeps it.
    assert_eq!(read.blocks[&b].name, b.to_string());
    assert_eq!(read.blocks[&a].name, fixture.layout.blocks[&a].name);
    assert_eq!(read.trains[&train].name, name);
    assert_eq!(read.trains[&TrainID(train.0 + 1)].name, format!("{name} 2"));
    read.validate().unwrap();
}

#[test]
fn a_document_with_an_unset_passthrough_speed_is_read_with_cruise() {
    let fixture = straight_two_blocks();
    let written = encode_layout(&fixture.layout);
    let mut document: serde_json::Value = serde_json::from_str(&written).unwrap();
    document["layout"]["blocks"][fixture.a.to_string()]["aligned"]["passthrough_speed"] =
        serde_json::Value::Null;

    let read = decode_layout(&document.to_string()).unwrap();
    assert_eq!(read, fixture.layout);
}

#[test]
fn a_document_from_before_prohibited_directions_is_read_with_none() {
    let fixture = straight_two_blocks();
    let written = encode_layout(&fixture.layout);
    let mut document: serde_json::Value = serde_json::from_str(&written).unwrap();
    document["layout"]
        .as_object_mut()
        .unwrap()
        .remove("prohibited_directions")
        .unwrap();

    let read = decode_layout(&document.to_string()).unwrap();
    assert_eq!(read, fixture.layout);
}

#[test]
fn a_document_from_before_switch_slots_is_read_with_a_slot_for_each_pulse_motor() {
    use brickrail_core::layout::hub::PulseMotorData;
    use brickrail_core::layout::switch::{BranchMapping, SwitchData};
    use brickrail_core::primitives::{PulseMotorID, PulseState};

    let mut layout = oval_with_siding().layout;
    let (&switch, _) = layout.switches.iter().next().unwrap();
    let branches = layout.branches(switch);
    for id in [3, 12] {
        let data = PulseMotorData::unbound(format!("motor {id}"));
        layout.pulse_motors.insert(PulseMotorID(id), data);
    }
    let entry = SwitchData {
        pulse_motor_slots: vec![Some(PulseMotorID(3)), Some(PulseMotorID(12))],
        branch_mappings: vec![
            BranchMapping {
                branch: branches[0],
                slot_states: vec![PulseState::A, PulseState::B],
            },
            BranchMapping {
                branch: branches[1],
                slot_states: vec![PulseState::B, PulseState::B],
            },
        ],
    };
    layout.switches.insert(switch, entry);

    // The form before: the pulse motors listed, in any order, and each
    // mapping's states by pulse motor.
    let mut document: serde_json::Value = serde_json::from_str(&encode_layout(&layout)).unwrap();
    let stored = document["layout"]["switches"][switch.to_string()]
        .as_object_mut()
        .unwrap();
    stored.remove("pulse_motor_slots").unwrap();
    stored.insert("pulse_motors".into(), serde_json::json!([12, 3]));
    let states_before = [("A", "B"), ("B", "B")];
    for (mapping, (first, second)) in stored["branch_mappings"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(states_before)
    {
        let mapping = mapping.as_object_mut().unwrap();
        mapping.remove("slot_states").unwrap();
        mapping.insert(
            "pulse_motor_states".into(),
            serde_json::json!({ "3": first, "12": second }),
        );
    }

    assert_eq!(decode_layout(&document.to_string()), Ok(layout));
}

#[test]
fn a_state_document_from_before_pulse_motor_states_is_read_with_none() {
    let text = r#"{"version": 0, "state": {"trains": {}, "switches": {}}}"#
        .replace("0", &VERSION.to_string());
    let state = decode_state(&text).unwrap();
    assert!(state.pulse_motors.is_empty());
}
