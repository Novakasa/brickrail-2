//! State events: the only way simulation state changes. Each describes a
//! resulting change, not its cause. See "Commands, events and time" in
//! `docs/design/architecture.md`.

use serde::{Deserialize, Serialize};

use super::state::{Notice, Plan, StrategyState};
use crate::primitives::{LogicalBlockID, PulseMotorID, PulseState, TrackID, TrainID};
use crate::route::RouteLeg;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub enum StateEvent {
    /// Set a train's position block; requires an empty leg queue.
    PlaceTrain {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// A standing train leaves the track: it has no position any more.
    RemoveTrain { train: TrainID },
    /// Append built route legs to a train's queue.
    AppendLegs { train: TrainID, legs: Vec<RouteLeg> },
    /// The train passed the next marker of its front leg; `marker_index` is
    /// the index it now stands at.
    TrainMarkerHit { train: TrainID, marker_index: usize },
    /// Remove the front leg from the queue and set the position block to its
    /// target.
    CompleteLeg { train: TrainID },
    /// A track's lock table entry now names `train`.
    LockAcquired { track: TrackID, train: TrainID },
    /// A track's lock table entry was cleared.
    LockReleased { track: TrackID },
    /// A pulse motor is now in `state`, or unknown.
    SetPulseMotorState {
        pulse_motor: PulseMotorID,
        state: Option<PulseState>,
    },
    /// A placed train's plan now serves `plan`'s destination, or the train
    /// has no plan.
    SetPlan { train: TrainID, plan: Option<Plan> },
    /// A train's strategy runtime is now `state`, or fresh again. `Some` is
    /// never the fresh default.
    SetStrategyState {
        train: TrainID,
        state: Option<StrategyState>,
    },
    /// A notice now stands.
    RaiseNotice(Notice),
    /// A standing notice was resolved or dismissed.
    ClearNotice(Notice),
}
