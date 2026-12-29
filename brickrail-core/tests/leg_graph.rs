//! Leg construction and the leg graph on the hand-built fixtures.

use brickrail_core::leg_graph::LegGraph;
use brickrail_core::primitives::*;
use brickrail_core::testing::*;

fn logical(block: BlockID, direction: BlockDirection, facing: Facing) -> LogicalBlockID {
    LogicalBlockID {
        block,
        direction,
        facing,
    }
}

#[test]
fn straight_line_leg_has_three_markers_with_real_distances() {
    let f = straight_two_blocks();
    let graph = LegGraph::build(&f.layout);

    let from_a = graph.legs_from(aligned_forward(f.a));
    let traversals: Vec<_> = from_a
        .iter()
        .map(|&i| graph.leg(i))
        .filter(|leg| !leg.is_reversal())
        .collect();
    assert_eq!(traversals.len(), 1);
    let leg = traversals[0];

    assert_eq!(leg.target_logical_block_id(), aligned_forward(f.b));
    assert_eq!(
        leg.travel_tracks,
        (3..=6)
            .map(|x| toward(ew(x, 0), Cardinal::E))
            .collect::<Vec<_>>()
    );
    let tracks: Vec<_> = leg.markers.iter().map(|m| m.track).collect();
    assert_eq!(tracks, vec![ew(2, 0), ew(7, 0), ew(9, 0)]);
    let positions: Vec<f32> = leg.markers.iter().map(|m| m.position).collect();
    assert_eq!(positions, vec![0.0, 5.0, 7.0]);
    assert_eq!(leg.travel_cost, 8);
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
        .passthrough_speed = TrainSpeed::Fast;
    f.layout
        .blocks
        .get_mut(&f.b)
        .unwrap()
        .aligned
        .passthrough_speed = TrainSpeed::Slow;
    let graph = LegGraph::build(&f.layout);
    let leg = graph
        .legs_from(aligned_forward(f.a))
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
    assert_eq!(graph.logical_blocks().count(), 8);
    for node in graph.logical_blocks() {
        let reversals: Vec<_> = graph
            .legs_from(node)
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
        .legs_from(backward)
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
    let top = against_forward(f.top);

    let to_top: Vec<_> = graph
        .legs_from(bottom)
        .iter()
        .map(|&i| graph.leg(i))
        .filter(|leg| leg.target_logical_block_id() == top)
        .collect();
    assert_eq!(to_top.len(), 1);
    let back: Vec<_> = graph
        .legs_from(top)
        .iter()
        .map(|&i| graph.leg(i))
        .filter(|leg| leg.target_logical_block_id() == bottom)
        .collect();
    assert_eq!(back.len(), 1);

    let distances = graph.distances_to(|b| b == top);
    assert_eq!(distances[&top], 0);
    assert_eq!(distances[&bottom], to_top[0].travel_cost);
}

#[test]
fn siding_gives_two_parallel_legs_from_the_top_block() {
    let f = oval_with_siding();
    let graph = LegGraph::build(&f.layout);
    let top = against_forward(f.top);
    let mut targets: Vec<BlockID> = graph
        .legs_from(top)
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
            .legs_from(aligned_forward(block))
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

/// The straight with a block `m` on tracks 4..=5 between `a` and `b`,
/// passthrough-only for the given headings.
fn straight_with_a_passthrough_block(headings: &[BlockDirection]) -> (StraightTwoBlocks, BlockID) {
    let mut f = straight_two_blocks();
    let east = |x| toward(ew(x, 0), Cardinal::E);
    let m = block(&mut f.layout, "m", (4..=5).map(east).collect());
    f.layout.blocks.get_mut(&m).unwrap().passthrough_only = headings.iter().copied().collect();
    (f, m)
}

/// The logical blocks each move out of `from` comes to, in order.
fn moves(graph: &LegGraph, from: LogicalBlockID) -> Vec<Vec<LogicalBlockID>> {
    graph
        .moves(from)
        .iter()
        .map(|legs| {
            legs.iter()
                .map(|&leg| graph.leg(leg).target_logical_block_id())
                .collect()
        })
        .collect()
}

#[test]
fn a_move_runs_through_passthrough_only_blocks_to_where_a_train_may_wait() {
    let (f, m) = straight_with_a_passthrough_block(&[BlockDirection::Aligned]);
    let graph = LegGraph::build(&f.layout);

    let ends = moves(&graph, aligned_forward(f.a));
    // Every move ends where a train may wait, and none comes back to where
    // it began.
    assert!(ends.iter().all(|blocks| {
        !graph.is_passthrough_only(*blocks.last().unwrap())
            && !blocks.contains(&aligned_forward(f.a))
    }));
    assert!(ends.contains(&vec![aligned_forward(m), aligned_forward(f.b)]));
    assert!(!ends.contains(&vec![aligned_forward(m)]));

    // The flag goes by heading, not by travel direction: a train heading
    // east that backs west through the block does not wait there either,
    // and one heading west waits there like anywhere.
    let m_backing = logical(m, BlockDirection::Against, Facing::Backward);
    let backing = moves(
        &graph,
        logical(f.b, BlockDirection::Against, Facing::Backward),
    );
    assert!(!backing.contains(&vec![m_backing]));
    let westward = moves(&graph, against_forward(f.b));
    assert!(westward.contains(&vec![against_forward(m)]));
}

#[test]
fn a_reversal_does_not_let_a_train_wait_in_a_passthrough_only_block() {
    let (f, m) = straight_with_a_passthrough_block(&[BlockDirection::Aligned]);
    let graph = LegGraph::build(&f.layout);

    // In, turned round, and out again the way it came: one move. The train
    // keeps its heading through the reversal, so no move ends in the block.
    let ends = moves(&graph, aligned_forward(f.a));
    let m_reversed = logical(m, BlockDirection::Against, Facing::Backward);
    let a_reversed = logical(f.a, BlockDirection::Against, Facing::Backward);
    assert!(ends.contains(&vec![aligned_forward(m), m_reversed, a_reversed]));
    assert!(ends.iter().all(|blocks| blocks.last().unwrap().block != m));
}

#[test]
fn no_leg_reverses_in_a_non_reversible_block() {
    let mut f = straight_two_blocks();
    let reversals = |layout: &brickrail_core::layout::Layout, block: BlockID| {
        LegGraph::build(layout)
            .legs()
            .filter(|(_, leg)| leg.is_reversal() && leg.start_block.block_id == block)
            .count()
    };
    assert_eq!(
        (reversals(&f.layout, f.a), reversals(&f.layout, f.b)),
        (4, 4)
    );
    f.layout.blocks.get_mut(&f.b).unwrap().non_reversible = true;
    assert_eq!(
        (reversals(&f.layout, f.a), reversals(&f.layout, f.b)),
        (4, 0)
    );
}

/// The traversals of the straight line, each as the logical blocks it joins.
fn traversals(graph: &LegGraph) -> Vec<(LogicalBlockID, LogicalBlockID)> {
    graph
        .legs()
        .filter(|(_, leg)| !leg.is_reversal())
        .map(|(_, leg)| (leg.start_logical_block_id(), leg.target_logical_block_id()))
        .collect()
}

#[test]
fn no_leg_travels_a_prohibited_direction_between_blocks() {
    let mut f = straight_two_blocks();
    f.layout
        .prohibited_directions
        .insert(toward(ew(5, 0), Cardinal::E));
    let graph = LegGraph::build(&f.layout);

    // Both facings travel west from b to a, and nothing travels east.
    let found = traversals(&graph);
    assert_eq!(found.len(), 2);
    for (start, target) in found {
        assert_eq!((start.block, target.block), (f.b, f.a));
        assert_eq!(start.direction, BlockDirection::Against);
    }
    let reversals = graph.legs().filter(|(_, leg)| leg.is_reversal()).count();
    assert_eq!(reversals, 8);
}

#[test]
fn a_prohibited_direction_inside_a_block_closes_the_block_for_that_way_of_travelling() {
    let mut f = straight_two_blocks();
    // The middle track of b, which a train facing backward stops short of
    // with its sensor and covers with its body.
    f.layout
        .prohibited_directions
        .insert(toward(ew(8, 0), Cardinal::E));
    let graph = LegGraph::build(&f.layout);

    let found = traversals(&graph);
    assert_eq!(found.len(), 2);
    for (start, target) in found {
        assert_eq!((start.block, target.block), (f.b, f.a));
    }
    // No train turns to head east in b; in a every reversal stays.
    let reversals: Vec<_> = graph
        .legs()
        .filter(|(_, leg)| leg.is_reversal())
        .map(|(_, leg)| leg.target_logical_block_id())
        .collect();
    assert_eq!(reversals.len(), 6);
    assert!(
        !reversals
            .iter()
            .any(|target| target.block == f.b && target.direction == BlockDirection::Aligned)
    );
}
