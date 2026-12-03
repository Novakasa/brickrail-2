//! Leg construction and the leg graph on the hand-built fixtures.

use brickrail_core::leg_graph::LegGraph;
use brickrail_core::primitives::*;
use brickrail_core::route::MarkerRole;
use brickrail_core::testing::*;

fn logical(block: BlockID, direction: BlockDirection, facing: Facing) -> LogicalBlockID {
    LogicalBlockID {
        block,
        direction,
        facing,
    }
}

#[test]
fn straight_line_leg_has_three_roled_markers_with_real_distances() {
    let f = straight_two_blocks();
    let graph = LegGraph::build(&f.layout);

    let from_a = graph.outgoing(aligned_forward(f.a));
    let traversals: Vec<_> = from_a
        .iter()
        .map(|&i| graph.leg(i))
        .filter(|leg| !leg.is_reversal())
        .collect();
    assert_eq!(traversals.len(), 1);
    let leg = traversals[0];

    assert_eq!(leg.target_logical_block_id(), aligned_forward(f.b));
    assert_eq!(
        leg.travel,
        (3..=6)
            .map(|x| toward(ew(x, 0), Cardinal::E))
            .collect::<Vec<_>>()
    );
    let roles: Vec<_> = leg.markers.iter().map(|m| (m.track, m.role)).collect();
    assert_eq!(
        roles,
        vec![
            (ew(2, 0), Some(MarkerRole::Exiting)),
            (ew(7, 0), Some(MarkerRole::Entering)),
            (ew(9, 0), Some(MarkerRole::Entered)),
        ]
    );
    let positions: Vec<f32> = leg.markers.iter().map(|m| m.position).collect();
    assert_eq!(positions, vec![0.0, 5.0, 7.0]);
    assert_eq!(leg.cost, 8);
    assert_eq!(leg.footprint().len(), 10);
}

#[test]
fn passthrough_speed_is_baked_into_marker_speeds() {
    let mut f = straight_two_blocks();
    f.layout
        .blocks
        .get_mut(&f.a)
        .unwrap()
        .aligned
        .passthrough_speed = Some(TrainSpeed::Fast);
    f.layout
        .blocks
        .get_mut(&f.b)
        .unwrap()
        .aligned
        .passthrough_speed = Some(TrainSpeed::Slow);
    let graph = LegGraph::build(&f.layout);
    let leg = graph
        .outgoing(aligned_forward(f.a))
        .iter()
        .map(|&i| graph.leg(i))
        .find(|leg| !leg.is_reversal())
        .unwrap();
    let speeds: Vec<_> = leg.markers.iter().map(|m| m.speed).collect();
    assert_eq!(
        speeds,
        vec![TrainSpeed::Fast, TrainSpeed::Slow, TrainSpeed::Slow]
    );
}

#[test]
fn every_logical_block_has_exactly_one_reversal_leg() {
    let f = straight_two_blocks();
    let graph = LegGraph::build(&f.layout);
    assert_eq!(graph.nodes().count(), 8);
    for node in graph.nodes() {
        let reversals: Vec<_> = graph
            .outgoing(node)
            .iter()
            .map(|&i| graph.leg(i))
            .filter(|leg| leg.is_reversal())
            .collect();
        assert_eq!(reversals.len(), 1, "{node:?}");
        let leg = reversals[0];
        let target = leg.target_logical_block_id();
        assert_eq!(target.block, node.block);
        assert_eq!(target.direction, node.direction.opposite());
        assert_eq!(target.facing, node.facing.opposite());
        // The same marker twice at the same position: arrived over, then seen
        // again on the way out in reverse.
        assert_eq!(leg.markers.len(), 2);
        assert_eq!(leg.markers[0].track, leg.markers[1].track);
        assert_eq!(leg.markers[0].position, 0.0);
        assert_eq!(leg.markers[1].position, 0.0);
        assert_eq!(leg.markers[0].role, Some(MarkerRole::Entering));
        assert_eq!(leg.markers[1].role, Some(MarkerRole::Entered));
    }
}

#[test]
fn straight_line_has_four_traversals_and_eight_reversals() {
    let f = straight_two_blocks();
    let graph = LegGraph::build(&f.layout);
    let traversals = graph.legs().filter(|(_, leg)| !leg.is_reversal()).count();
    let reversals = graph.legs().filter(|(_, leg)| leg.is_reversal()).count();
    assert_eq!((traversals, reversals), (4, 8));

    // Backward-facing travel enters at the near end, so the leg to b ends on
    // b's first track.
    let backward = logical(f.a, BlockDirection::Aligned, Facing::Backward);
    let leg = graph
        .outgoing(backward)
        .iter()
        .map(|&i| graph.leg(i))
        .find(|leg| !leg.is_reversal())
        .unwrap();
    assert_eq!(
        leg.target_logical_block_id(),
        logical(f.b, BlockDirection::Aligned, Facing::Backward)
    );
    assert_eq!(leg.markers.last().unwrap().track, ew(7, 0));
}

#[test]
fn oval_legs_form_a_cycle_and_distances_follow_it() {
    let f = oval();
    let graph = LegGraph::build(&f.layout);
    let bottom = aligned_forward(f.bottom);
    let top = aligned_forward(f.top);

    let to_top: Vec<_> = graph
        .outgoing(bottom)
        .iter()
        .map(|&i| graph.leg(i))
        .filter(|leg| leg.target_logical_block_id() == top)
        .collect();
    assert_eq!(to_top.len(), 1);
    let back: Vec<_> = graph
        .outgoing(top)
        .iter()
        .map(|&i| graph.leg(i))
        .filter(|leg| leg.target_logical_block_id() == bottom)
        .collect();
    assert_eq!(back.len(), 1);

    let distances = graph.distances_to(|b| b == top);
    assert_eq!(distances[&top], 0);
    assert_eq!(distances[&bottom], to_top[0].cost);
}

#[test]
fn siding_gives_two_parallel_legs_from_the_top_block() {
    let f = oval_with_siding();
    let graph = LegGraph::build(&f.layout);
    let top = aligned_forward(f.top);
    let mut targets: Vec<BlockID> = graph
        .outgoing(top)
        .iter()
        .map(|&i| graph.leg(i))
        .filter(|leg| !leg.is_reversal())
        .map(|leg| leg.target_block.block_id)
        .collect();
    targets.sort();
    let mut expected = vec![f.bottom, f.siding];
    expected.sort();
    assert_eq!(targets, expected);

    // Both routes rejoin: each parallel block has a leg back to the top.
    for block in [f.bottom, f.siding] {
        let back = graph
            .outgoing(aligned_forward(block))
            .iter()
            .map(|&i| graph.leg(i))
            .filter(|leg| leg.target_logical_block_id() == top)
            .count();
        assert_eq!(back, 1, "{block:?}");
    }
}

#[test]
fn leg_graph_is_deterministic() {
    let f = oval_with_siding();
    let a = LegGraph::build(&f.layout);
    let b = LegGraph::build(&f.layout);
    let legs_a: Vec<_> = a.legs().map(|(_, leg)| leg.clone()).collect();
    let legs_b: Vec<_> = b.legs().map(|(_, leg)| leg.clone()).collect();
    assert_eq!(legs_a, legs_b);
}
