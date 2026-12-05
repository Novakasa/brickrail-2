//! Layout changes: the primitive changes to one entry of one of the layout's
//! collections, and the one function that applies them. A layout together
//! with `Layout::apply` is a layout mirror. See `docs/design/editing.md`.

use serde::{Deserialize, Serialize};

use super::Layout;
use super::block::BlockData;
use super::destination::Destination;
use super::marker::MarkerData;
use super::strategy::Strategy;
use super::train::TrainData;
use crate::primitives::{BlockID, DestinationID, StrategyID, TrackConnectionID, TrackID, TrainID};

/// A primitive change to one entry of one collection. A change carries both
/// the previous and the next value, so each has an inverse that is itself a
/// change. Layout changes are the only way the layout changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LayoutChange {
    AddTrack(TrackID),
    RemoveTrack(TrackID),
    AddConnection(TrackConnectionID),
    RemoveConnection(TrackConnectionID),
    SetMarker {
        track: TrackID,
        from: Option<MarkerData>,
        to: Option<MarkerData>,
    },
    SetBlock {
        block: BlockID,
        from: Option<BlockData>,
        to: Option<BlockData>,
    },
    SetTrain {
        train: TrainID,
        from: Option<TrainData>,
        to: Option<TrainData>,
    },
    SetDestination {
        destination: DestinationID,
        from: Option<Destination>,
        to: Option<Destination>,
    },
    SetStrategy {
        strategy: StrategyID,
        from: Option<Strategy>,
        to: Option<Strategy>,
    },
}

impl LayoutChange {
    /// The change that undoes this one.
    pub fn inverse(&self) -> LayoutChange {
        match self {
            LayoutChange::AddTrack(track) => LayoutChange::RemoveTrack(*track),
            LayoutChange::RemoveTrack(track) => LayoutChange::AddTrack(*track),
            LayoutChange::AddConnection(conn) => LayoutChange::RemoveConnection(*conn),
            LayoutChange::RemoveConnection(conn) => LayoutChange::AddConnection(*conn),
            LayoutChange::SetMarker { track, from, to } => LayoutChange::SetMarker {
                track: *track,
                from: to.clone(),
                to: from.clone(),
            },
            LayoutChange::SetBlock { block, from, to } => LayoutChange::SetBlock {
                block: *block,
                from: to.clone(),
                to: from.clone(),
            },
            LayoutChange::SetTrain { train, from, to } => LayoutChange::SetTrain {
                train: *train,
                from: to.clone(),
                to: from.clone(),
            },
            LayoutChange::SetDestination {
                destination,
                from,
                to,
            } => LayoutChange::SetDestination {
                destination: *destination,
                from: to.clone(),
                to: from.clone(),
            },
            LayoutChange::SetStrategy { strategy, from, to } => LayoutChange::SetStrategy {
                strategy: *strategy,
                from: to.clone(),
                to: from.clone(),
            },
        }
    }

    /// The inverses of `changes`, in the order that undoes them.
    pub fn inverses(changes: &[LayoutChange]) -> Vec<LayoutChange> {
        changes.iter().rev().map(LayoutChange::inverse).collect()
    }
}

/// A change that does not fit the layout it is applied to: the mirror has
/// fallen out of step with the editor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApplyError {
    TrackExists(TrackID),
    UnknownTrack(TrackID),
    ConnectionExists(TrackConnectionID),
    UnknownConnection(TrackConnectionID),
    /// The marker on the track is not the change's `from`.
    MarkerMismatch(TrackID),
    /// The block entry is not the change's `from`.
    BlockMismatch(BlockID),
    /// The train entry is not the change's `from`.
    TrainMismatch(TrainID),
    /// The destination entry is not the change's `from`.
    DestinationMismatch(DestinationID),
    /// The strategy entry is not the change's `from`.
    StrategyMismatch(StrategyID),
}

impl Layout {
    /// The one mutation path of a mirror: a mechanical update that checks
    /// only that the change fits the entry it names. Validity across
    /// collections is the resolver's business. On an error nothing has
    /// changed.
    pub fn apply(&mut self, change: &LayoutChange) -> Result<(), ApplyError> {
        match change {
            LayoutChange::AddTrack(track) => {
                if !self.tracks.insert(*track) {
                    return Err(ApplyError::TrackExists(*track));
                }
            }
            LayoutChange::RemoveTrack(track) => {
                if !self.tracks.remove(track) {
                    return Err(ApplyError::UnknownTrack(*track));
                }
            }
            LayoutChange::AddConnection(conn) => {
                if !self.connections.insert(*conn) {
                    return Err(ApplyError::ConnectionExists(*conn));
                }
            }
            LayoutChange::RemoveConnection(conn) => {
                if !self.connections.remove(conn) {
                    return Err(ApplyError::UnknownConnection(*conn));
                }
            }
            LayoutChange::SetMarker { track, from, to } => {
                if self.markers.get(track) != from.as_ref() {
                    return Err(ApplyError::MarkerMismatch(*track));
                }
                set_entry(&mut self.markers, *track, to.clone());
            }
            LayoutChange::SetBlock { block, from, to } => {
                if self.blocks.get(block) != from.as_ref() {
                    return Err(ApplyError::BlockMismatch(*block));
                }
                set_entry(&mut self.blocks, *block, to.clone());
            }
            LayoutChange::SetTrain { train, from, to } => {
                if self.trains.get(train) != from.as_ref() {
                    return Err(ApplyError::TrainMismatch(*train));
                }
                set_entry(&mut self.trains, *train, to.clone());
            }
            LayoutChange::SetDestination {
                destination,
                from,
                to,
            } => {
                if self.destinations.get(destination) != from.as_ref() {
                    return Err(ApplyError::DestinationMismatch(*destination));
                }
                set_entry(&mut self.destinations, *destination, to.clone());
            }
            LayoutChange::SetStrategy { strategy, from, to } => {
                if self.strategies.get(strategy) != from.as_ref() {
                    return Err(ApplyError::StrategyMismatch(*strategy));
                }
                set_entry(&mut self.strategies, *strategy, to.clone());
            }
        }
        Ok(())
    }

    /// Applies `changes` in order. Stops at the first that does not fit;
    /// the changes before it stay applied.
    pub fn apply_all(&mut self, changes: &[LayoutChange]) -> Result<(), ApplyError> {
        changes.iter().try_for_each(|change| self.apply(change))
    }

    /// The layout as it would be after `changes`: a preview. This layout is
    /// untouched.
    pub fn preview(&self, changes: &[LayoutChange]) -> Result<Layout, ApplyError> {
        let mut copy = self.clone();
        copy.apply_all(changes)?;
        Ok(copy)
    }
}

fn set_entry<K: Ord, V>(map: &mut std::collections::BTreeMap<K, V>, key: K, value: Option<V>) {
    match value {
        Some(value) => {
            map.insert(key, value);
        }
        None => {
            map.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::MarkerColor;
    use crate::testing::ew;

    #[test]
    fn inverse_of_inverse_is_identity() {
        let changes = [
            LayoutChange::AddTrack(ew(0, 0)),
            LayoutChange::RemoveConnection(ew(0, 0).get_connection_to(ew(1, 0)).unwrap()),
            LayoutChange::SetMarker {
                track: ew(0, 0),
                from: None,
                to: Some(MarkerData {
                    color: MarkerColor::Red,
                }),
            },
        ];
        for change in changes {
            assert_eq!(change.inverse().inverse(), change);
        }
    }

    #[test]
    fn apply_rejects_a_change_that_does_not_fit() {
        let mut layout = Layout::default();
        assert_eq!(
            layout.apply(&LayoutChange::RemoveTrack(ew(0, 0))),
            Err(ApplyError::UnknownTrack(ew(0, 0)))
        );
        layout.apply(&LayoutChange::AddTrack(ew(0, 0))).unwrap();
        assert_eq!(
            layout.apply(&LayoutChange::AddTrack(ew(0, 0))),
            Err(ApplyError::TrackExists(ew(0, 0)))
        );
        assert_eq!(
            layout.apply(&LayoutChange::SetMarker {
                track: ew(0, 0),
                from: Some(MarkerData::default()),
                to: None,
            }),
            Err(ApplyError::MarkerMismatch(ew(0, 0)))
        );
        assert!(layout.markers.is_empty());
    }
}
