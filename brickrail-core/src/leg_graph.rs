//! The leg graph: every possible leg of a layout, with logical blocks as
//! nodes and legs as edges. Planning operates on it and never on the track
//! graph directly. See "Leg Graph" in `docs/design/train-simulation.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use petgraph::Direction;
use serde::{Deserialize, Serialize};

use crate::layout::Layout;
use crate::primitives::{LogicalBlockID, LogicalTrackID};
use crate::route::RouteLeg;

/// Index of a leg in the leg graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LegIndex(pub u32);

/// All possible legs of a layout. Derived purely from the layout; rebuilt
/// when the layout changes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LegGraph {
    legs: Vec<RouteLeg>,
    outgoing: BTreeMap<LogicalBlockID, Vec<LegIndex>>,
    incoming: BTreeMap<LogicalBlockID, Vec<LegIndex>>,
    /// The logical blocks a train never waits in.
    passthrough_only: BTreeSet<LogicalBlockID>,
}

impl LegGraph {
    /// Enumerates every leg of the layout: from each logical block's enter
    /// marker, every simple path through the logical graph that ends at the
    /// next enter marker it meets, but for those that would have a train
    /// travel along a prohibited direction. Parallel paths between two blocks yield
    /// parallel edges. Enumeration order is deterministic.
    pub fn build(layout: &Layout) -> Self {
        let logical_graph = layout.logical_graph();
        let logical_blocks_by_enter_marker_track = layout.logical_blocks_by_enter_marker_track();

        let mut graph = LegGraph::default();
        for logical_block in layout.logical_blocks() {
            graph.outgoing.entry(logical_block).or_default();
            graph.incoming.entry(logical_block).or_default();
            if layout.is_passthrough_only(logical_block) {
                graph.passthrough_only.insert(logical_block);
            }
        }

        for (&start, &start_block) in &logical_blocks_by_enter_marker_track {
            let mut trajectories: Vec<Vec<LogicalTrackID>> = Vec::new();
            let mut path = vec![start];
            let mut visited: BTreeSet<LogicalTrackID> = BTreeSet::from([start]);
            walk(
                &logical_graph,
                &logical_blocks_by_enter_marker_track,
                &mut path,
                &mut visited,
                &mut trajectories,
            );

            for trajectory in trajectories {
                let Ok(leg) =
                    RouteLeg::build(&trajectory, &logical_blocks_by_enter_marker_track, layout)
                else {
                    continue;
                };
                // A reversal moves the train nowhere, and leaves it heading
                // along its target block's section.
                let travelled_before_target: &[_] = if leg.is_reversal() {
                    &[]
                } else {
                    &leg.start_block.section
                };
                if !layout.allows_travel_along(travelled_before_target)
                    || !layout.allows_travel_along(&leg.travel_tracks)
                    || !layout.allows_travel_along(&leg.target_block.section)
                {
                    continue;
                }
                let target_block = leg.target_logical_block_id();
                let index = LegIndex(graph.legs.len() as u32);
                graph.legs.push(leg);
                graph.outgoing.entry(start_block).or_default().push(index);
                graph.incoming.entry(target_block).or_default().push(index);
            }
        }
        graph
    }

    pub fn leg(&self, index: LegIndex) -> &RouteLeg {
        &self.legs[index.0 as usize]
    }

    pub fn legs(&self) -> impl Iterator<Item = (LegIndex, &RouteLeg)> {
        self.legs
            .iter()
            .enumerate()
            .map(|(i, leg)| (LegIndex(i as u32), leg))
    }

    pub fn len(&self) -> usize {
        self.legs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.legs.is_empty()
    }

    pub fn logical_blocks(&self) -> impl Iterator<Item = LogicalBlockID> + '_ {
        self.outgoing.keys().copied()
    }

    /// Legs leaving a logical block.
    pub fn legs_from(&self, block: LogicalBlockID) -> &[LegIndex] {
        self.outgoing.get(&block).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Legs arriving at a logical block.
    pub fn legs_into(&self, block: LogicalBlockID) -> &[LegIndex] {
        self.incoming.get(&block).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Whether `block` is one a train never waits in.
    pub fn is_passthrough_only(&self, block: LogicalBlockID) -> bool {
        self.passthrough_only.contains(&block)
    }

    /// The moves out of a logical block: each one leg, or through
    /// passthrough-only blocks as many legs as it takes to end in a block a
    /// train may wait in. A move comes to no logical block twice. The order
    /// is deterministic.
    pub fn moves(&self, from: LogicalBlockID) -> Vec<Vec<LegIndex>> {
        let mut moves = Vec::new();
        let mut legs = Vec::new();
        let mut visited = BTreeSet::from([from]);
        self.extend_moves(from, &mut legs, &mut visited, &mut moves);
        moves
    }

    fn extend_moves(
        &self,
        at: LogicalBlockID,
        legs: &mut Vec<LegIndex>,
        visited: &mut BTreeSet<LogicalBlockID>,
        out: &mut Vec<Vec<LegIndex>>,
    ) {
        for &index in self.legs_from(at) {
            let target = self.leg(index).target_logical_block_id();
            if !visited.insert(target) {
                continue;
            }
            legs.push(index);
            if self.is_passthrough_only(target) {
                self.extend_moves(target, legs, visited, out);
            } else {
                out.push(legs.clone());
            }
            legs.pop();
            visited.remove(&target);
        }
    }

    /// The cost of the cheapest path from every logical block to the nearest
    /// goal. Blocks that cannot reach a goal are absent.
    pub fn distances_to(
        &self,
        is_goal: impl Fn(LogicalBlockID) -> bool,
    ) -> BTreeMap<LogicalBlockID, u32> {
        let mut distances: BTreeMap<LogicalBlockID, u32> = BTreeMap::new();
        let mut heap: BinaryHeap<Reverse<(u32, LogicalBlockID)>> = BinaryHeap::new();
        for node in self.logical_blocks() {
            if is_goal(node) {
                distances.insert(node, 0);
                heap.push(Reverse((0, node)));
            }
        }
        while let Some(Reverse((distance, node))) = heap.pop() {
            if distances.get(&node).is_some_and(|&d| d < distance) {
                continue;
            }
            for &index in self.legs_into(node) {
                let leg = self.leg(index);
                let source = leg.start_logical_block_id();
                let candidate = distance + leg.travel_cost;
                if distances.get(&source).is_none_or(|&d| candidate < d) {
                    distances.insert(source, candidate);
                    heap.push(Reverse((candidate, source)));
                }
            }
        }
        distances
    }
}

/// Depth-first enumeration of simple paths from the last node of `path`
/// to the next enter marker. Neighbours are expanded in sorted order so that
/// the result is deterministic.
fn walk(
    logical_graph: &crate::layout::logical_graph::LogicalGraph,
    logical_blocks_by_enter_marker_track: &BTreeMap<LogicalTrackID, LogicalBlockID>,
    path: &mut Vec<LogicalTrackID>,
    visited: &mut BTreeSet<LogicalTrackID>,
    out: &mut Vec<Vec<LogicalTrackID>>,
) {
    let current = *path.last().expect("path is never empty");
    let mut neighbors: Vec<LogicalTrackID> = logical_graph
        .neighbors_directed(current, Direction::Outgoing)
        .collect();
    neighbors.sort();
    for next in neighbors {
        if visited.contains(&next) {
            continue;
        }
        path.push(next);
        if logical_blocks_by_enter_marker_track.contains_key(&next) {
            out.push(path.clone());
        } else {
            visited.insert(next);
            walk(
                logical_graph,
                logical_blocks_by_enter_marker_track,
                path,
                visited,
                out,
            );
            visited.remove(&next);
        }
        path.pop();
    }
}
