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

/// Runtime state of one train. A train is either off the layout, standing
/// in its position block with nothing committed, or driving the front leg of
/// a non-empty queue. The shape makes the design's invariants structural:
/// progress exists exactly while a front leg does, and a driving train's
/// position block is its front leg's start block.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum TrainState {
    /// Not yet placed on the layout.
    #[default]
    NotPlaced,
    /// Standing still in its position block with an empty leg queue.
    Standing(LogicalBlockID),
    /// Executing `front`; `queued` holds the committed legs after it.
    Driving {
        front: RouteLeg,
        progress: LegProgress,
        queued: VecDeque<RouteLeg>,
    },
}

impl TrainState {
    /// The position block: the logical block the train last fully entered.
    pub fn block(&self) -> Option<LogicalBlockID> {
        match self {
            TrainState::NotPlaced => None,
            TrainState::Standing(block) => Some(*block),
            TrainState::Driving { front, .. } => Some(front.start_logical_block_id()),
        }
    }

    pub fn front_leg(&self) -> Option<&RouteLeg> {
        match self {
            TrainState::Driving { front, .. } => Some(front),
            _ => None,
        }
    }

    pub fn progress(&self) -> Option<&LegProgress> {
        match self {
            TrainState::Driving { progress, .. } => Some(progress),
            _ => None,
        }
    }

    /// Every committed leg, front first.
    pub fn legs(&self) -> impl Iterator<Item = &RouteLeg> {
        let (front, queued) = match self {
            TrainState::Driving { front, queued, .. } => (Some(front), Some(queued)),
            _ => (None, None),
        };
        front.into_iter().chain(queued.into_iter().flatten())
    }

    pub fn leg_count(&self) -> usize {
        match self {
            TrainState::Driving { queued, .. } => 1 + queued.len(),
            _ => 0,
        }
    }

    /// The target of the last queued leg, or the position block when the
    /// queue is empty: where the next appended leg must start.
    pub fn plan_root(&self) -> Option<LogicalBlockID> {
        match self {
            TrainState::NotPlaced => None,
            TrainState::Standing(block) => Some(*block),
            TrainState::Driving { front, queued, .. } => {
                Some(queued.back().unwrap_or(front).target_logical_block_id())
            }
        }
    }

    pub fn is_standing(&self) -> bool {
        matches!(self, TrainState::Standing(_))
    }

    pub fn is_driving(&self) -> bool {
        matches!(self, TrainState::Driving { .. })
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
    TrainDriving(TrainID),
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
                if state.is_driving() {
                    return Err(ApplyError::TrainDriving(*train));
                }
                *state = TrainState::Standing(*block);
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
                let mut legs = legs.iter().cloned();
                match state {
                    TrainState::Driving { queued, .. } => queued.extend(legs),
                    TrainState::Standing(_) => {
                        if let Some(front) = legs.next() {
                            *state = TrainState::Driving {
                                front,
                                progress: LegProgress::start(),
                                queued: legs.collect(),
                            };
                        }
                    }
                    TrainState::NotPlaced => return Err(ApplyError::TrainNotPlaced(*train)),
                }
            }
            StateEvent::TrainMarkerHit {
                train,
                marker_index,
            } => {
                let TrainState::Driving {
                    front, progress, ..
                } = self.train_mut(*train)?
                else {
                    return Err(ApplyError::NoFrontLeg(*train));
                };
                if *marker_index != progress.marker_index + 1
                    || *marker_index >= front.markers.len()
                {
                    return Err(ApplyError::MarkerIndexNotNext(*train));
                }
                progress.marker_index = *marker_index;
            }
            StateEvent::CompleteLeg { train } => {
                let state = self.train_mut(*train)?;
                let TrainState::Driving {
                    front, progress, ..
                } = &*state
                else {
                    return Err(ApplyError::NoFrontLeg(*train));
                };
                if !progress.has_completed(front) {
                    return Err(ApplyError::LegNotComplete(*train));
                }
                let TrainState::Driving {
                    front, mut queued, ..
                } = std::mem::take(state)
                else {
                    unreachable!("checked above");
                };
                *state = match queued.pop_front() {
                    Some(next) => TrainState::Driving {
                        front: next,
                        progress: LegProgress::start(),
                        queued,
                    },
                    None => TrainState::Standing(front.target_logical_block_id()),
                };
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
