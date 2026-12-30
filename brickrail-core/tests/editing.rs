//! The editing boundary: commands in, changes out. Every scenario runs
//! through the `EditClient` harness, which checks after each command that a
//! mirror applying the emitted changes equals the editor's layout and that
//! the layout is valid.

use std::collections::BTreeMap;

use brickrail_core::editing::{
    LayoutCommand, LayoutCommandRejection, LayoutEditor, resolve_command,
};
use brickrail_core::layout::block::{BlockData, DirectedBlockConfig};
use brickrail_core::layout::destination::Destination;
use brickrail_core::layout::hub::{Binding, HubData, PulseMotorData};
use brickrail_core::layout::marker::MarkerData;
use brickrail_core::layout::strategy::{Strategy, StrategyPolicy};
use brickrail_core::layout::switch::{BranchMapping, SwitchData};
use brickrail_core::layout::train::{TrainData, TrainHardware, TrainMotor};
use brickrail_core::layout::{Layout, LayoutChange, LayoutChangeError, Named};
use brickrail_core::primitives::*;
use brickrail_core::testing::{
    EditClient, against, aligned, ew, ns, straight_two_blocks, toward, track,
};
use brickrail_core::time::Duration;

fn east(x: i32) -> DirectedTrackID {
    toward(ew(x, 0), Cardinal::E)
}

fn block_data(name: &str, section: Vec<DirectedTrackID>) -> BlockData {
    BlockData {
        name: name.to_string(),
        section,
        ..BlockData::default()
    }
}

fn marker(color: MarkerColor) -> Option<MarkerData> {
    Some(MarkerData { color })
}

/// The straight fixture built by commands, as a client would build it.
fn straight_by_commands() -> EditClient {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(
        (0..10).map(|x| ew(x, 0)).collect(),
    ));
    client.command_must_apply(LayoutCommand::AddBlock(block_data(
        "a",
        (0..=2).map(east).collect(),
    )));
    client.command_must_apply(LayoutCommand::AddBlock(block_data(
        "b",
        (7..=9).map(east).collect(),
    )));
    client.command_must_apply(LayoutCommand::SetTrain {
        train: TrainID(1),
        data: Some(TrainData {
            name: "red".to_string(),
            ..TrainData::default()
        }),
    });
    client
}

// ---- oracles -------------------------------------------------------------

#[test]
fn a_fixture_built_by_commands_equals_the_fixture_built_by_mutations() {
    let by_commands = straight_by_commands();
    assert_eq!(*by_commands.layout(), straight_two_blocks().layout);
}

#[test]
fn every_change_applied_then_inverted_restores_the_layout() {
    let client = straight_by_commands();
    for change in client.changes.clone() {
        let mut layout = client.layout().clone();
        let before = layout.clone();
        // Not every recorded change fits the final layout; skip those that
        // do not, since only fitting changes have a meaningful inverse here.
        if layout.apply_change(&change).is_ok() {
            layout.apply_change(&change.inverse()).unwrap();
            assert_eq!(layout, before, "{change:?}");
        }
    }
    // The whole recorded stream, inverted in reverse, empties the layout.
    let mut layout = client.layout().clone();
    layout
        .apply_changes(&LayoutChange::inverses(&client.changes))
        .unwrap();
    assert_eq!(layout, Layout::default());
}

#[test]
fn undo_is_identity_over_a_long_session() {
    let mut client = straight_by_commands();
    let snapshots: Vec<Layout> = {
        let mut snaps = vec![client.layout().clone()];
        client.command_must_apply(LayoutCommand::RemoveTracks(vec![ew(1, 0)]));
        snaps.push(client.layout().clone());
        client.command_must_apply(LayoutCommand::SetMarker {
            track: ew(5, 0),
            marker: marker(MarkerColor::Blue),
        });
        snaps.push(client.layout().clone());
        client.command_must_apply(LayoutCommand::AddTracks(vec![ns(5, 1), ns(5, 2)]));
        snaps.push(client.layout().clone());
        client.command_must_apply(LayoutCommand::RemoveBlock(BlockID::new(ew(7, 0), ew(9, 0))));
        snaps.push(client.layout().clone());
        snaps
    };
    for expected in snapshots.iter().rev().skip(1) {
        client.undo();
        assert_eq!(client.layout(), expected);
    }
    for expected in snapshots.iter().skip(1) {
        client.redo();
        assert_eq!(client.layout(), expected);
    }
}

// ---- tracks and connections -------------------------------------------------

#[test]
fn a_run_of_tracks_is_added_with_its_connections() {
    let mut client = EditClient::new(Layout::default());
    let response =
        client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0), ew(1, 0), ew(2, 0)]));
    assert_eq!(response.changes.len(), 5);
    assert_eq!(client.layout().tracks.len(), 3);
    assert_eq!(client.layout().connections.len(), 2);
    assert!(response.can_undo);
    assert!(response.has_unsaved_changes);
}

#[test]
fn a_run_over_existing_tracks_adds_only_what_is_missing() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0), ew(1, 0)]));
    let response = client.command_must_apply(LayoutCommand::AddTracks(vec![ew(1, 0), ew(2, 0)]));
    assert_eq!(
        response.changes,
        vec![
            LayoutChange::AddTrack(ew(2, 0)),
            LayoutChange::AddConnection(ew(1, 0).get_connection_to(ew(2, 0)).unwrap()),
        ]
    );
}

#[test]
fn a_run_that_does_not_connect_is_rejected_whole() {
    let mut client = EditClient::new(Layout::default());
    let result = client.command(LayoutCommand::AddTracks(vec![ew(0, 0), ew(1, 0), ew(3, 0)]));
    assert_eq!(
        result,
        Err(LayoutCommandRejection::TracksNotAdjacent {
            from: ew(1, 0),
            to: ew(3, 0),
        })
    );
    assert!(client.layout().tracks.is_empty());
    assert!(!client.editor.can_undo());
}

#[test]
fn a_command_without_effect_succeeds_and_leaves_no_history() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    let response = client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    assert!(response.changes.is_empty());
    assert_eq!(client.editor.history().len(), 1);
}

#[test]
fn a_portal_connects_tracks_that_are_not_adjacent() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(5, 5)]));
    let portal = TrackConnectionID::new(east(0), toward(ew(5, 5), Cardinal::W));
    client.command_must_apply(LayoutCommand::AddConnection(portal));
    assert!(client.layout().connections.contains(&portal));
    assert!(portal.is_portal());
    // The two track ends may be named either way round.
    let turned = TrackConnectionID {
        track_a: portal.track_b,
        track_b: portal.track_a,
    };
    assert!(
        client
            .command_must_apply(LayoutCommand::AddConnection(turned))
            .changes
            .is_empty()
    );
    client.command_must_apply(LayoutCommand::RemoveConnection(turned));
    assert!(client.layout().connections.is_empty());
}

#[test]
fn a_portal_is_the_only_connection_at_its_track_ends() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(5, 5)]));
    let portal = TrackConnectionID::new(east(0), toward(ew(5, 5), Cardinal::W));
    client.command_must_apply(LayoutCommand::AddConnection(portal));

    // A run on from the portal's track end lays its tracks and leaves out
    // the connection that would make the portal a branch of a switch.
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0), ew(1, 0), ew(2, 0)]));
    let beside = ew(0, 0).get_connection_to(ew(1, 0)).unwrap();
    assert!(client.layout().tracks.contains(&ew(1, 0)));
    assert!(!client.layout().connections.contains(&beside));
    let beyond = ew(1, 0).get_connection_to(ew(2, 0)).unwrap();
    assert!(client.layout().connections.contains(&beyond));
    // Asked for by itself the connection is refused.
    assert_eq!(
        client.command(LayoutCommand::AddConnection(beside)),
        Err(LayoutCommandRejection::PortalBranch(SwitchID(east(0))))
    );
    // So is a portal to a track end that has a connection, and a second
    // portal at the first one's.
    let onto_connected = TrackConnectionID::new(toward(ew(5, 5), Cardinal::E), east(1));
    assert_eq!(
        client.command(LayoutCommand::AddConnection(onto_connected)),
        Err(LayoutCommandRejection::PortalBranch(SwitchID(east(1))))
    );
    let second = TrackConnectionID::new(east(0), toward(ew(5, 5), Cardinal::E));
    assert_eq!(
        client.command(LayoutCommand::AddConnection(second)),
        Err(LayoutCommandRejection::PortalBranch(SwitchID(east(0))))
    );
    assert!(client.layout().switches.is_empty());
    // The other end of the portal's track is free.
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(-1, 0), ew(0, 0)]));
    assert_eq!(client.layout().connections.len(), 3);
}

#[test]
fn moved_tracks_take_what_lies_wholly_on_them() {
    let fixture = straight_two_blocks();
    let mut client = EditClient::new(fixture.layout.clone());
    let mut data = client.layout().trains[&fixture.train].clone();
    data.home = Some(against(fixture.a));
    client.command_must_apply(LayoutCommand::SetTrain {
        train: fixture.train,
        data: Some(data),
    });
    let destination = DestinationID(1);
    client.command_must_apply(LayoutCommand::SetDestination {
        destination,
        data: Some(d(1, Destination::for_blocks([fixture.a, fixture.b]))),
    });
    let portal = TrackConnectionID::new(toward(ew(0, 0), Cardinal::W), east(9));
    client.command_must_apply(LayoutCommand::AddConnection(portal));
    let named = client.layout().blocks[&fixture.a].clone();

    // Block `a` is tracks 0..=2; track 3 goes too, and block `b` stays.
    let moved = client.command_must_apply(LayoutCommand::MoveTracks {
        tracks: (0..=3).map(|x| ew(x, 0)).collect(),
        dx: 1,
        dy: 2,
    });
    let layout = client.layout();
    let a = BlockID::new(ew(1, 2), ew(3, 2));
    assert!(
        moved
            .created_subjects
            .contains(&brickrail_core::interaction::Subject::Block(a))
    );
    for x in 0..=3 {
        assert!(!layout.tracks.contains(&ew(x, 0)));
        assert!(layout.tracks.contains(&ew(x + 1, 2)));
    }
    // The connections between them went with them; the one to track 4 did
    // not, and the portal kept the end that stayed.
    assert!(
        layout
            .connections
            .contains(&ew(1, 2).get_connection_to(ew(2, 2)).unwrap())
    );
    let kept = TrackConnectionID::new(toward(ew(1, 2), Cardinal::W), east(9));
    assert!(layout.connections.contains(&kept));
    assert_eq!(layout.connections.len(), 3 + 1 + 5);
    assert_eq!(layout.blocks[&a].name, named.name);
    assert_eq!(layout.blocks[&a].section.len(), 3);
    assert!(layout.markers.contains_key(&ew(1, 2)) && layout.markers.contains_key(&ew(3, 2)));
    assert!(!layout.markers.contains_key(&ew(0, 0)));
    assert_eq!(layout.trains[&fixture.train].home, Some(against(a)));
    assert_eq!(
        layout.destinations[&destination],
        d(1, Destination::for_blocks([a, fixture.b]))
    );

    // One undo puts all of it back.
    client.undo();
    assert_eq!(client.layout().blocks[&fixture.a], named);
    assert!(client.layout().connections.contains(&portal));
    assert_eq!(
        client.layout().trains[&fixture.train].home,
        Some(against(fixture.a))
    );
}

#[test]
fn a_move_onto_tracks_that_stay_keeps_them_and_joins_them() {
    let fixture = straight_two_blocks();
    let mut client = EditClient::new(fixture.layout.clone());
    let tracks: Vec<TrackID> = (0..=3).map(|x| ew(x, 0)).collect();
    let by = |dx: i32| LayoutCommand::MoveTracks {
        tracks: tracks.clone(),
        dx,
        dy: 0,
    };
    // Onto cells its own tracks leave.
    client.command_must_apply(by(-1));
    assert!(client.layout().tracks.contains(&ew(-1, 0)));
    assert!(
        client
            .layout()
            .blocks
            .contains_key(&BlockID::new(ew(-1, 0), ew(1, 0)))
    );
    assert!(!client.layout().tracks.contains(&ew(3, 0)));
    // Nowhere is no change, and an unknown track is rejected.
    let nowhere = LayoutCommand::MoveTracks {
        tracks: vec![ew(0, 0)],
        dx: 0,
        dy: 0,
    };
    assert!(client.command_must_apply(nowhere).changes.is_empty());
    let unknown = LayoutCommand::MoveTracks {
        tracks: vec![ew(0, 7)],
        dx: 1,
        dy: 0,
    };
    assert_eq!(
        client.command(unknown).unwrap_err(),
        LayoutCommandRejection::UnknownTrack(ew(0, 7))
    );
}

#[test]
fn a_track_that_stays_is_kept_where_a_moved_one_lands_on_it() {
    // Block `a` is tracks 0..=2 and block `b` tracks 7..=9.
    let fixture = straight_two_blocks();
    let mut client = EditClient::new(fixture.layout.clone());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(4, 1), ew(5, 1), ew(6, 1)]));
    client.command_must_apply(LayoutCommand::SetMarker {
        track: ew(4, 1),
        marker: Some(MarkerData {
            color: MarkerColor::Red,
        }),
    });
    let stayed = client.layout().clone();

    // A spur dropped along the line from track 6 on: its last track lands
    // on block `b`'s first.
    let moved = client.command_must_apply(LayoutCommand::MoveTracks {
        tracks: vec![ew(4, 1), ew(5, 1), ew(6, 1)],
        dx: 2,
        dy: -1,
    });
    let layout = client.layout();
    // No track was laid: all three were there, and stay as they were.
    assert!(
        !moved
            .changes
            .iter()
            .any(|c| matches!(c, LayoutChange::AddTrack(_)))
    );
    assert_eq!(layout.tracks.len(), 10);
    assert_eq!(layout.blocks, stayed.blocks);
    assert_eq!(layout.markers[&ew(7, 0)], stayed.markers[&ew(7, 0)]);
    assert_eq!(layout.connections.len(), 9);
    // A marker goes to a track that has none.
    assert_eq!(layout.markers[&ew(6, 0)].color, MarkerColor::Red);

    // A block that lands on another is not placed; the other stays.
    let mut client = EditClient::new(fixture.layout.clone());
    client.command_must_apply(LayoutCommand::MoveTracks {
        tracks: vec![ew(0, 0), ew(1, 0), ew(2, 0)],
        dx: 7,
        dy: 0,
    });
    let layout = client.layout();
    assert_eq!(layout.blocks.keys().collect::<Vec<_>>(), [&fixture.b]);
    assert_eq!(layout.blocks[&fixture.b], fixture.layout.blocks[&fixture.b]);
    assert_eq!(layout.tracks.len(), 7);
}

#[test]
fn moving_part_of_a_block_removes_the_block() {
    let fixture = straight_two_blocks();
    let mut client = EditClient::new(fixture.layout.clone());
    client.command_must_apply(LayoutCommand::MoveTracks {
        tracks: vec![ew(0, 0), ew(1, 0)],
        dx: 0,
        dy: 1,
    });
    assert_eq!(
        client.layout().blocks.keys().collect::<Vec<_>>(),
        [&fixture.b]
    );
    assert!(client.layout().markers.contains_key(&ew(0, 1)));
    assert!(client.layout().markers.contains_key(&ew(2, 0)));
}

#[test]
fn connecting_an_unknown_track_is_rejected() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    let conn = ew(0, 0).get_connection_to(ew(1, 0)).unwrap();
    assert_eq!(
        client.command(LayoutCommand::AddConnection(conn)),
        Err(LayoutCommandRejection::UnknownTrack(ew(1, 0)))
    );
}

#[test]
fn removing_a_track_cascades_to_connections_marker_and_blocks() {
    let mut client = straight_by_commands();
    client.command_must_apply(LayoutCommand::SetMarker {
        track: ew(1, 0),
        marker: marker(MarkerColor::Red),
    });
    let a = BlockID::new(ew(0, 0), ew(2, 0));
    let response = client.command_must_apply(LayoutCommand::RemoveTracks(vec![ew(1, 0)]));
    let layout = client.layout();
    assert!(!layout.tracks.contains(&ew(1, 0)));
    assert!(!layout.markers.contains_key(&ew(1, 0)));
    assert!(
        !layout.blocks.contains_key(&a),
        "block a ran through the track"
    );
    assert!(
        layout
            .blocks
            .contains_key(&BlockID::new(ew(7, 0), ew(9, 0)))
    );
    assert_eq!(layout.connections.len(), 7);
    // Dependents go first, the track last, so every prefix is valid.
    assert!(
        matches!(&response.changes[0], LayoutChange::SetBlock(set) if set.id == a && set.to.is_none())
    );
    assert_eq!(
        response.changes.last(),
        Some(&LayoutChange::RemoveTrack(ew(1, 0)))
    );
    // The endpoint markers the removed block spawned stay: they are tiles.
    assert!(layout.markers.contains_key(&ew(0, 0)));
    assert!(layout.markers.contains_key(&ew(2, 0)));
}

#[test]
fn removing_an_unknown_track_is_rejected() {
    let mut client = straight_by_commands();
    assert_eq!(
        client.command(LayoutCommand::RemoveTracks(vec![ew(0, 0), ew(20, 0)])),
        Err(LayoutCommandRejection::UnknownTrack(ew(20, 0)))
    );
}

#[test]
fn removing_a_connection_removes_the_blocks_that_cross_it() {
    let mut client = straight_by_commands();
    let conn = ew(0, 0).get_connection_to(ew(1, 0)).unwrap();
    client.command_must_apply(LayoutCommand::RemoveConnection(conn));
    assert!(
        !client
            .layout()
            .blocks
            .contains_key(&BlockID::new(ew(0, 0), ew(2, 0)))
    );
    assert!(
        client
            .layout()
            .blocks
            .contains_key(&BlockID::new(ew(7, 0), ew(9, 0)))
    );
    let unrelated = ew(3, 0).get_connection_to(ew(4, 0)).unwrap();
    client.command_must_apply(LayoutCommand::RemoveConnection(unrelated));
    assert_eq!(client.layout().blocks.len(), 1);
}

// ---- markers ----------------------------------------------------------------

#[test]
fn a_marker_is_set_changed_and_removed() {
    let mut client = straight_by_commands();
    client.command_must_apply(LayoutCommand::SetMarker {
        track: ew(5, 0),
        marker: marker(MarkerColor::Red),
    });
    assert_eq!(client.layout().markers[&ew(5, 0)].color, MarkerColor::Red);
    client.command_must_apply(LayoutCommand::SetMarker {
        track: ew(5, 0),
        marker: marker(MarkerColor::Green),
    });
    assert_eq!(client.layout().markers[&ew(5, 0)].color, MarkerColor::Green);
    client.command_must_apply(LayoutCommand::SetMarker {
        track: ew(5, 0),
        marker: None,
    });
    assert!(!client.layout().markers.contains_key(&ew(5, 0)));
    assert_eq!(
        client.command(LayoutCommand::SetMarker {
            track: ew(50, 0),
            marker: None,
        }),
        Err(LayoutCommandRejection::UnknownTrack(ew(50, 0)))
    );
}

#[test]
fn removing_a_block_endpoint_marker_removes_the_block() {
    let mut client = straight_by_commands();
    client.command_must_apply(LayoutCommand::SetMarker {
        track: ew(2, 0),
        marker: None,
    });
    assert!(
        !client
            .layout()
            .blocks
            .contains_key(&BlockID::new(ew(0, 0), ew(2, 0)))
    );
    assert!(!client.layout().markers.contains_key(&ew(2, 0)));
}

#[test]
fn recolouring_a_block_endpoint_marker_keeps_the_block() {
    let mut client = straight_by_commands();
    client.command_must_apply(LayoutCommand::SetMarker {
        track: ew(2, 0),
        marker: marker(MarkerColor::Yellow),
    });
    assert!(
        client
            .layout()
            .blocks
            .contains_key(&BlockID::new(ew(0, 0), ew(2, 0)))
    );
}

// ---- blocks -----------------------------------------------------------------

#[test]
fn adding_a_block_sets_endpoint_markers_only_where_none_sit() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks((0..4).map(|x| ew(x, 0)).collect()));
    client.command_must_apply(LayoutCommand::SetMarker {
        track: ew(0, 0),
        marker: marker(MarkerColor::Red),
    });
    let response = client.command_must_apply(LayoutCommand::AddBlock(block_data(
        "a",
        (0..=3).map(east).collect(),
    )));
    assert_eq!(response.changes.len(), 2, "one marker and the block");
    assert_eq!(client.layout().markers[&ew(0, 0)].color, MarkerColor::Red);
    assert_eq!(client.layout().markers[&ew(3, 0)].color, MarkerColor::None);
}

#[test]
fn a_block_section_must_be_a_connected_chain_of_known_tracks() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0), ew(1, 0)]));
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(3, 0)]));
    assert_eq!(
        client.command(LayoutCommand::AddBlock(block_data("x", vec![]))),
        Err(LayoutCommandRejection::InvalidSection)
    );
    assert_eq!(
        client.command(LayoutCommand::AddBlock(block_data(
            "x",
            vec![east(0), east(5)]
        ))),
        Err(LayoutCommandRejection::UnknownTrack(ew(5, 0)))
    );
    assert_eq!(
        client.command(LayoutCommand::AddBlock(block_data(
            "x",
            vec![east(1), east(3)]
        ))),
        Err(LayoutCommandRejection::InvalidSection)
    );
    // Both tracks exist and are adjacent, but the directed pair does not
    // point along the connection.
    assert_eq!(
        client.command(LayoutCommand::AddBlock(block_data(
            "x",
            vec![east(0), toward(ew(1, 0), Cardinal::W)]
        ))),
        Err(LayoutCommandRejection::InvalidSection)
    );
    assert!(client.layout().blocks.is_empty());
}

#[test]
fn a_duplicate_block_is_rejected() {
    let mut client = straight_by_commands();
    assert_eq!(
        client.command(LayoutCommand::AddBlock(block_data(
            "again",
            (0..=2).map(east).collect()
        ))),
        Err(LayoutCommandRejection::DuplicateBlock(BlockID::new(
            ew(0, 0),
            ew(2, 0)
        )))
    );
}

#[test]
fn setting_a_block_changes_its_config_and_keeps_its_endpoints() {
    let mut client = straight_by_commands();
    let a = BlockID::new(ew(0, 0), ew(2, 0));
    let mut data = client.layout().blocks[&a].clone();
    data.aligned = DirectedBlockConfig {
        passthrough_speed: TrainSpeed::Fast,
    };
    let response = client.command_must_apply(LayoutCommand::SetBlock {
        block: a,
        data: data.clone(),
    });
    assert_eq!(response.changes.len(), 1);
    assert_eq!(client.layout().blocks[&a], data);

    // Setting the same data again is a no-op.
    let response = client.command_must_apply(LayoutCommand::SetBlock { block: a, data });
    assert!(response.changes.is_empty());

    let moved = block_data("a", (0..=3).map(east).collect());
    assert_eq!(
        client.command(LayoutCommand::SetBlock {
            block: a,
            data: moved
        }),
        Err(LayoutCommandRejection::SectionChangesEndpoints {
            block: a,
            first: east(0),
            last: east(3),
        })
    );
    assert_eq!(
        client.command(LayoutCommand::SetBlock {
            block: BlockID::new(ew(3, 0), ew(4, 0)),
            data: block_data("x", vec![east(3), east(4)]),
        }),
        Err(LayoutCommandRejection::UnknownBlock(BlockID::new(
            ew(3, 0),
            ew(4, 0)
        )))
    );
}

#[test]
fn removing_a_block_keeps_its_markers() {
    let mut client = straight_by_commands();
    let a = BlockID::new(ew(0, 0), ew(2, 0));
    client.command_must_apply(LayoutCommand::RemoveBlock(a));
    assert!(!client.layout().blocks.contains_key(&a));
    assert!(client.layout().markers.contains_key(&ew(0, 0)));
    assert!(client.layout().markers.contains_key(&ew(2, 0)));
    assert_eq!(
        client.command(LayoutCommand::RemoveBlock(a)),
        Err(LayoutCommandRejection::UnknownBlock(a))
    );
}

// ---- trains -----------------------------------------------------------------

#[test]
fn a_train_definition_is_added_changed_and_removed() {
    let mut client = EditClient::new(Layout::default());
    let data = |name: &str| {
        Some(TrainData {
            name: name.to_string(),
            ..TrainData::default()
        })
    };
    client.command_must_apply(LayoutCommand::SetTrain {
        train: TrainID(1),
        data: data("red"),
    });
    client.command_must_apply(LayoutCommand::SetTrain {
        train: TrainID(1),
        data: data("crimson"),
    });
    assert_eq!(client.layout().trains[&TrainID(1)].name, "crimson");
    client.command_must_apply(LayoutCommand::SetTrain {
        train: TrainID(1),
        data: None,
    });
    assert!(client.layout().trains.is_empty());
    client.undo();
    assert_eq!(client.layout().trains[&TrainID(1)].name, "crimson");
}

#[test]
fn a_name_another_of_the_same_kind_has_is_rejected() {
    let mut client = straight_by_commands();
    let (a, b) = (
        BlockID::new(ew(0, 0), ew(2, 0)),
        BlockID::new(ew(7, 0), ew(9, 0)),
    );
    let taken = |name: &str| Err(LayoutCommandRejection::NameTaken(name.to_string()));
    let train = |id: u32, name: &str| LayoutCommand::SetTrain {
        train: TrainID(id),
        data: Some(TrainData {
            name: name.to_string(),
            ..TrainData::default()
        }),
    };

    // A second train may not be called what the first is; a block may.
    assert_eq!(client.command(train(2, "red")), taken("red"));
    client.command_must_apply(train(2, "a"));
    // A train keeps its own name through a change to itself.
    client.command_must_apply(train(1, "red"));

    let blocks = client.layout().blocks.clone();
    let renamed = |block: BlockID, name: &str| LayoutCommand::SetBlock {
        block,
        data: BlockData {
            name: name.to_string(),
            ..blocks[&block].clone()
        },
    };
    assert_eq!(client.command(renamed(b, "a")), taken("a"));
    client.command_must_apply(renamed(a, "a"));
    assert_eq!(
        client.command(LayoutCommand::AddBlock(block_data(
            "b",
            (3..=5).map(east).collect()
        ))),
        taken("b")
    );

    let stop = |id: u32, name: &str| LayoutCommand::SetDestination {
        destination: DestinationID(id),
        data: Some(Destination {
            name: name.to_string(),
            ..Destination::for_block(a)
        }),
    };
    client.command_must_apply(stop(1, "depot"));
    assert_eq!(client.command(stop(2, "depot")), taken("depot"));
    // None of a named kind goes without a name.
    assert_eq!(
        client.command(stop(2, "")),
        Err(LayoutCommandRejection::NameMissing)
    );

    let named = |id: u32, name: &str| {
        let strategy = Strategy {
            name: name.to_string(),
            ..schedule(vec![])
        };
        set_strategy(id, Some(strategy))
    };
    client.command_must_apply(named(1, "loop"));
    assert_eq!(client.command(named(2, "loop")), taken("loop"));
    client.command_must_apply(named(2, "depot"));
}

// ---- batches ----------------------------------------------------------------

#[test]
fn a_batch_applies_whole_as_one_history_entry() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::Batch(vec![
        LayoutCommand::AddTracks((0..3).map(|x| ew(x, 0)).collect()),
        LayoutCommand::AddBlock(block_data("a", (0..=2).map(east).collect())),
    ]));
    assert_eq!(client.layout().blocks.len(), 1);
    assert_eq!(client.editor.history().len(), 1);
    client.undo();
    assert_eq!(*client.layout(), Layout::default());
}

#[test]
fn a_batch_with_a_rejected_command_applies_nothing() {
    let mut client = straight_by_commands();
    let before = client.layout().clone();
    let result = client.command(LayoutCommand::Batch(vec![
        LayoutCommand::RemoveTracks(vec![ew(5, 0)]),
        LayoutCommand::RemoveTracks(vec![ew(50, 0)]),
    ]));
    assert_eq!(result, Err(LayoutCommandRejection::UnknownTrack(ew(50, 0))));
    assert_eq!(*client.layout(), before);
    assert_eq!(client.editor.history().len(), 4);
}

#[test]
fn history_commands_are_rejected_inside_a_batch() {
    let mut client = straight_by_commands();
    assert_eq!(
        client.command(LayoutCommand::Batch(vec![LayoutCommand::Undo])),
        Err(LayoutCommandRejection::UndoOrRedoInBatch)
    );
}

// ---- history ----------------------------------------------------------------

#[test]
fn undo_and_redo_report_their_availability() {
    let mut client = EditClient::new(Layout::default());
    assert_eq!(
        client.command(LayoutCommand::Undo),
        Err(LayoutCommandRejection::NothingToUndo)
    );
    assert_eq!(
        client.command(LayoutCommand::Redo),
        Err(LayoutCommandRejection::NothingToRedo)
    );
    let response = client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    assert!(response.can_undo && !response.can_redo);
    let response = client.undo();
    assert!(!response.can_undo && response.can_redo);
    assert_eq!(response.changes, vec![LayoutChange::RemoveTrack(ew(0, 0))]);
    let response = client.redo();
    assert!(response.can_undo && !response.can_redo);
    assert_eq!(response.changes, vec![LayoutChange::AddTrack(ew(0, 0))]);
}

#[test]
fn a_new_command_after_an_undo_discards_the_redo_tail() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(1, 0)]));
    client.undo();
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(2, 0)]));
    assert!(!client.editor.can_redo());
    assert_eq!(client.editor.history().len(), 2);
    assert!(client.layout().tracks.contains(&ew(2, 0)));
    assert!(!client.layout().tracks.contains(&ew(1, 0)));
}

#[test]
fn dirty_follows_the_history_position_relative_to_the_save() {
    let mut client = EditClient::new(Layout::default());
    assert!(!client.editor.has_unsaved_changes());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    assert!(client.editor.has_unsaved_changes());
    client.editor.mark_layout_saved();
    assert!(!client.editor.has_unsaved_changes());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(1, 0)]));
    assert!(client.editor.has_unsaved_changes());
    assert!(
        !client.undo().has_unsaved_changes,
        "back at the saved position"
    );
    assert!(
        client.undo().has_unsaved_changes,
        "before the saved position"
    );
    client.redo();
    assert!(!client.editor.has_unsaved_changes());
    client.redo();
    assert!(client.editor.has_unsaved_changes());
}

#[test]
fn a_save_that_new_edits_overwrote_is_out_of_reach() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    client.editor.mark_layout_saved();
    client.undo();
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(5, 5)]));
    assert!(
        client.editor.has_unsaved_changes(),
        "the same position, another layout"
    );
    client.undo();
    assert!(client.editor.has_unsaved_changes());
}

#[test]
fn an_unsaved_layout_stays_dirty_until_it_is_saved() {
    let mut client = EditClient::new(Layout::default());
    client.editor = LayoutEditor::new_with_unsaved_layout(Layout::default());
    assert!(client.editor.has_unsaved_changes());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0)]));
    assert!(
        client.undo().has_unsaved_changes,
        "back where it was opened"
    );
    client.editor.mark_layout_saved();
    assert!(!client.editor.has_unsaved_changes());
}

// ---- resolving as a query ---------------------------------------------------

#[test]
fn resolving_is_a_query_and_a_preview_leaves_the_layout_alone() {
    let fixture = straight_two_blocks();
    let before = fixture.layout.clone();
    let changes = resolve_command(
        &fixture.layout,
        &LayoutCommand::RemoveTracks(vec![ew(1, 0)]),
    )
    .unwrap();
    assert_eq!(fixture.layout, before);
    let preview = fixture.layout.preview(&changes).unwrap();
    assert_eq!(fixture.layout, before);
    assert!(!preview.tracks.contains(&ew(1, 0)));
    assert!(!preview.blocks.contains_key(&fixture.a));
    preview.validate().unwrap();

    // The editor answers the same query without touching its history.
    let editor = LayoutEditor::new(fixture.layout.clone());
    assert_eq!(
        editor.resolve_command(&LayoutCommand::RemoveTracks(vec![ew(1, 0)])),
        Ok(changes)
    );
    assert!(editor.history().is_empty());
    assert_eq!(
        editor.resolve_command(&LayoutCommand::Undo),
        Err(LayoutCommandRejection::NothingToUndo)
    );
}

#[test]
fn a_mirror_that_fell_out_of_step_notices() {
    let fixture = straight_two_blocks();
    let mut stale = fixture.layout.clone();
    stale
        .apply_change(&LayoutChange::RemoveTrack(ew(5, 0)))
        .unwrap();
    let changes = resolve_command(
        &fixture.layout,
        &LayoutCommand::RemoveTracks(vec![ew(5, 0)]),
    )
    .unwrap();
    // The connections still apply; the track is already gone.
    assert_eq!(
        stale.apply_changes(&changes),
        Err(LayoutChangeError::UnknownTrack(ew(5, 0)))
    );
}

#[test]
fn changes_and_commands_round_trip_through_json() {
    let mut client = straight_by_commands();
    client.command_must_apply(LayoutCommand::RemoveTracks(vec![ew(1, 0)]));
    for entry in client.editor.history() {
        let json = serde_json::to_string(&entry.command).unwrap();
        let back: LayoutCommand = serde_json::from_str(&json).unwrap();
        assert_eq!(back, entry.command);
        let json = serde_json::to_string(&entry.changes).unwrap();
        let back: Vec<LayoutChange> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, entry.changes);
    }
}

// ---- destinations and strategies -------------------------------------------

fn schedule(destinations: Vec<DestinationID>) -> Strategy {
    Strategy {
        // Named by `set_strategy`, for its id.
        name: String::new(),
        policy: StrategyPolicy::Schedule {
            destinations,
            dwell: Duration::from_secs(1),
        },
    }
}

/// A destination or strategy as the helpers below set it: one written
/// without a name is named for its id, as every one has a name of its own.
fn named<T: Named>(prefix: &str, id: u32, mut data: T) -> T {
    if data.name().is_empty() {
        data.set_name(format!("{prefix}{id}"));
    }
    data
}

fn d(id: u32, data: Destination) -> Destination {
    named("d", id, data)
}

fn s(id: u32, data: Strategy) -> Strategy {
    named("s", id, data)
}

fn set_destination(id: u32, data: Option<Destination>) -> LayoutCommand {
    LayoutCommand::SetDestination {
        destination: DestinationID(id),
        data: data.map(|data| d(id, data)),
    }
}

fn set_strategy(id: u32, data: Option<Strategy>) -> LayoutCommand {
    LayoutCommand::SetStrategy {
        strategy: StrategyID(id),
        data: data.map(|data| s(id, data)),
    }
}

fn set_train(id: u32, name: &str, strategy: Option<StrategyID>) -> LayoutCommand {
    LayoutCommand::SetTrain {
        train: TrainID(id),
        data: Some(TrainData {
            name: name.to_string(),
            strategy,
            ..TrainData::default()
        }),
    }
}

#[test]
fn a_destination_names_only_existing_blocks_and_may_name_none() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    let ghost = BlockID::new(ew(3, 0), ew(5, 0));
    assert_eq!(
        client.command(set_destination(1, Some(Destination::for_block(ghost)))),
        Err(LayoutCommandRejection::UnknownBlock(ghost))
    );
    let empty = Destination {
        name: "nowhere".to_string(),
        blocks: BTreeMap::new(),
    };
    assert_eq!(
        client.command(set_destination(1, None)),
        Err(LayoutCommandRejection::UnknownDestination(DestinationID(1)))
    );
    client.command_must_apply(set_destination(2, Some(empty.clone())));
    assert_eq!(client.layout().destinations[&DestinationID(2)], empty);
    client.command_must_apply(set_destination(1, Some(Destination::for_block(f.b))));
    assert_eq!(
        client.layout().destinations[&DestinationID(1)],
        d(1, Destination::for_block(f.b))
    );
}

#[test]
fn schedules_and_assignments_name_only_what_exists() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    assert_eq!(
        client.command(set_strategy(1, Some(schedule(vec![DestinationID(9)])))),
        Err(LayoutCommandRejection::UnknownDestination(DestinationID(9)))
    );
    assert_eq!(
        client.command(set_train(1, "red", Some(StrategyID(1)))),
        Err(LayoutCommandRejection::UnknownStrategy(StrategyID(1)))
    );
    assert_eq!(
        client.command(set_strategy(1, None)),
        Err(LayoutCommandRejection::UnknownStrategy(StrategyID(1)))
    );
    client.command_must_apply(set_destination(1, Some(Destination::for_block(f.b))));
    client.command_must_apply(set_strategy(1, Some(schedule(vec![DestinationID(1)]))));
    client.command_must_apply(set_train(1, "red", Some(StrategyID(1))));
    assert_eq!(
        client.layout().trains[&TrainID(1)].strategy,
        Some(StrategyID(1))
    );
}

#[test]
fn removing_a_block_takes_it_out_of_destinations_and_leaves_them() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    // Destination 1 names both blocks, destination 2 only b; the schedule
    // names both destinations.
    client.command_must_apply(set_destination(
        1,
        Some(Destination::for_blocks([f.a, f.b])),
    ));
    client.command_must_apply(set_destination(2, Some(Destination::for_block(f.b))));
    client.command_must_apply(set_strategy(
        1,
        Some(schedule(vec![
            DestinationID(1),
            DestinationID(2),
            DestinationID(1),
        ])),
    ));
    client.command_must_apply(set_train(1, "red", Some(StrategyID(1))));
    let before = client.layout().clone();

    let response = client.command_must_apply(LayoutCommand::RemoveBlock(f.b));
    // Destination 1 keeps a. Destination 2 stays and names no block, and
    // the schedule names it as before. The train keeps its strategy.
    assert_eq!(
        client.layout().destinations[&DestinationID(1)],
        d(1, Destination::for_block(f.a))
    );
    assert_eq!(
        client.layout().destinations[&DestinationID(2)],
        d(2, Destination::default())
    );
    assert_eq!(client.layout().strategies, before.strategies);
    assert_eq!(
        client.layout().trains[&TrainID(1)].strategy,
        Some(StrategyID(1))
    );
    assert_eq!(response.changes.len(), 3, "{:?}", response.changes);

    client.undo();
    assert_eq!(*client.layout(), before);
    client.redo();
    assert!(!client.layout().blocks.contains_key(&f.b));
}

#[test]
fn removing_a_destination_drops_it_from_every_schedule() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    client.command_must_apply(set_destination(1, Some(Destination::for_block(f.a))));
    client.command_must_apply(set_destination(2, Some(Destination::for_block(f.b))));
    client.command_must_apply(set_strategy(
        1,
        Some(schedule(vec![DestinationID(1), DestinationID(2)])),
    ));
    client.command_must_apply(set_strategy(2, Some(schedule(vec![DestinationID(2)]))));
    let before = client.layout().clone();

    client.command_must_apply(set_destination(2, None));
    assert_eq!(
        client.layout().strategies[&StrategyID(1)],
        s(1, schedule(vec![DestinationID(1)]))
    );
    assert_eq!(
        client.layout().strategies[&StrategyID(2)],
        s(2, schedule(vec![]))
    );

    client.undo();
    assert_eq!(*client.layout(), before);
}

#[test]
fn removing_a_strategy_unassigns_it_from_every_train() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    client.command_must_apply(set_destination(1, Some(Destination::for_block(f.b))));
    client.command_must_apply(set_strategy(1, Some(schedule(vec![DestinationID(1)]))));
    client.command_must_apply(set_train(1, "red", Some(StrategyID(1))));
    client.command_must_apply(set_train(2, "blue", Some(StrategyID(1))));
    let before = client.layout().clone();

    client.command_must_apply(set_strategy(1, None));
    assert!(client.layout().strategies.is_empty());
    assert!(
        client
            .layout()
            .trains
            .values()
            .all(|t| t.strategy.is_none())
    );

    client.undo();
    assert_eq!(*client.layout(), before);
}

#[test]
fn the_default_strategy_is_a_strategy_of_the_layout_or_none() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    let set = LayoutCommand::SetDefaultStrategy;
    assert_eq!(
        client.command(set(Some(StrategyID(1)))),
        Err(LayoutCommandRejection::UnknownStrategy(StrategyID(1)))
    );
    client.command_must_apply(set_destination(1, Some(Destination::for_block(f.b))));
    client.command_must_apply(set_strategy(1, Some(schedule(vec![DestinationID(1)]))));

    client.command_must_apply(set(Some(StrategyID(1))));
    assert_eq!(client.layout().default_strategy, Some(StrategyID(1)));
    // Setting it to what it is changes nothing.
    assert!(
        client
            .command_must_apply(set(Some(StrategyID(1))))
            .changes
            .is_empty()
    );

    client.command_must_apply(set(None));
    assert_eq!(client.layout().default_strategy, None);
    client.undo();
    assert_eq!(client.layout().default_strategy, Some(StrategyID(1)));
    client.undo();
    assert_eq!(client.layout().default_strategy, None);
    client.redo();
    assert_eq!(client.layout().default_strategy, Some(StrategyID(1)));
}

#[test]
fn removing_a_strategy_unassigns_it_as_the_default() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    client.command_must_apply(set_destination(1, Some(Destination::for_block(f.b))));
    client.command_must_apply(set_strategy(1, Some(schedule(vec![DestinationID(1)]))));
    client.command_must_apply(set_strategy(2, Some(schedule(vec![DestinationID(1)]))));
    client.command_must_apply(LayoutCommand::SetDefaultStrategy(Some(StrategyID(1))));
    let before = client.layout().clone();

    // Another strategy going leaves the default alone.
    client.command_must_apply(set_strategy(2, None));
    assert_eq!(client.layout().default_strategy, Some(StrategyID(1)));
    client.undo();

    client.command_must_apply(set_strategy(1, None));
    assert_eq!(client.layout().default_strategy, None);
    client.layout().validate().unwrap();

    client.undo();
    assert_eq!(*client.layout(), before);
}

#[test]
fn a_random_strategy_names_only_what_exists_and_loses_what_goes() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    let random = |destinations| Strategy {
        name: "r".to_string(),
        policy: StrategyPolicy::Random {
            destinations,
            dwell: Duration::from_secs(1),
            seed: 1,
        },
    };
    assert_eq!(
        client.command(set_strategy(1, Some(random(vec![DestinationID(9)])))),
        Err(LayoutCommandRejection::UnknownDestination(DestinationID(9)))
    );
    client.command_must_apply(set_destination(1, Some(Destination::for_block(f.b))));
    client.command_must_apply(set_strategy(1, Some(random(vec![DestinationID(1)]))));

    client.command_must_apply(set_destination(1, None));
    assert_eq!(
        client.layout().strategies[&StrategyID(1)],
        s(1, random(vec![]))
    );
    client.layout().validate().unwrap();
}

// ---- switches ------------------------------------------------------------

#[test]
fn a_track_end_is_a_switch_exactly_while_it_has_several_connections() {
    let mut client = EditClient::new(Layout::default());
    let diverging = track(1, 0, Orientation::NW);
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0), ew(1, 0)]));
    assert!(client.layout().switches.is_empty());

    // A second connection at the east end of (0,0) makes that end a switch.
    let switch = SwitchID(east(0));
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0), diverging]));
    assert_eq!(
        client.layout().switches.keys().collect::<Vec<_>>(),
        [&switch]
    );
    assert_eq!(client.layout().branches(switch).len(), 2);

    // Undo and redo carry the switch with the connection.
    client.undo();
    assert!(client.layout().switches.is_empty());
    client.redo();
    assert!(client.layout().switches.contains_key(&switch));

    // A third branch changes nothing about the entry; losing branches down
    // to one takes it away.
    client.command_must_apply(LayoutCommand::AddTracks(vec![
        ew(0, 0),
        track(1, 0, Orientation::SW),
    ]));
    assert_eq!(client.layout().switches.len(), 1);
    client.command_must_apply(LayoutCommand::RemoveTracks(vec![diverging]));
    assert!(client.layout().switches.contains_key(&switch));
    client.command_must_apply(LayoutCommand::RemoveConnection(
        ew(0, 0).get_connection_to(ew(1, 0)).unwrap(),
    ));
    assert!(client.layout().switches.is_empty());
}

#[test]
fn a_block_shares_no_track_with_another() {
    let mut client = straight_by_commands();
    let a = BlockID::new(ew(0, 0), ew(2, 0));
    // Block `a` is tracks 0..=2: a section that touches it is refused,
    // whichever way it runs, and so is moving `b` onto it.
    for section in [
        (2..=4).map(east).collect::<Vec<_>>(),
        (1..=4).rev().map(|x| east(x).opposite()).collect(),
        vec![east(1), east(2)],
    ] {
        assert_eq!(
            client.command(LayoutCommand::AddBlock(block_data("c", section))),
            Err(LayoutCommandRejection::SectionOverlapsBlock(a))
        );
    }
    // Beside it is fine, and a block may be set to its own section.
    client.command_must_apply(LayoutCommand::AddBlock(block_data(
        "c",
        (3..=5).map(east).collect(),
    )));
    client.command_must_apply(LayoutCommand::SetBlock {
        block: a,
        data: block_data("renamed", (0..=2).map(east).collect()),
    });
}

#[test]
fn a_block_section_crosses_no_switch() {
    let mut client = straight_by_commands();
    let a = BlockID::new(ew(0, 0), ew(2, 0));
    let switch = SwitchID(east(4));
    let diverging = track(5, 0, Orientation::NW);

    // A branch off the open line between the blocks makes a switch there,
    // and a section across it is refused.
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(4, 0), diverging]));
    assert!(client.layout().switches.contains_key(&switch));
    assert_eq!(
        client.command(LayoutCommand::AddBlock(block_data(
            "c",
            (3..=5).map(east).collect()
        ))),
        Err(LayoutCommandRejection::SwitchInSection(switch))
    );
    // Up to the switch, with every branch outside the section, is fine.
    client.command_must_apply(LayoutCommand::AddBlock(block_data(
        "c",
        (3..=4).map(east).collect(),
    )));

    // A branch off the middle of a block would put a switch inside its
    // section. Asked for by itself the connection is refused; a run of
    // tracks lays what it can and leaves that connection out. The block
    // stays either way.
    let branch = track(2, 0, Orientation::NW);
    let onward = track(2, 1, Orientation::SE);
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(1, 0), branch, onward]));
    let inside = ew(1, 0).get_connection_to(branch).unwrap();
    assert!(client.layout().tracks.contains(&branch));
    assert!(!client.layout().connections.contains(&inside));
    let beyond = branch.get_connection_to(onward).unwrap();
    assert!(client.layout().connections.contains(&beyond));
    assert_eq!(
        client.command(LayoutCommand::AddConnection(inside)),
        Err(LayoutCommandRejection::SwitchInBlock {
            switch: SwitchID(east(1)),
            block: a
        })
    );
    assert!(client.layout().blocks.contains_key(&a));
    assert!(!client.layout().switches.contains_key(&SwitchID(east(1))));
    // A branch off a block's outer end leaves it alone.
    client.command_must_apply(LayoutCommand::AddTracks(vec![
        ew(2, 0),
        track(3, 0, Orientation::NW),
    ]));
    assert!(client.layout().blocks.contains_key(&a));
}

#[test]
fn a_block_has_a_track_for_each_of_its_two_endpoint_markers() {
    let mut client = straight_by_commands();
    assert_eq!(
        client.command(LayoutCommand::AddBlock(block_data("c", vec![east(4)]))),
        Err(LayoutCommandRejection::SectionTooShort)
    );
    client.command_must_apply(LayoutCommand::AddBlock(block_data(
        "c",
        vec![east(4), east(5)],
    )));
}

#[test]
fn a_block_is_stored_the_same_whichever_way_round_its_section_is_given() {
    let slow = DirectedBlockConfig {
        passthrough_speed: TrainSpeed::Slow,
    };
    // Eastbound slow, westbound as it comes.
    let eastbound = BlockData {
        aligned: slow.clone(),
        ..block_data("c", (4..=5).map(east).collect())
    };
    // The same block given westbound: the section the other way round, and
    // with it the configurations.
    let westbound = BlockData {
        section: eastbound.directed_section(BlockDirection::Against),
        aligned: DirectedBlockConfig::default(),
        against: slow,
        ..eastbound.clone()
    };
    let id = BlockID::new(ew(4, 0), ew(5, 0));

    let mut client = straight_by_commands();
    client.command_must_apply(LayoutCommand::AddBlock(westbound.clone()));
    assert_eq!(client.layout().blocks[&id], eastbound);
    client.command_must_apply(LayoutCommand::SetBlock {
        block: id,
        data: westbound,
    });
    assert_eq!(client.layout().blocks[&id], eastbound);

    // A layout that holds the section the other way round is not valid.
    let mut reversed = client.layout().clone();
    reversed.blocks.get_mut(&id).unwrap().section =
        eastbound.directed_section(BlockDirection::Against);
    assert!(matches!(
        reversed.validate(),
        Err(brickrail_core::layout::InvalidLayout::BlockSectionReversed(block)) if block == id
    ));
}

// ---- home blocks ---------------------------------------------------------

fn set_home(id: u32, home: Option<DirectedBlockID>) -> LayoutCommand {
    LayoutCommand::SetTrain {
        train: TrainID(id),
        data: Some(TrainData {
            name: format!("train {id}"),
            home,
            ..TrainData::default()
        }),
    }
}

#[test]
fn a_home_block_exists_and_is_no_other_trains_home() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    let home_a = aligned(f.a);
    let ghost = BlockID::new(ew(3, 0), ew(5, 0));
    assert_eq!(
        client.command(set_home(1, Some(aligned(ghost)))),
        Err(LayoutCommandRejection::UnknownBlock(ghost))
    );
    client.command_must_apply(set_home(1, Some(home_a)));
    assert_eq!(client.layout().trains[&TrainID(1)].home, Some(home_a));

    // The block is taken whatever the travel direction.
    let other_way = against(f.a);
    assert_eq!(
        client.command(set_home(2, Some(other_way))),
        Err(LayoutCommandRejection::HomeBlockTaken {
            block: f.a,
            taken_by: TrainID(1)
        })
    );
    // A train may turn round in its own home, and move to a free block.
    client.command_must_apply(set_home(1, Some(other_way)));
    client.command_must_apply(set_home(2, Some(aligned(f.b))));
    client.command_must_apply(set_home(1, None));
    client.command_must_apply(set_home(2, Some(home_a)));
}

#[test]
fn removing_a_block_clears_it_as_a_trains_home() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    let home = aligned(f.a);
    client.command_must_apply(set_home(1, Some(home)));

    // Removing a track of the block removes the block, and the home with it.
    client.command_must_apply(LayoutCommand::RemoveTracks(vec![ew(1, 0)]));
    assert!(!client.layout().blocks.contains_key(&f.a));
    assert_eq!(client.layout().trains[&TrainID(1)].home, None);
    assert!(client.layout().trains.contains_key(&TrainID(1)));

    client.undo();
    assert_eq!(client.layout().trains[&TrainID(1)].home, Some(home));
    assert!(client.layout().blocks.contains_key(&f.a));
}

#[test]
fn a_home_is_in_no_block_that_is_passthrough_only_for_its_heading() {
    let f = straight_two_blocks();
    let mut client = straight_by_commands();
    let mut data = client.layout().blocks[&f.a].clone();
    data.passthrough_only.insert(BlockDirection::Aligned);
    client.command_must_apply(LayoutCommand::SetBlock {
        block: f.a,
        data: data.clone(),
    });

    assert_eq!(
        client.command(set_home(1, Some(aligned(f.a)))),
        Err(LayoutCommandRejection::HomeBlockIsPassthroughOnly(aligned(
            f.a
        )))
    );
    client.command_must_apply(set_home(1, Some(against(f.a))));

    // Flagging the home's own heading takes the home with it.
    data.passthrough_only.insert(BlockDirection::Against);
    let response = client.command_must_apply(LayoutCommand::SetBlock { block: f.a, data });
    assert_eq!(response.changes.len(), 2);
    assert_eq!(client.layout().trains[&TrainID(1)].home, None);

    client.undo();
    assert_eq!(client.layout().trains[&TrainID(1)].home, Some(against(f.a)));
    assert!(
        !client.layout().blocks[&f.a]
            .passthrough_only
            .contains(&BlockDirection::Against)
    );
}

#[test]
fn a_layout_with_a_home_in_a_passthrough_only_block_is_invalid() {
    let mut f = straight_two_blocks();
    brickrail_core::testing::home(&mut f.layout, f.train, aligned(f.a));
    assert_eq!(f.layout.validate(), Ok(()));
    f.layout
        .blocks
        .get_mut(&f.a)
        .unwrap()
        .passthrough_only
        .insert(BlockDirection::Aligned);
    assert_eq!(
        f.layout.validate(),
        Err(brickrail_core::layout::InvalidLayout::HomeBlockIsPassthroughOnly(f.train, f.a))
    );
}

#[test]
fn a_block_given_the_other_way_round_keeps_its_passthrough_only_headings() {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(
        (0..10).map(|x| ew(x, 0)).collect(),
    ));
    // Given westbound and flagged for the heading along it: west.
    let mut westbound = block_data(
        "c",
        (4..=5)
            .rev()
            .map(|x| toward(ew(x, 0), Cardinal::W))
            .collect(),
    );
    westbound.passthrough_only.insert(BlockDirection::Aligned);
    client.command_must_apply(LayoutCommand::AddBlock(westbound));
    // Stored eastbound, where west is the heading against it.
    let stored = &client.layout().blocks[&BlockID::new(ew(4, 0), ew(5, 0))];
    assert_eq!(stored.section, (4..=5).map(east).collect::<Vec<_>>());
    assert!(stored.passthrough_only.contains(&BlockDirection::Against));
    assert!(!stored.passthrough_only.contains(&BlockDirection::Aligned));
}

// ---- hubs, bindings, pulse motors and switch entries -----------------------

const HUB_1: HubID = HubID(1);
const HUB_2: HubID = HubID(2);

fn set_hub(hub: HubID, name: &str) -> LayoutCommand {
    LayoutCommand::SetHub {
        hub,
        data: Some(HubData {
            name: name.to_string(),
        }),
    }
}

fn bound_to(hub: HubID, port: Port) -> Option<Binding> {
    Some(Binding { hub, port })
}

fn set_pulse_motor(id: u32, binding: Option<Binding>) -> LayoutCommand {
    LayoutCommand::SetPulseMotor {
        pulse_motor: PulseMotorID(id),
        data: Some(PulseMotorData {
            name: format!("pulse motor {id}"),
            binding,
            inverted: false,
            pulse_length: Duration::from_millis(300),
            pulse_strength: 80,
        }),
    }
}

fn set_train_hardware(
    id: u32,
    motor_bindings: &[Option<Binding>],
    sensor_binding: Option<Binding>,
) -> LayoutCommand {
    let motors = motor_bindings
        .iter()
        .map(|&binding| TrainMotor {
            binding,
            inverted: false,
        })
        .collect();
    LayoutCommand::SetTrain {
        train: TrainID(id),
        data: Some(TrainData {
            name: format!("train {id}"),
            hardware: TrainHardware {
                motors,
                sensor_binding,
                ..TrainHardware::default()
            },
            ..TrainData::default()
        }),
    }
}

fn two_hubs() -> EditClient {
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(set_hub(HUB_1, "hub one"));
    client.command_must_apply(set_hub(HUB_2, "hub two"));
    client
}

#[test]
fn a_hub_is_added_renamed_and_removed() {
    let mut client = two_hubs();
    client.command_must_apply(set_hub(HUB_1, "renamed"));
    assert_eq!(client.layout().hubs[&HUB_1].name, "renamed");
    assert_eq!(
        client.command(set_hub(HUB_1, "hub two")),
        Err(LayoutCommandRejection::NameTaken("hub two".to_string()))
    );
    let remove = |hub| LayoutCommand::SetHub { hub, data: None };
    client.command_must_apply(remove(HUB_1));
    assert!(!client.layout().hubs.contains_key(&HUB_1));
    assert_eq!(
        client.command(remove(HUB_1)),
        Err(LayoutCommandRejection::UnknownHub(HUB_1))
    );
}

#[test]
fn a_part_is_bound_only_to_a_hub_the_layout_has() {
    let mut client = two_hubs();
    client.command_must_apply(set_pulse_motor(1, bound_to(HUB_1, Port::A)));
    assert_eq!(
        client.command(set_pulse_motor(2, bound_to(HubID(9), Port::A))),
        Err(LayoutCommandRejection::UnknownHub(HubID(9)))
    );
    assert_eq!(
        client.command(set_train_hardware(1, &[bound_to(HubID(9), Port::A)], None)),
        Err(LayoutCommandRejection::UnknownHub(HubID(9)))
    );
}

#[test]
fn a_port_takes_one_part() {
    let mut client = two_hubs();
    client.command_must_apply(set_pulse_motor(1, bound_to(HUB_1, Port::A)));
    let taken = Binding {
        hub: HUB_1,
        port: Port::A,
    };
    assert_eq!(
        client.command(set_pulse_motor(2, Some(taken))),
        Err(LayoutCommandRejection::PortTaken(taken))
    );
    assert_eq!(
        client.command(set_train_hardware(1, &[Some(taken)], None)),
        Err(LayoutCommandRejection::PortTaken(taken))
    );
    // Two parts of one train are two parts.
    assert_eq!(
        client.command(set_train_hardware(
            1,
            &[bound_to(HUB_2, Port::A)],
            bound_to(HUB_2, Port::A)
        )),
        Err(LayoutCommandRejection::PortTaken(Binding {
            hub: HUB_2,
            port: Port::A
        }))
    );
    // The same port of another hub is free, and so is the port once the part
    // on it has moved away, in one batch.
    client.command_must_apply(set_pulse_motor(2, bound_to(HUB_2, Port::A)));
    client.command_must_apply(LayoutCommand::Batch(vec![
        set_pulse_motor(1, bound_to(HUB_1, Port::B)),
        set_pulse_motor(2, Some(taken)),
    ]));
}

#[test]
fn the_hub_of_a_trains_sensor_carries_that_trains_parts_only() {
    let mut client = two_hubs();
    client.command_must_apply(set_train_hardware(
        1,
        &[bound_to(HUB_1, Port::A)],
        bound_to(HUB_1, Port::B),
    ));
    let pilot_hub_of_train_1 = Err(LayoutCommandRejection::PilotHubOfTrain {
        hub: HUB_1,
        train: TrainID(1),
    });
    assert_eq!(
        client.command(set_pulse_motor(1, bound_to(HUB_1, Port::C))),
        pilot_hub_of_train_1
    );
    assert_eq!(
        client.command(set_train_hardware(2, &[bound_to(HUB_1, Port::C)], None)),
        pilot_hub_of_train_1
    );
    assert_eq!(
        client.command(set_train_hardware(2, &[], bound_to(HUB_1, Port::C))),
        pilot_hub_of_train_1
    );
    // A hub that carries another train's motor cannot take a sensor either.
    client.command_must_apply(set_train_hardware(2, &[bound_to(HUB_2, Port::A)], None));
    assert_eq!(
        client.command(set_train_hardware(
            1,
            &[bound_to(HUB_1, Port::A)],
            bound_to(HUB_2, Port::B)
        )),
        Err(LayoutCommandRejection::PilotHubOfTrain {
            hub: HUB_2,
            train: TrainID(1),
        })
    );
    // A train's own second motor may sit on a hub of its own.
    client.command_must_apply(LayoutCommand::Batch(vec![
        set_train_hardware(2, &[], None),
        set_train_hardware(
            1,
            &[bound_to(HUB_1, Port::A), bound_to(HUB_2, Port::A)],
            bound_to(HUB_1, Port::B),
        ),
    ]));
}

#[test]
fn removing_a_hub_unbinds_its_parts_and_keeps_them() {
    let mut client = two_hubs();
    client.command_must_apply(set_train_hardware(
        1,
        &[bound_to(HUB_1, Port::A), bound_to(HUB_2, Port::A)],
        bound_to(HUB_1, Port::B),
    ));
    client.command_must_apply(set_pulse_motor(1, bound_to(HUB_2, Port::B)));
    client.command_must_apply(set_pulse_motor(2, bound_to(HUB_2, Port::C)));

    client.command_must_apply(LayoutCommand::SetHub {
        hub: HUB_2,
        data: None,
    });
    let hardware = &client.layout().trains[&TrainID(1)].hardware;
    assert_eq!(hardware.motors.len(), 2);
    assert_eq!(hardware.motors[0].binding, bound_to(HUB_1, Port::A));
    assert_eq!(hardware.motors[1].binding, None);
    assert_eq!(hardware.sensor_binding, bound_to(HUB_1, Port::B));
    for pulse_motor in client.layout().pulse_motors.values() {
        assert_eq!(pulse_motor.binding, None);
    }

    client.undo();
    assert_eq!(
        client.layout().pulse_motors[&PulseMotorID(2)].binding,
        bound_to(HUB_2, Port::C)
    );
}

/// A track end with two branches, straight on and to the right, and the
/// track that would give it a third, to the left.
struct SwitchFixture {
    client: EditClient,
    switch: SwitchID,
    straight: TrackConnectionID,
    right: TrackConnectionID,
    left_track: TrackID,
    left: TrackConnectionID,
}

fn switch_with_two_branches() -> SwitchFixture {
    let stem = ew(1, 0);
    let right_track = track(2, 0, Orientation::SW);
    let left_track = track(2, 0, Orientation::NW);
    let mut client = EditClient::new(Layout::default());
    client.command_must_apply(LayoutCommand::AddTracks(vec![ew(0, 0), stem, ew(2, 0)]));
    client.command_must_apply(LayoutCommand::AddTracks(vec![stem, right_track]));
    client.command_must_apply(set_pulse_motor(1, None));
    client.command_must_apply(set_pulse_motor(2, None));
    SwitchFixture {
        client,
        switch: SwitchID(toward(stem, Cardinal::E)),
        straight: stem.get_connection_to(ew(2, 0)).unwrap(),
        right: stem.get_connection_to(right_track).unwrap(),
        left_track,
        left: stem.get_connection_to(left_track).unwrap(),
    }
}

fn mapping(branch: TrackConnectionID, slot_states: &[PulseState]) -> BranchMapping {
    BranchMapping {
        branch,
        slot_states: slot_states.to_vec(),
    }
}

/// An entry with a slot for each of `pulse_motors`, empty for a `None`.
fn switch_data(pulse_motors: &[Option<u32>], branch_mappings: Vec<BranchMapping>) -> SwitchData {
    SwitchData {
        pulse_motor_slots: pulse_motors.iter().map(|id| id.map(PulseMotorID)).collect(),
        branch_mappings,
    }
}

#[test]
fn a_switch_entry_lists_pulse_motors_and_maps_branches_to_their_states() {
    let mut f = switch_with_two_branches();
    assert_eq!(f.client.layout().switches[&f.switch], SwitchData::default());
    let set = |data| LayoutCommand::SetSwitch {
        switch: f.switch,
        data,
    };
    // Mappings are stored by branch, whichever way round they are given.
    let (first, second) = (f.straight.min(f.right), f.straight.max(f.right));
    f.client.command_must_apply(set(switch_data(
        &[Some(1)],
        vec![
            mapping(second, &[PulseState::B]),
            mapping(first, &[PulseState::A]),
        ],
    )));
    let stored = &f.client.layout().switches[&f.switch];
    assert_eq!(stored.branch_mappings[0].branch, first);
    assert_eq!(stored.branch_mappings[1].branch, second);

    // An entry may fall short: a slot and no mapping, or one branch, or a
    // slot that is empty, with its states all the same.
    f.client.command_must_apply(set(switch_data(
        &[None, Some(1), None],
        vec![
            mapping(first, &[PulseState::A, PulseState::A, PulseState::B]),
            mapping(second, &[PulseState::B, PulseState::A, PulseState::A]),
        ],
    )));
    f.client
        .command_must_apply(set(switch_data(&[Some(1)], vec![])));
    f.client.command_must_apply(set(switch_data(
        &[Some(1)],
        vec![mapping(f.right, &[PulseState::A])],
    )));
}

#[test]
fn a_switch_entry_that_does_not_fit_its_switch_is_rejected() {
    let mut f = switch_with_two_branches();
    let switch = f.switch;
    let mut rejection = |data| {
        f.client
            .command(LayoutCommand::SetSwitch { switch, data })
            .unwrap_err()
    };
    assert_eq!(
        rejection(switch_data(&[Some(7)], vec![])),
        LayoutCommandRejection::UnknownPulseMotor(PulseMotorID(7))
    );
    assert_eq!(
        rejection(switch_data(
            &[Some(1)],
            vec![mapping(f.left, &[PulseState::A])]
        )),
        LayoutCommandRejection::NotABranch {
            switch,
            connection: f.left
        }
    );
    assert_eq!(
        rejection(switch_data(
            &[Some(1)],
            vec![
                mapping(f.right, &[PulseState::A]),
                mapping(f.right, &[PulseState::B]),
            ]
        )),
        LayoutCommandRejection::BranchMappedTwice {
            switch,
            branch: f.right
        }
    );
    for states in [&[][..], &[PulseState::A, PulseState::A]] {
        assert_eq!(
            rejection(switch_data(&[Some(1)], vec![mapping(f.right, states)])),
            LayoutCommandRejection::BranchMappingNotForEverySlot {
                switch,
                branch: f.right
            }
        );
    }
    assert_eq!(
        rejection(switch_data(&[], vec![mapping(f.right, &[])])),
        LayoutCommandRejection::BranchMappedWithoutSlots {
            switch,
            branch: f.right
        }
    );
    assert_eq!(
        rejection(switch_data(&[Some(1), Some(1)], vec![])),
        LayoutCommandRejection::PulseMotorInTwoSlots {
            switch,
            pulse_motor: PulseMotorID(1)
        }
    );
    assert_eq!(
        rejection(switch_data(
            &[Some(1)],
            vec![
                mapping(f.straight, &[PulseState::A]),
                mapping(f.right, &[PulseState::A]),
            ]
        )),
        LayoutCommandRejection::BranchesMappedAlike {
            switch,
            branches: [f.straight.min(f.right), f.straight.max(f.right)]
        }
    );
    let no_switch = SwitchID(toward(ew(0, 0), Cardinal::W));
    assert_eq!(
        f.client.command(LayoutCommand::SetSwitch {
            switch: no_switch,
            data: SwitchData::default()
        }),
        Err(LayoutCommandRejection::UnknownSwitch(no_switch))
    );
}

#[test]
fn a_switch_entry_stays_as_branches_come_and_go() {
    let mut f = switch_with_two_branches();
    let two_way = switch_data(
        &[Some(1)],
        vec![
            mapping(f.straight, &[PulseState::A]),
            mapping(f.right, &[PulseState::B]),
        ],
    )
    .with_mappings_in_branch_order();
    f.client.command_must_apply(LayoutCommand::SetSwitch {
        switch: f.switch,
        data: two_way.clone(),
    });

    // A third branch leaves the entry short of its switch.
    f.client
        .command_must_apply(LayoutCommand::AddTracks(vec![ew(1, 0), f.left_track]));
    assert_eq!(f.client.layout().branches(f.switch).len(), 3);
    assert_eq!(f.client.layout().switches[&f.switch], two_way);

    // A branch that goes takes its mapping with it.
    f.client
        .command_must_apply(LayoutCommand::RemoveConnection(f.right));
    assert_eq!(
        f.client.layout().switches[&f.switch],
        switch_data(&[Some(1)], vec![mapping(f.straight, &[PulseState::A])])
    );

    // With its last but one branch the switch goes, and its entry with it;
    // undoing brings both back.
    f.client
        .command_must_apply(LayoutCommand::RemoveTracks(vec![f.left_track]));
    assert!(!f.client.layout().switches.contains_key(&f.switch));
    assert!(
        f.client
            .layout()
            .pulse_motors
            .contains_key(&PulseMotorID(1))
    );
    f.client.undo();
    assert_eq!(
        f.client.layout().switches[&f.switch].pulse_motor_slots,
        two_way.pulse_motor_slots
    );
}

#[test]
fn removing_a_pulse_motor_empties_its_slot_in_every_switch_entry() {
    let mut f = switch_with_two_branches();
    f.client
        .command_must_apply(LayoutCommand::AddTracks(vec![ew(1, 0), f.left_track]));
    use PulseState::{A, B};
    f.client.command_must_apply(LayoutCommand::SetSwitch {
        switch: f.switch,
        data: switch_data(
            &[Some(1), Some(2)],
            vec![
                mapping(f.left, &[A, A]),
                mapping(f.straight, &[B, A]),
                mapping(f.right, &[B, B]),
            ],
        ),
    });

    // The slot of a pulse motor that goes is empty, and the mappings stay
    // as they are for the pulse motor that takes its place.
    let mappings = f.client.layout().switches[&f.switch]
        .branch_mappings
        .clone();
    f.client.command_must_apply(LayoutCommand::SetPulseMotor {
        pulse_motor: PulseMotorID(2),
        data: None,
    });
    assert_eq!(
        f.client.layout().switches[&f.switch],
        switch_data(&[Some(1), None], mappings.clone())
    );

    f.client.command_must_apply(LayoutCommand::SetPulseMotor {
        pulse_motor: PulseMotorID(1),
        data: None,
    });
    assert_eq!(
        f.client.layout().switches[&f.switch],
        switch_data(&[None, None], mappings)
    );
    assert_eq!(
        f.client.command(LayoutCommand::SetPulseMotor {
            pulse_motor: PulseMotorID(1),
            data: None,
        }),
        Err(LayoutCommandRejection::UnknownPulseMotor(PulseMotorID(1)))
    );
}

#[test]
fn a_moved_switch_keeps_its_entry() {
    let mut f = switch_with_two_branches();
    let data = switch_data(
        &[Some(1)],
        vec![
            mapping(f.straight, &[PulseState::A]),
            mapping(f.right, &[PulseState::B]),
        ],
    );
    f.client.command_must_apply(LayoutCommand::SetSwitch {
        switch: f.switch,
        data,
    });
    let tracks = f.client.layout().tracks.iter().copied().collect();
    f.client.command_must_apply(LayoutCommand::MoveTracks {
        tracks,
        dx: 0,
        dy: 3,
    });
    let moved_stem = ew(1, 3);
    let moved = &f.client.layout().switches[&SwitchID(toward(moved_stem, Cardinal::E))];
    let straight = moved_stem.get_connection_to(ew(2, 3)).unwrap();
    let right = moved_stem
        .get_connection_to(track(2, 3, Orientation::SW))
        .unwrap();
    assert_eq!(
        *moved,
        switch_data(
            &[Some(1)],
            vec![
                mapping(straight, &[PulseState::A]),
                mapping(right, &[PulseState::B]),
            ]
        )
        .with_mappings_in_branch_order()
    );
}

#[test]
fn the_prohibited_directions_of_a_track_are_set_and_cleared() {
    let mut client = straight_by_commands();
    let track = ew(5, 0);
    let (first, last) = (
        DirectedTrackID::new(track, TrackDirection::First),
        DirectedTrackID::new(track, TrackDirection::Last),
    );
    let set = |directions: &[TrackDirection]| LayoutCommand::SetProhibitedDirections {
        track,
        directions: directions.to_vec(),
    };

    client.command_must_apply(set(&[TrackDirection::First]));
    assert!(client.layout().prohibited_directions.contains(&first));
    assert!(!client.layout().prohibited_directions.contains(&last));

    // The command names every prohibited direction: the one it leaves out
    // is allowed again.
    let response = client.command_must_apply(set(&[TrackDirection::Last]));
    assert_eq!(
        response.changes,
        vec![
            LayoutChange::AllowDirection(first),
            LayoutChange::ProhibitDirection(last)
        ]
    );
    client.command_must_apply(set(&[TrackDirection::First, TrackDirection::Last]));
    assert_eq!(client.layout().prohibited_directions.len(), 2);
    client.undo();
    assert!(!client.layout().prohibited_directions.contains(&first));
    assert!(client.layout().prohibited_directions.contains(&last));

    client.command_must_apply(set(&[]));
    assert!(client.layout().prohibited_directions.is_empty());
    assert!(client.command_must_apply(set(&[])).changes.is_empty());

    assert_eq!(
        client.command(LayoutCommand::SetProhibitedDirections {
            track: ew(50, 0),
            directions: vec![TrackDirection::First],
        }),
        Err(LayoutCommandRejection::UnknownTrack(ew(50, 0)))
    );
}

#[test]
fn prohibited_directions_go_with_a_removed_track_and_move_with_a_moved_one() {
    let mut client = straight_by_commands();
    for x in [4, 5] {
        client.command_must_apply(LayoutCommand::SetProhibitedDirections {
            track: ew(x, 0),
            directions: vec![east(x).direction],
        });
    }

    client.command_must_apply(LayoutCommand::RemoveTracks(vec![ew(4, 0)]));
    assert_eq!(
        client.layout().prohibited_directions,
        [east(5)].into_iter().collect()
    );

    client.command_must_apply(LayoutCommand::MoveTracks {
        tracks: vec![ew(5, 0)],
        dx: 0,
        dy: 3,
    });
    assert_eq!(
        client.layout().prohibited_directions,
        [toward(ew(5, 3), Cardinal::E)].into_iter().collect()
    );
    client.undo();
    assert_eq!(
        client.layout().prohibited_directions,
        [east(5)].into_iter().collect()
    );
}
