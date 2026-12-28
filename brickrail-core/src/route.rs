//! Route legs and their construction from a sensor trajectory.
//! See the "Route Legs" and "Leg Construction" sections of
//! `docs/design/train-simulation.md`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::layout::Layout;
use crate::leg_progress::Milestone;
use crate::primitives::*;

/// A resolved route leg: one block-to-block traversal with its markers.
///
/// A leg whose start and target are the same block in opposite direction and
/// facing is a **reversal leg**: the train flips its travel direction while
/// standing in the block. It has no travel section and two markers at the
/// same position, the enter marker as arrived over and the same marker seen
/// again when the train leaves in reverse. That second detection completes
/// the leg, exactly as a hub experiences it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouteLeg {
    /// The starting block as traversed in this leg.
    pub start_block: RouteLegBlock,
    /// The tracks between the start and target blocks.
    pub travel_tracks: Vec<DirectedTrackID>,
    /// The target block as traversed in this leg.
    pub target_block: RouteLegBlock,
    /// All markers along the sensor trajectory, in travel order.
    pub markers: Vec<RouteLegMarker>,
    /// Travel cost, the planner's stand-in for how long the leg takes to
    /// drive: the number of logical tracks on the sensor trajectory, or
    /// [`REVERSAL_TRAVEL_COST`] for a reversal leg.
    pub travel_cost: u32,
}

/// A block's participation in a route leg.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouteLegBlock {
    pub block_id: BlockID,
    /// The direction the train traverses this block.
    pub direction: BlockDirection,
    /// The train's facing in this block. Both ends of a leg share it except
    /// on a reversal leg, where it flips.
    pub facing: Facing,
    /// The block's section as traversed in this leg (reversed relative to the
    /// stored section when travel is against it).
    pub section: Vec<DirectedTrackID>,
}

/// A marker within a resolved route leg, with its baked-in speed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouteLegMarker {
    /// The track this marker sits on.
    pub track: TrackID,
    /// The expected marker color for hardware validation.
    pub color: MarkerColor,
    /// The target speed after passing this marker when passing through.
    pub speed: TrainSpeed,
    /// Distance along the sensor trajectory from the leg's first marker, in
    /// cell units, following actual track lengths.
    pub position: f32,
}

/// The travel cost of a reversal leg: turning around takes about as long as
/// driving this many tracks. What a train would rather do than reverse is
/// the planner's penalty, charged apart from this.
pub const REVERSAL_TRAVEL_COST: u32 = 1;

/// Why a path could not be turned into legs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegBuildError {
    /// The trajectory does not start or end on a canonical enter marker, or
    /// is empty.
    NotEnterMarkerBounded,
    /// A block the trajectory touches is not in the layout.
    UnknownBlock(BlockID),
    /// The path contains fewer than two enter markers.
    TooShort,
}

impl RouteLegBlock {
    pub fn logical_block_id(&self) -> LogicalBlockID {
        LogicalBlockID {
            block: self.block_id,
            direction: self.direction,
            facing: self.facing,
        }
    }
}

impl RouteLeg {
    /// The logical block this leg starts from. Equals the train's position
    /// block while this leg is the front leg.
    pub fn start_logical_block_id(&self) -> LogicalBlockID {
        self.start_block.logical_block_id()
    }

    /// The logical block this leg ends in. Becomes the train's position block
    /// when the leg completes.
    pub fn target_logical_block_id(&self) -> LogicalBlockID {
        self.target_block.logical_block_id()
    }

    /// The facing the train has while driving this leg and when it completes.
    pub fn facing(&self) -> Facing {
        self.target_block.facing
    }

    /// Whether this leg is a reversal inside a block.
    pub fn is_reversal(&self) -> bool {
        self.start_block.block_id == self.target_block.block_id && self.travel_tracks.is_empty()
    }

    /// The leg's tracks in travel order: its start block section, its travel
    /// section and its target block section. A reversal leg stays in its
    /// block.
    pub fn path(&self) -> Vec<DirectedTrackID> {
        if self.is_reversal() {
            return self.start_block.section.clone();
        }
        self.start_block
            .section
            .iter()
            .chain(&self.travel_tracks)
            .chain(&self.target_block.section)
            .copied()
            .collect()
    }

    /// Every track the leg needs exclusively: its start block section, its
    /// travel section and its target block section.
    pub fn footprint(&self) -> BTreeSet<TrackID> {
        self.start_block
            .section
            .iter()
            .chain(&self.travel_tracks)
            .chain(&self.target_block.section)
            .map(|d| d.track)
            .collect()
    }

    /// Build route legs from a path (sensor trajectory) through the logical
    /// graph. Splits the path at canonical enter markers and resolves each
    /// segment into a leg.
    pub fn build_from_path(
        path: &[LogicalTrackID],
        layout: &Layout,
    ) -> Result<Vec<RouteLeg>, LegBuildError> {
        let logical_blocks_by_enter_marker_track = layout.logical_blocks_by_enter_marker_track();
        let segments = split_path_at_enter_markers(path, &logical_blocks_by_enter_marker_track)?;
        segments
            .iter()
            .map(|slice| Self::build(slice, &logical_blocks_by_enter_marker_track, layout))
            .collect()
    }

    /// Build a single leg from a path slice running enter marker to enter
    /// marker, with no other enter marker in between.
    pub fn build(
        sensor_trajectory: &[LogicalTrackID],
        logical_blocks_by_enter_marker_track: &BTreeMap<LogicalTrackID, LogicalBlockID>,
        layout: &Layout,
    ) -> Result<RouteLeg, LegBuildError> {
        let (Some(first), Some(last)) = (sensor_trajectory.first(), sensor_trajectory.last())
        else {
            return Err(LegBuildError::NotEnterMarkerBounded);
        };
        let start = *logical_blocks_by_enter_marker_track
            .get(first)
            .ok_or(LegBuildError::NotEnterMarkerBounded)?;
        let target = *logical_blocks_by_enter_marker_track
            .get(last)
            .ok_or(LegBuildError::NotEnterMarkerBounded)?;

        let start_data = layout
            .blocks
            .get(&start.block)
            .ok_or(LegBuildError::UnknownBlock(start.block))?;
        let target_data = layout
            .blocks
            .get(&target.block)
            .ok_or(LegBuildError::UnknownBlock(target.block))?;

        let start_section = start_data.directed_section(start.direction);
        let target_section = target_data.directed_section(target.direction);

        // Travel tracks: everything in the slice that is in neither block's section.
        let start_tracks: BTreeSet<TrackID> = start_data.section.iter().map(|d| d.track).collect();
        let target_tracks: BTreeSet<TrackID> =
            target_data.section.iter().map(|d| d.track).collect();
        let travel: Vec<DirectedTrackID> = sensor_trajectory
            .iter()
            .filter(|lt| {
                !start_tracks.contains(&lt.track()) && !target_tracks.contains(&lt.track())
            })
            .map(|lt| lt.directed)
            .collect();

        let start_speed = start_data
            .config_for_direction(start.direction)
            .passthrough_speed
            .unwrap_or(TrainSpeed::Cruise);
        let target_speed = target_data
            .config_for_direction(target.direction)
            .passthrough_speed
            .unwrap_or(TrainSpeed::Cruise);
        let markers = collect_markers(sensor_trajectory, layout, start_speed, target_speed);
        let is_reversal = start.block == target.block && travel.is_empty();

        Ok(RouteLeg {
            start_block: RouteLegBlock {
                block_id: start.block,
                direction: start.direction,
                facing: start.facing,
                section: start_section,
            },
            travel_tracks: travel,
            target_block: RouteLegBlock {
                block_id: target.block,
                direction: target.direction,
                facing: target.facing,
                section: target_section,
            },
            markers,
            travel_cost: if is_reversal {
                REVERSAL_TRAVEL_COST
            } else {
                sensor_trajectory.len() as u32
            },
        })
    }
}

/// Split a path at enter markers into overlapping slices, each running from
/// one enter marker to the next, inclusive on both ends.
fn split_path_at_enter_markers<'a>(
    path: &'a [LogicalTrackID],
    logical_blocks_by_enter_marker_track: &BTreeMap<LogicalTrackID, LogicalBlockID>,
) -> Result<Vec<&'a [LogicalTrackID]>, LegBuildError> {
    let enter_indices: Vec<usize> = path
        .iter()
        .enumerate()
        .filter(|(_, lt)| logical_blocks_by_enter_marker_track.contains_key(*lt))
        .map(|(i, _)| i)
        .collect();

    if enter_indices.len() < 2 {
        return Err(LegBuildError::TooShort);
    }

    Ok(enter_indices
        .windows(2)
        .map(|w| &path[w[0]..=w[1]])
        .collect())
}

/// Collect markers along the sensor trajectory and bake each marker's speed
/// from the milestones passing it reaches: the target block's speed once
/// Entering is reached, the start block's until Exited is reached, Cruise
/// between.
///
/// Positions accumulate real track lengths from the first marker's track
/// centre. A track visited twice in a row (a reversal) yields two markers at
/// the same position: the sensor crosses the same marker once each way.
fn collect_markers(
    path_slice: &[LogicalTrackID],
    layout: &Layout,
    start_speed: TrainSpeed,
    target_speed: TrainSpeed,
) -> Vec<RouteLegMarker> {
    let mut markers: Vec<(TrackID, MarkerColor, f32)> = Vec::new();
    let mut distance = 0.0_f32;
    let mut previous_half = 0.0_f32;
    for (i, logical) in path_slice.iter().enumerate() {
        let track = logical.track();
        let half = track.orientation.length() / 2.0;
        if i > 0 && path_slice[i - 1].track() != track {
            distance += previous_half + half;
        }
        previous_half = half;
        if let Some(data) = layout.markers.get(&track) {
            markers.push((track, data.color, distance));
        }
    }

    let len = markers.len();
    markers
        .into_iter()
        .enumerate()
        .map(|(idx, (track, color, position))| {
            let at = |m: Milestone| m.reached_at(idx, len);
            let speed = if at(Milestone::Entering) {
                target_speed
            } else if !at(Milestone::Exited) {
                start_speed
            } else {
                TrainSpeed::Cruise
            };
            RouteLegMarker {
                track,
                color,
                speed,
                position,
            }
        })
        .collect()
}
