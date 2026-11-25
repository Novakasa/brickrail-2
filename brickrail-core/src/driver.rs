//! The interface between the simulation and a train driver, physical or
//! virtual. See "Train Driver" in `docs/design/train-simulation.md`.

use serde::{Deserialize, Serialize};

use crate::primitives::{Facing, MarkerColor, TrainID, TrainSpeed};
use crate::route::{MarkerRole, RouteLeg};

/// A leg as the driver sees it: markers and facing, nothing else. No block
/// sections, block identities or locks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriverLeg {
    /// The train's facing while driving this leg. A change from the previous
    /// leg's facing means the train reverses first.
    pub facing: Facing,
    pub markers: Vec<DriverMarker>,
}

/// A marker as the driver sees it: detection data, role and speed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriverMarker {
    pub color: MarkerColor,
    pub role: Option<MarkerRole>,
    pub speed: TrainSpeed,
    /// Distance along the leg from its first marker, in cell units.
    pub position: f32,
}

impl DriverLeg {
    pub fn from_route_leg(leg: &RouteLeg) -> Self {
        DriverLeg {
            facing: leg.facing(),
            markers: leg
                .markers
                .iter()
                .map(|m| DriverMarker {
                    color: m.color,
                    role: m.role,
                    speed: m.speed,
                    position: m.position,
                })
                .collect(),
        }
    }

    /// A leg with a single marker is a reversal: the train is already past
    /// the marker and the leg completes without moving.
    pub fn is_reversal(&self) -> bool {
        self.markers.len() == 1
    }
}

/// Simulation → driver.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DriverInstruction {
    /// Append a committed leg to the train's driver queue.
    AppendLeg { train: TrainID, leg: DriverLeg },
}

/// Driver → simulation: the train passed the next marker of its front leg.
/// The sole driver-to-simulation signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerHit {
    pub train: TrainID,
}
