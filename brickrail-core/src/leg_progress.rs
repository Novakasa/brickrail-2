//! Progress along a train's front leg: the last marker its sensor passed.
//! See "Train Position" in `docs/design/train-simulation.md`.

use serde::{Deserialize, Serialize};

use crate::route::{MarkerRole, RouteLeg};

/// The train's state within its front leg: the role of the marker it last
/// passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrainLegState {
    /// Train has fully entered the target block.
    EnteredTarget,
    /// Train is exiting the start block.
    ExitingStart,
    /// Train is between blocks.
    Outside,
    /// Train is entering the target block.
    EnteringTarget,
}

impl TrainLegState {
    /// The leg state when the train is at a marker with the given role.
    pub fn from_marker_role(role: Option<MarkerRole>) -> Self {
        match role {
            Some(MarkerRole::Exiting) => TrainLegState::ExitingStart,
            Some(MarkerRole::Entering) => TrainLegState::EnteringTarget,
            Some(MarkerRole::Entered) => TrainLegState::EnteredTarget,
            None => TrainLegState::Outside,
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

    /// The train's state within `front_leg`.
    pub fn leg_state(&self, front_leg: &RouteLeg) -> TrainLegState {
        TrainLegState::from_marker_role(front_leg.markers[self.marker_index].role)
    }

    /// Whether the train has passed `front_leg`'s Entered marker.
    pub fn has_completed(&self, front_leg: &RouteLeg) -> bool {
        self.marker_index + 1 == front_leg.markers.len()
    }
}
