//! The state mirror: simulation state together with the one function that
//! applies a state event to it. Any holder that applies the same events holds
//! the same state.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::event::StateEvent;
use crate::layout::Layout;
use crate::leg_progress::LegProgress;
use crate::primitives::{LogicalBlockID, TrackID, TrainID};
use crate::route::RouteLeg;

/// Runtime state of one train.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrainState {
    /// The position block: the logical block the train last fully entered.
    /// `None` until the train is placed on the layout. Always the start block
    /// of the front leg.
    pub block: Option<LogicalBlockID>,
    /// The legs the train has committed to and not yet completed.
    pub legs: VecDeque<RouteLeg>,
    /// Progress along the front leg; present exactly while the queue is
    /// non-empty.
    pub progress: Option<LegProgress>,
}

impl TrainState {
    pub fn front_leg(&self) -> Option<&RouteLeg> {
        self.legs.front()
    }

    /// The target of the last queued leg, or the position block when the
    /// queue is empty: where the next appended leg must start.
    pub fn plan_root(&self) -> Option<LogicalBlockID> {
        self.legs
            .back()
            .map(|leg| leg.target_logical_block_id())
            .or(self.block)
    }

    /// Whether the train stands still in its position block.
    pub fn is_standing(&self) -> bool {
        self.legs.is_empty()
    }
}

/// Control state: train positions, leg queues and the lock table.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SimulationState {
    pub trains: BTreeMap<TrainID, TrainState>,
    /// The lock table: which train holds which track.
    pub locks: BTreeMap<TrackID, TrainID>,
}

/// An event that does not fit the state it was applied to. Applying an event
/// the simulation emitted to a mirror of its state never fails; an error
/// means the mirror has diverged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApplyError {
    UnknownTrain(TrainID),
    TrainNotPlaced(TrainID),
    QueueNotEmpty(TrainID),
    LegDoesNotContinue(TrainID),
    NoFrontLeg(TrainID),
    MarkerIndexNotNext(TrainID),
    LegNotComplete(TrainID),
    TrackHeldByOther { track: TrackID, by: TrainID },
    TrackNotHeld(TrackID),
}

impl SimulationState {
    /// Fresh control state for a layout: every defined train, none placed,
    /// no locks.
    pub fn new(layout: &Layout) -> Self {
        SimulationState {
            trains: layout
                .trains
                .keys()
                .map(|&id| (id, TrainState::default()))
                .collect(),
            locks: BTreeMap::new(),
        }
    }

    pub fn train(&self, id: TrainID) -> Option<&TrainState> {
        self.trains.get(&id)
    }

    /// Every track a train holds in the lock table.
    pub fn holdings(&self, train: TrainID) -> BTreeSet<TrackID> {
        self.locks
            .iter()
            .filter(|(_, holder)| **holder == train)
            .map(|(track, _)| *track)
            .collect()
    }

    /// The one mutation path: a mechanical update that needs no knowledge of
    /// simulation logic.
    pub fn apply(&mut self, event: &StateEvent) -> Result<(), ApplyError> {
        match event {
            StateEvent::PlaceTrain { train, block } => {
                let state = self.train_mut(*train)?;
                if !state.legs.is_empty() {
                    return Err(ApplyError::QueueNotEmpty(*train));
                }
                state.block = Some(*block);
            }
            StateEvent::AppendLegs { train, legs } => {
                let state = self.train_mut(*train)?;
                let mut root = state
                    .plan_root()
                    .ok_or(ApplyError::TrainNotPlaced(*train))?;
                for leg in legs {
                    if leg.start_logical_block_id() != root {
                        return Err(ApplyError::LegDoesNotContinue(*train));
                    }
                    root = leg.target_logical_block_id();
                }
                state.legs.extend(legs.iter().cloned());
                if state.progress.is_none() && !state.legs.is_empty() {
                    state.progress = Some(LegProgress::start());
                }
            }
            StateEvent::TrainMarkerHit {
                train,
                marker_index,
            } => {
                let state = self.train_mut(*train)?;
                let front = state.legs.front().ok_or(ApplyError::NoFrontLeg(*train))?;
                let progress = state
                    .progress
                    .as_mut()
                    .ok_or(ApplyError::NoFrontLeg(*train))?;
                if *marker_index != progress.marker_index + 1
                    || *marker_index >= front.markers.len()
                {
                    return Err(ApplyError::MarkerIndexNotNext(*train));
                }
                progress.marker_index = *marker_index;
            }
            StateEvent::CompleteLeg { train } => {
                let state = self.train_mut(*train)?;
                let front = state.legs.front().ok_or(ApplyError::NoFrontLeg(*train))?;
                let progress = state
                    .progress
                    .as_ref()
                    .ok_or(ApplyError::NoFrontLeg(*train))?;
                if !progress.has_completed(front) {
                    return Err(ApplyError::LegNotComplete(*train));
                }
                let leg = state.legs.pop_front().expect("front leg exists");
                state.block = Some(leg.target_logical_block_id());
                state.progress = (!state.legs.is_empty()).then(LegProgress::start);
            }
            StateEvent::LockAcquired { track, train } => {
                if let Some(holder) = self.locks.get(track).copied()
                    && holder != *train
                {
                    return Err(ApplyError::TrackHeldByOther {
                        track: *track,
                        by: holder,
                    });
                }
                self.locks.insert(*track, *train);
            }
            StateEvent::LockReleased { track } => {
                self.locks
                    .remove(track)
                    .ok_or(ApplyError::TrackNotHeld(*track))?;
            }
        }
        Ok(())
    }

    fn train_mut(&mut self, id: TrainID) -> Result<&mut TrainState, ApplyError> {
        self.trains.get_mut(&id).ok_or(ApplyError::UnknownTrain(id))
    }
}
