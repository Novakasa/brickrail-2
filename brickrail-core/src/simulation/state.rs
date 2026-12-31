//! The state mirror: simulation state together with the one function that
//! applies a state event to it. Any holder that applies the same events holds
//! the same state.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::event::StateEvent;
use crate::driver::DriverFault;
use crate::layout::Layout;
use crate::layout::destination::Destination;
use crate::layout::switch::PulseMotorStates;
use crate::leg_progress::{LegProgress, Milestone};
use crate::primitives::{
    DestinationID, LogicalBlockID, PulseMotorID, PulseState, TrackID, TrainID,
};
use crate::route::RouteLeg;
use crate::time::Time;

/// Runtime state of one placed train: standing in its position block with
/// nothing committed, or driving the front leg of a non-empty queue. A train
/// that is defined but not placed has no state. The shape makes the design's
/// invariants structural: progress exists exactly while a front leg does, and
/// a driving train's position block is its front leg's start block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TrainState {
    /// Standing still in its position block with an empty leg queue.
    Standing(LogicalBlockID),
    /// Executing `front_leg`; `queued_legs` holds the committed legs after it.
    Driving {
        front_leg: RouteLeg,
        progress: LegProgress,
        queued_legs: VecDeque<RouteLeg>,
    },
}

impl TrainState {
    /// Every committed leg, front first.
    pub fn committed_legs(&self) -> impl Iterator<Item = &RouteLeg> {
        let (front_leg, queued_legs) = match self {
            TrainState::Driving {
                front_leg,
                queued_legs,
                ..
            } => (Some(front_leg), Some(queued_legs)),
            TrainState::Standing(_) => (None, None),
        };
        front_leg
            .into_iter()
            .chain(queued_legs.into_iter().flatten())
    }

    /// The target of the last queued leg, or the position block when the
    /// queue is empty: where the next appended leg must start.
    pub fn plan_root(&self) -> LogicalBlockID {
        match self {
            TrainState::Standing(block) => *block,
            TrainState::Driving {
                front_leg,
                queued_legs,
                ..
            } => queued_legs
                .back()
                .unwrap_or(front_leg)
                .target_logical_block_id(),
        }
    }

    /// Whether the planner may append a leg under a commit policy: the train
    /// stands, or drives its front leg with nothing queued behind it and has
    /// reached `milestone` on it.
    pub fn ready_for_next_leg(&self, milestone: Milestone) -> bool {
        match self {
            TrainState::Standing(_) => true,
            TrainState::Driving {
                front_leg,
                progress,
                queued_legs,
            } => queued_legs.is_empty() && progress.reached(milestone, front_leg),
        }
    }

    pub fn is_standing(&self) -> bool {
        matches!(self, TrainState::Standing(_))
    }

    /// The position block: the logical block the train last fully entered.
    pub fn position_block(&self) -> LogicalBlockID {
        match self {
            TrainState::Standing(block) => *block,
            TrainState::Driving { front_leg, .. } => front_leg.start_logical_block_id(),
        }
    }
}

/// Where a train is going: the destination its plan serves and, when that is
/// a layout destination, its id, so that an edit to it reaches the plan. The
/// plan proper, the subgraph of the leg graph the planner picks legs from, is
/// derived from the destination and the leg graph whenever the planner runs;
/// it is not state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub destination: Destination,
    pub layout_destination_id: Option<DestinationID>,
}

/// Whether the strategy a train follows assigns destinations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StrategyStatus {
    /// The user paused it, or never started it.
    #[default]
    Paused,
    Running,
    /// It was running and found no destination the train could reach, so it
    /// stopped. Only the user starting or pausing it ends this.
    Failed,
}

/// The runtime of the strategy assigned to one train. The default is a fresh
/// strategy: paused, nothing assigned, no dwell. A fresh strategy has no
/// entry in `SimulationState::strategy_states`; the default is never stored.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StrategyState {
    /// Whether the strategy assigns destinations. A strategy that does not
    /// keeps the train's current plan.
    pub status: StrategyStatus,
    /// How many destinations the strategy has assigned since it was fresh:
    /// the schedule's position, and the number of the next random draw.
    pub destinations_assigned: u64,
    /// When the next destination is due, if the train is dwelling.
    pub next_destination_due: Option<Time>,
}

/// Why an emergency stop ended control, where it was not the user who asked
/// for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum EmergencyStopCause {
    /// The train's driver raised a fault.
    TrainFaulted { train: TrainID, fault: DriverFault },
    /// Hardware of the run was lost.
    HardwareLost,
    /// The train's driver reported a marker hit the simulation could not
    /// account for.
    UnaccountedMarkerHit { train: TrainID },
}

impl EmergencyStopCause {
    /// The train the cause lies with.
    pub fn train(&self) -> Option<TrainID> {
        match *self {
            EmergencyStopCause::TrainFaulted { train, .. }
            | EmergencyStopCause::UnaccountedMarkerHit { train } => Some(train),
            EmergencyStopCause::HardwareLost => None,
        }
    }
}

/// Something that happened which the user should know about. It says what it
/// is about and leaves the wording to the UI, and it stands until the user
/// dismisses it or what it is about is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Notice {
    /// When control began the train had no recorded position and a recorded
    /// train stood in its home block, so it was put in `block`, the home of
    /// a train in its way.
    TrainDisplaced {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// The train's strategy picked `destination`, which the train could not
    /// reach from where it stood, and went on to its next.
    DestinationUnreachable {
        train: TrainID,
        destination: DestinationID,
    },
    /// The train's strategy found none of its destinations for the train to
    /// go to, and failed.
    StrategyFailed { train: TrainID },
    /// An emergency stop ended control, for this cause.
    EmergencyStop { cause: EmergencyStopCause },
    /// An emergency stop ended control while hardware drove the train, or
    /// over the train itself: where it stands is unverified, and the user
    /// must check it.
    TrainPositionUnverified { train: TrainID },
}

impl Notice {
    /// The train the notice is about, if it is about one.
    pub fn train(&self) -> Option<TrainID> {
        match *self {
            Notice::TrainDisplaced { train, .. }
            | Notice::DestinationUnreachable { train, .. }
            | Notice::StrategyFailed { train }
            | Notice::TrainPositionUnverified { train } => Some(train),
            Notice::EmergencyStop { cause } => cause.train(),
        }
    }

    /// Whether the notice is about the table and so outlives the run it was
    /// raised in: persistent state holds it until it is dismissed. Every
    /// other notice ends with its run.
    pub fn outlives_run(&self) -> bool {
        matches!(
            self,
            Notice::EmergencyStop { .. } | Notice::TrainPositionUnverified { .. }
        )
    }
}

/// Control state: the positions and leg queues of the placed trains, the
/// lock table, the pulse motor states, where each train is going, how its
/// strategy runs and the notices that stand. Which
/// trains exist, and which strategy each is assigned, is the layout's
/// business.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub struct SimulationState {
    pub train_states: BTreeMap<TrainID, TrainState>,
    /// The lock table: which train holds which track.
    pub track_locks: BTreeMap<TrackID, TrainID>,
    /// The state of each pulse motor that is known. The switch positions
    /// follow from these.
    pub pulse_motor_states: PulseMotorStates,
    /// Where each placed train that has a destination is going.
    pub plans: BTreeMap<TrainID, Plan>,
    /// The strategy runtime of each train whose strategy has been started
    /// since control began or since its assignment last changed. A train
    /// whose strategy is fresh has no entry.
    pub strategy_states: BTreeMap<TrainID, StrategyState>,
    /// The notices that stand.
    pub notices: BTreeSet<Notice>,
}

/// An event that does not fit the state it was applied to. Applying an event
/// the simulation emitted to a mirror of its state never fails; an error
/// means the mirror has diverged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateEventError {
    /// No placed train by that id.
    UnknownTrain(TrainID),
    TrainDriving(TrainID),
    LegDoesNotContinue(TrainID),
    NoFrontLeg(TrainID),
    MarkerIndexNotNext(TrainID),
    LegNotComplete(TrainID),
    TrackHeldByOther {
        track: TrackID,
        held_by: TrainID,
    },
    TrackNotHeld(TrackID),
    /// The train has no plan to clear.
    NoPlan(TrainID),
    /// The train's strategy is fresh already.
    StrategyFresh(TrainID),
    NoticeAlreadyStands(Notice),
    NoSuchNotice(Notice),
}

impl SimulationState {
    /// The state of a placed train.
    pub fn train_state(&self, train: TrainID) -> Option<&TrainState> {
        self.train_states.get(&train)
    }

    /// Every track a train holds in the lock table.
    pub fn tracks_held_by(&self, train: TrainID) -> BTreeSet<TrackID> {
        self.track_locks
            .iter()
            .filter(|(_, holder)| **holder == train)
            .map(|(track, _)| *track)
            .collect()
    }

    /// The pulse motors that are held: the state a committed leg needs each
    /// in, and the train whose leg that is.
    pub fn held_pulse_motor_states(
        &self,
        layout: &Layout,
    ) -> BTreeMap<PulseMotorID, (PulseState, TrainID)> {
        let mut held = BTreeMap::new();
        for (&train, train_state) in &self.train_states {
            for leg in train_state.committed_legs() {
                for (pulse_motor, state) in layout.pulse_motor_states_needed_along(&leg.path()) {
                    held.insert(pulse_motor, (state, train));
                }
            }
        }
        held
    }

    /// The one mutation path: a mechanical update that needs no knowledge of
    /// simulation logic.
    pub fn apply_state_event(&mut self, event: &StateEvent) -> Result<(), StateEventError> {
        match event {
            StateEvent::PlaceTrain { train, block } => {
                if let Some(TrainState::Driving { .. }) = self.train_states.get(train) {
                    return Err(StateEventError::TrainDriving(*train));
                }
                self.train_states
                    .insert(*train, TrainState::Standing(*block));
            }
            StateEvent::RemoveTrain { train } => {
                if !self.train_mut(*train)?.is_standing() {
                    return Err(StateEventError::TrainDriving(*train));
                }
                self.train_states.remove(train);
            }
            StateEvent::AppendLegs { train, legs } => {
                let state = self.train_mut(*train)?;
                let mut root = state.plan_root();
                for leg in legs {
                    if leg.start_logical_block_id() != root {
                        return Err(StateEventError::LegDoesNotContinue(*train));
                    }
                    root = leg.target_logical_block_id();
                }
                let mut legs = legs.iter().cloned();
                match state {
                    TrainState::Driving { queued_legs, .. } => queued_legs.extend(legs),
                    TrainState::Standing(_) => {
                        if let Some(front_leg) = legs.next() {
                            *state = TrainState::Driving {
                                front_leg,
                                progress: LegProgress::start(),
                                queued_legs: legs.collect(),
                            };
                        }
                    }
                }
            }
            StateEvent::TrainMarkerHit {
                train,
                marker_index,
            } => {
                let TrainState::Driving {
                    front_leg,
                    progress,
                    ..
                } = self.train_mut(*train)?
                else {
                    return Err(StateEventError::NoFrontLeg(*train));
                };
                if *marker_index != progress.marker_index + 1
                    || *marker_index >= front_leg.markers.len()
                {
                    return Err(StateEventError::MarkerIndexNotNext(*train));
                }
                progress.marker_index = *marker_index;
            }
            StateEvent::CompleteLeg { train } => {
                let state = self.train_mut(*train)?;
                let TrainState::Driving {
                    front_leg,
                    progress,
                    queued_legs,
                } = state
                else {
                    return Err(StateEventError::NoFrontLeg(*train));
                };
                if !progress.has_completed(front_leg) {
                    return Err(StateEventError::LegNotComplete(*train));
                }
                let next = match queued_legs.pop_front() {
                    Some(next) => TrainState::Driving {
                        front_leg: next,
                        progress: LegProgress::start(),
                        queued_legs: std::mem::take(queued_legs),
                    },
                    None => TrainState::Standing(front_leg.target_logical_block_id()),
                };
                *state = next;
            }
            StateEvent::LockAcquired { track, train } => {
                if let Some(holder) = self.track_locks.get(track).copied()
                    && holder != *train
                {
                    return Err(StateEventError::TrackHeldByOther {
                        track: *track,
                        held_by: holder,
                    });
                }
                self.track_locks.insert(*track, *train);
            }
            StateEvent::LockReleased { track } => {
                self.track_locks
                    .remove(track)
                    .ok_or(StateEventError::TrackNotHeld(*track))?;
            }
            StateEvent::SetPulseMotorState { pulse_motor, state } => match state {
                Some(state) => {
                    self.pulse_motor_states.insert(*pulse_motor, *state);
                }
                None => {
                    self.pulse_motor_states.remove(pulse_motor);
                }
            },
            StateEvent::SetPlan { train, plan } => match plan {
                Some(plan) => {
                    self.train_mut(*train)?;
                    self.plans.insert(*train, plan.clone());
                }
                None => {
                    self.plans
                        .remove(train)
                        .ok_or(StateEventError::NoPlan(*train))?;
                }
            },
            StateEvent::SetStrategyState { train, state } => match state {
                Some(state) => {
                    self.strategy_states.insert(*train, state.clone());
                }
                None => {
                    self.strategy_states
                        .remove(train)
                        .ok_or(StateEventError::StrategyFresh(*train))?;
                }
            },
            StateEvent::RaiseNotice(notice) => {
                if !self.notices.insert(*notice) {
                    return Err(StateEventError::NoticeAlreadyStands(*notice));
                }
            }
            StateEvent::ClearNotice(notice) => {
                if !self.notices.remove(notice) {
                    return Err(StateEventError::NoSuchNotice(*notice));
                }
            }
        }
        Ok(())
    }

    fn train_mut(&mut self, id: TrainID) -> Result<&mut TrainState, StateEventError> {
        self.train_states
            .get_mut(&id)
            .ok_or(StateEventError::UnknownTrain(id))
    }
}
