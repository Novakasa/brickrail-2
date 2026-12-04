//! Progress along a train's front leg: the last marker its sensor passed, and
//! the milestones that progress has reached. See "Milestones" in
//! `docs/design/train-simulation.md`.

use serde::{Deserialize, Serialize};

use crate::route::RouteLeg;

/// A point along a leg that a train has reached once its progress is at or
/// past a given marker. Several may hold at once; each caller asks for the
/// one it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Milestone {
    /// Past the second marker: the start block's speed no longer applies.
    Exited,
    /// Past the third-to-last marker: only the target block's markers remain.
    Approaching,
    /// Past the second-to-last marker: the leading end is crossing into the
    /// target block.
    Entering,
    /// Past the last marker: the whole train is inside the target block.
    Entered,
}

impl Milestone {
    /// Whether passing the marker at `marker_index` of a leg with `len`
    /// markers reaches this milestone. A leg too short to have a marker of
    /// its own for a milestone has reached it from the start.
    pub fn reached_at(self, marker_index: usize, len: usize) -> bool {
        match self {
            Milestone::Exited => marker_index >= 1,
            Milestone::Approaching => marker_index + 3 >= len,
            Milestone::Entering => marker_index + 2 >= len,
            Milestone::Entered => marker_index + 1 >= len,
        }
    }
}

/// How far a train has come along its front leg. Exists exactly while the
/// train has a front leg.
///
/// `marker_index` is the index of the last marker the train's sensor passed
/// within the front leg. It starts at zero when a leg becomes the front leg,
/// since a leg's first marker is the position block's enter marker, which the
/// train has already passed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegProgress {
    pub marker_index: usize,
}

impl LegProgress {
    /// Progress at the moment a leg becomes the front leg.
    pub fn start() -> Self {
        Self { marker_index: 0 }
    }

    /// Whether the train has reached `milestone` on `front_leg`.
    pub fn reached(&self, milestone: Milestone, front_leg: &RouteLeg) -> bool {
        milestone.reached_at(self.marker_index, front_leg.markers.len())
    }

    /// Whether the train has passed `front_leg`'s Entered marker.
    pub fn has_completed(&self, front_leg: &RouteLeg) -> bool {
        self.reached(Milestone::Entered, front_leg)
    }
}
