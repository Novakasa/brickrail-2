//! Layout changes: the primitive changes to one entry of one of the layout's
//! collections or to its default strategy, and the one function that applies
//! them. A layout together
//! with `Layout::apply` is a layout mirror. See `docs/design/editing.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Layout;
use super::block::BlockData;
use super::destination::Destination;
use super::marker::MarkerData;
use super::strategy::Strategy;
use super::switch::SwitchData;
use super::train::TrainData;
use crate::primitives::{
    BlockID, DestinationID, StrategyID, SwitchID, TrackConnectionID, TrackID, TrainID,
};

/// One entry of a keyed collection set from a previous value to a next one;
/// `None` is no entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Set<K, V> {
    pub id: K,
    pub from: Option<V>,
    pub to: Option<V>,
}

impl<K: Copy, V: Clone> Set<K, V> {
    fn inverse(&self) -> Self {
        Set {
            id: self.id,
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

/// The value type of one of the layout's keyed collections: ties it to its
/// id type, its map in the layout and its change variant, so that setting an
/// entry is written once for all of them.
pub trait Entry: Clone + PartialEq {
    type Id: Ord + Copy;
    fn map(layout: &Layout) -> &BTreeMap<Self::Id, Self>;
    fn map_mut(layout: &mut Layout) -> &mut BTreeMap<Self::Id, Self>;
    fn change(set: Set<Self::Id, Self>) -> LayoutChange;
    fn mismatch(id: Self::Id) -> ApplyError;
}

macro_rules! entry {
    ($value:ty, $id:ty, $field:ident, $change:ident, $mismatch:ident) => {
        impl Entry for $value {
            type Id = $id;
            fn map(layout: &Layout) -> &BTreeMap<$id, Self> {
                &layout.$field
            }
            fn map_mut(layout: &mut Layout) -> &mut BTreeMap<$id, Self> {
                &mut layout.$field
            }
            fn change(set: Set<$id, Self>) -> LayoutChange {
                LayoutChange::$change(set)
            }
            fn mismatch(id: $id) -> ApplyError {
                ApplyError::$mismatch(id)
            }
        }
    };
}

entry!(SwitchData, SwitchID, switches, SetSwitch, SwitchMismatch);
entry!(MarkerData, TrackID, markers, SetMarker, MarkerMismatch);
entry!(BlockData, BlockID, blocks, SetBlock, BlockMismatch);
entry!(TrainData, TrainID, trains, SetTrain, TrainMismatch);
entry!(
    Destination,
    DestinationID,
    destinations,
    SetDestination,
    DestinationMismatch
);
entry!(
    Strategy,
    StrategyID,
    strategies,
    SetStrategy,
    StrategyMismatch
);

/// A primitive change to one entry of one collection. A change carries both
/// the previous and the next value, so each has an inverse that is itself a
/// change. Layout changes are the only way the layout changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub enum LayoutChange {
    AddTrack(TrackID),
    RemoveTrack(TrackID),
    AddConnection(TrackConnectionID),
    RemoveConnection(TrackConnectionID),
    SetSwitch(Set<SwitchID, SwitchData>),
    SetMarker(Set<TrackID, MarkerData>),
    SetBlock(Set<BlockID, BlockData>),
    SetTrain(Set<TrainID, TrainData>),
    SetDestination(Set<DestinationID, Destination>),
    SetStrategy(Set<StrategyID, Strategy>),
    /// The layout's default strategy set from a previous value to a next
    /// one; `None` is no default.
    SetDefaultStrategy {
        from: Option<StrategyID>,
        to: Option<StrategyID>,
    },
}

impl LayoutChange {
    /// Whether the change is to the track itself: tracks, connections,
    /// switches, markers or blocks, which the leg graph is built on. Trains,
    /// destinations and strategies are not.
    pub fn is_structural(&self) -> bool {
        match self {
            LayoutChange::AddTrack(_)
            | LayoutChange::RemoveTrack(_)
            | LayoutChange::AddConnection(_)
            | LayoutChange::RemoveConnection(_)
            | LayoutChange::SetSwitch(_)
            | LayoutChange::SetMarker(_)
            | LayoutChange::SetBlock(_) => true,
            LayoutChange::SetTrain(_)
            | LayoutChange::SetDestination(_)
            | LayoutChange::SetStrategy(_)
            | LayoutChange::SetDefaultStrategy { .. } => false,
        }
    }

    /// The change that undoes this one.
    pub fn inverse(&self) -> LayoutChange {
        match self {
            LayoutChange::AddTrack(track) => LayoutChange::RemoveTrack(*track),
            LayoutChange::RemoveTrack(track) => LayoutChange::AddTrack(*track),
            LayoutChange::AddConnection(conn) => LayoutChange::RemoveConnection(*conn),
            LayoutChange::RemoveConnection(conn) => LayoutChange::AddConnection(*conn),
            LayoutChange::SetSwitch(set) => LayoutChange::SetSwitch(set.inverse()),
            LayoutChange::SetMarker(set) => LayoutChange::SetMarker(set.inverse()),
            LayoutChange::SetBlock(set) => LayoutChange::SetBlock(set.inverse()),
            LayoutChange::SetTrain(set) => LayoutChange::SetTrain(set.inverse()),
            LayoutChange::SetDestination(set) => LayoutChange::SetDestination(set.inverse()),
            LayoutChange::SetStrategy(set) => LayoutChange::SetStrategy(set.inverse()),
            LayoutChange::SetDefaultStrategy { from, to } => LayoutChange::SetDefaultStrategy {
                from: *to,
                to: *from,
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
    /// The switch entry is not the change's `from`.
    SwitchMismatch(SwitchID),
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
    /// The default strategy is not the change's `from`.
    DefaultStrategyMismatch,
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
            LayoutChange::SetSwitch(set) => self.apply_set(set)?,
            LayoutChange::SetMarker(set) => self.apply_set(set)?,
            LayoutChange::SetBlock(set) => self.apply_set(set)?,
            LayoutChange::SetTrain(set) => self.apply_set(set)?,
            LayoutChange::SetDestination(set) => self.apply_set(set)?,
            LayoutChange::SetStrategy(set) => self.apply_set(set)?,
            LayoutChange::SetDefaultStrategy { from, to } => {
                if self.default_strategy != *from {
                    return Err(ApplyError::DefaultStrategyMismatch);
                }
                self.default_strategy = *to;
            }
        }
        Ok(())
    }

    fn apply_set<E: Entry>(&mut self, set: &Set<E::Id, E>) -> Result<(), ApplyError> {
        let map = E::map_mut(self);
        if map.get(&set.id) != set.from.as_ref() {
            return Err(E::mismatch(set.id));
        }
        match &set.to {
            Some(value) => map.insert(set.id, value.clone()),
            None => map.remove(&set.id),
        };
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
            LayoutChange::SetMarker(Set {
                id: ew(0, 0),
                from: None,
                to: Some(MarkerData {
                    color: MarkerColor::Red,
                }),
            }),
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
            layout.apply(&LayoutChange::SetMarker(Set {
                id: ew(0, 0),
                from: Some(MarkerData::default()),
                to: None,
            })),
            Err(ApplyError::MarkerMismatch(ew(0, 0)))
        );
        assert!(layout.markers.is_empty());
    }
}
