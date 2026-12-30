//! The interface between the simulation and a train driver, physical or
//! virtual. See "Train Driver" in `docs/design/train-simulation.md`.

use serde::{Deserialize, Serialize};

use crate::primitives::{Facing, MarkerColor, TrainID, TrainSpeed};
use crate::route::RouteLeg;

/// A leg as the driver sees it: markers and facing, nothing else. No block
/// sections, block identities or locks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriverLeg {
    /// The train's facing while driving this leg. A change from the previous
    /// leg's facing means the train reverses first.
    pub facing: Facing,
    pub markers: Vec<DriverMarker>,
}

/// A marker as the driver sees it: detection data and speed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriverMarker {
    pub color: MarkerColor,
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
                    speed: m.speed,
                    position: m.position,
                })
                .collect(),
        }
    }
}

/// The speed a driver aims for past a marker of its front leg: the driver's
/// one speed rule, which every driver follows and the control view shows.
///
/// It is the marker's baked-in speed, unless the train comes to a stand at
/// the end of the leg and `remaining` is at most one, where it is slow. A
/// train comes to a stand when no next leg is queued, since it stops there,
/// and when the next leg has another facing, since it turns around there.
/// `remaining` is the number of the leg's markers the train has yet to pass.
pub fn target_speed(
    baked_in: TrainSpeed,
    remaining: usize,
    facing: Facing,
    next_facing: Option<Facing>,
) -> TrainSpeed {
    let comes_to_a_stand = next_facing != Some(facing);
    if comes_to_a_stand && remaining <= 1 {
        TrainSpeed::Slow
    } else {
        baked_in
    }
}

/// What a train's driver raises when it meets something it should not have.
/// It stops the train, and the outcome is an emergency stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum DriverFault {
    /// A marker of another colour than the next one's, or a marker with no
    /// leg to drive.
    UnexpectedMarker,
    /// The train has no sensor where its hub was told to find it.
    NoSensor,
    /// A fault this build of the core has no name for.
    Unnamed,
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub struct MarkerHit {
    pub train: TrainID,
}
