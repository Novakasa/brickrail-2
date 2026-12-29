//! Layout changes: the primitive changes to one entry of one of the layout's
//! collections or to its default strategy, and the one function that applies
//! them. A layout together
//! with `Layout::apply_change` is a layout mirror. See `docs/design/editing.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Layout;
use super::block::BlockData;
use super::destination::Destination;
use super::hub::{HubData, PulseMotorData};
use super::marker::MarkerData;
use super::strategy::Strategy;
use super::switch::SwitchData;
use super::train::TrainData;
use crate::primitives::{
    BlockID, DestinationID, DirectedTrackID, HubID, PulseMotorID, StrategyID, SwitchID,
    TrackConnectionID, TrackID, TrainID,
};

/// One entry of a keyed collection set from a previous value to a next one;
/// `None` is no entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SetEntry<K, V> {
    pub id: K,
    pub from: Option<V>,
    pub to: Option<V>,
}

impl<K: Copy, V: Clone> SetEntry<K, V> {
    fn inverse(&self) -> Self {
        SetEntry {
            id: self.id,
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

/// The value type of one of the layout's keyed collections: ties it to its
/// id type, its map in the layout and its change variant, so that setting an
/// entry is written once for all of them.
pub trait LayoutEntry: Clone + PartialEq {
    type Id: Ord + Copy;
    fn collection(layout: &Layout) -> &BTreeMap<Self::Id, Self>;
    fn collection_mut(layout: &mut Layout) -> &mut BTreeMap<Self::Id, Self>;
    fn change_for(set: SetEntry<Self::Id, Self>) -> LayoutChange;
    fn mismatch_error(id: Self::Id) -> LayoutChangeError;
}

macro_rules! entry {
    ($value:ty, $id:ty, $field:ident, $change:ident, $mismatch:ident) => {
        impl LayoutEntry for $value {
            type Id = $id;
            fn collection(layout: &Layout) -> &BTreeMap<$id, Self> {
                &layout.$field
            }
            fn collection_mut(layout: &mut Layout) -> &mut BTreeMap<$id, Self> {
                &mut layout.$field
            }
            fn change_for(set: SetEntry<$id, Self>) -> LayoutChange {
                LayoutChange::$change(set)
            }
            fn mismatch_error(id: $id) -> LayoutChangeError {
                LayoutChangeError::$mismatch(id)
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
entry!(HubData, HubID, hubs, SetHub, HubMismatch);
entry!(
    PulseMotorData,
    PulseMotorID,
    pulse_motors,
    SetPulseMotor,
    PulseMotorMismatch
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
    SetSwitch(SetEntry<SwitchID, SwitchData>),
    SetMarker(SetEntry<TrackID, MarkerData>),
    /// A directed track becomes one no train travels along.
    ProhibitDirection(DirectedTrackID),
    /// A prohibited direction becomes one trains travel along again.
    AllowDirection(DirectedTrackID),
    SetBlock(SetEntry<BlockID, BlockData>),
    SetTrain(SetEntry<TrainID, TrainData>),
    SetDestination(SetEntry<DestinationID, Destination>),
    SetStrategy(SetEntry<StrategyID, Strategy>),
    SetHub(SetEntry<HubID, HubData>),
    SetPulseMotor(SetEntry<PulseMotorID, PulseMotorData>),
    /// The layout's default strategy set from a previous value to a next
    /// one; `None` is no default.
    SetDefaultStrategy {
        from: Option<StrategyID>,
        to: Option<StrategyID>,
    },
}

impl LayoutChange {
    /// Whether the change is to the track itself: tracks, connections,
    /// switches, markers, prohibited directions or blocks, which the leg
    /// graph is built on. Trains,
    /// destinations, strategies, hubs and pulse motors are not.
    pub fn is_structural(&self) -> bool {
        match self {
            LayoutChange::AddTrack(_)
            | LayoutChange::RemoveTrack(_)
            | LayoutChange::AddConnection(_)
            | LayoutChange::RemoveConnection(_)
            | LayoutChange::SetSwitch(_)
            | LayoutChange::SetMarker(_)
            | LayoutChange::ProhibitDirection(_)
            | LayoutChange::AllowDirection(_)
            | LayoutChange::SetBlock(_) => true,
            LayoutChange::SetTrain(_)
            | LayoutChange::SetDestination(_)
            | LayoutChange::SetStrategy(_)
            | LayoutChange::SetHub(_)
            | LayoutChange::SetPulseMotor(_)
            | LayoutChange::SetDefaultStrategy { .. } => false,
        }
    }

    /// The change that undoes this one.
    pub fn inverse(&self) -> LayoutChange {
        match self {
            LayoutChange::AddTrack(track) => LayoutChange::RemoveTrack(*track),
            LayoutChange::RemoveTrack(track) => LayoutChange::AddTrack(*track),
            LayoutChange::AddConnection(connection) => LayoutChange::RemoveConnection(*connection),
            LayoutChange::RemoveConnection(connection) => LayoutChange::AddConnection(*connection),
            LayoutChange::SetSwitch(set) => LayoutChange::SetSwitch(set.inverse()),
            LayoutChange::SetMarker(set) => LayoutChange::SetMarker(set.inverse()),
            LayoutChange::ProhibitDirection(directed_track) => {
                LayoutChange::AllowDirection(*directed_track)
            }
            LayoutChange::AllowDirection(directed_track) => {
                LayoutChange::ProhibitDirection(*directed_track)
            }
            LayoutChange::SetBlock(set) => LayoutChange::SetBlock(set.inverse()),
            LayoutChange::SetTrain(set) => LayoutChange::SetTrain(set.inverse()),
            LayoutChange::SetDestination(set) => LayoutChange::SetDestination(set.inverse()),
            LayoutChange::SetStrategy(set) => LayoutChange::SetStrategy(set.inverse()),
            LayoutChange::SetHub(set) => LayoutChange::SetHub(set.inverse()),
            LayoutChange::SetPulseMotor(set) => LayoutChange::SetPulseMotor(set.inverse()),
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
pub enum LayoutChangeError {
    TrackExists(TrackID),
    UnknownTrack(TrackID),
    ConnectionExists(TrackConnectionID),
    UnknownConnection(TrackConnectionID),
    /// The switch entry is not the change's `from`.
    SwitchMismatch(SwitchID),
    /// The marker on the track is not the change's `from`.
    MarkerMismatch(TrackID),
    DirectionAlreadyProhibited(DirectedTrackID),
    DirectionNotProhibited(DirectedTrackID),
    /// The block entry is not the change's `from`.
    BlockMismatch(BlockID),
    /// The train entry is not the change's `from`.
    TrainMismatch(TrainID),
    /// The destination entry is not the change's `from`.
    DestinationMismatch(DestinationID),
    /// The strategy entry is not the change's `from`.
    StrategyMismatch(StrategyID),
    /// The hub entry is not the change's `from`.
    HubMismatch(HubID),
    /// The pulse motor entry is not the change's `from`.
    PulseMotorMismatch(PulseMotorID),
    /// The default strategy is not the change's `from`.
    DefaultStrategyMismatch,
}

impl Layout {
    /// The one mutation path of a mirror: a mechanical update that checks
    /// only that the change fits the entry it names. Validity across
    /// collections is the resolver's business. On an error nothing has
    /// changed.
    pub fn apply_change(&mut self, change: &LayoutChange) -> Result<(), LayoutChangeError> {
        match change {
            LayoutChange::AddTrack(track) => {
                if !self.tracks.insert(*track) {
                    return Err(LayoutChangeError::TrackExists(*track));
                }
            }
            LayoutChange::RemoveTrack(track) => {
                if !self.tracks.remove(track) {
                    return Err(LayoutChangeError::UnknownTrack(*track));
                }
            }
            LayoutChange::AddConnection(connection) => {
                if !self.connections.insert(*connection) {
                    return Err(LayoutChangeError::ConnectionExists(*connection));
                }
            }
            LayoutChange::RemoveConnection(connection) => {
                if !self.connections.remove(connection) {
                    return Err(LayoutChangeError::UnknownConnection(*connection));
                }
            }
            LayoutChange::SetSwitch(set) => self.apply_set_entry(set)?,
            LayoutChange::SetMarker(set) => self.apply_set_entry(set)?,
            LayoutChange::ProhibitDirection(directed_track) => {
                if !self.prohibited_directions.insert(*directed_track) {
                    return Err(LayoutChangeError::DirectionAlreadyProhibited(
                        *directed_track,
                    ));
                }
            }
            LayoutChange::AllowDirection(directed_track) => {
                if !self.prohibited_directions.remove(directed_track) {
                    return Err(LayoutChangeError::DirectionNotProhibited(*directed_track));
                }
            }
            LayoutChange::SetBlock(set) => self.apply_set_entry(set)?,
            LayoutChange::SetTrain(set) => self.apply_set_entry(set)?,
            LayoutChange::SetDestination(set) => self.apply_set_entry(set)?,
            LayoutChange::SetStrategy(set) => self.apply_set_entry(set)?,
            LayoutChange::SetHub(set) => self.apply_set_entry(set)?,
            LayoutChange::SetPulseMotor(set) => self.apply_set_entry(set)?,
            LayoutChange::SetDefaultStrategy { from, to } => {
                if self.default_strategy != *from {
                    return Err(LayoutChangeError::DefaultStrategyMismatch);
                }
                self.default_strategy = *to;
            }
        }
        Ok(())
    }

    fn apply_set_entry<E: LayoutEntry>(
        &mut self,
        set: &SetEntry<E::Id, E>,
    ) -> Result<(), LayoutChangeError> {
        let collection = E::collection_mut(self);
        if collection.get(&set.id) != set.from.as_ref() {
            return Err(E::mismatch_error(set.id));
        }
        match &set.to {
            Some(value) => collection.insert(set.id, value.clone()),
            None => collection.remove(&set.id),
        };
        Ok(())
    }

    /// Applies `changes` in order. Stops at the first that does not fit;
    /// the changes before it stay applied.
    pub fn apply_changes(&mut self, changes: &[LayoutChange]) -> Result<(), LayoutChangeError> {
        changes
            .iter()
            .try_for_each(|change| self.apply_change(change))
    }

    /// The layout as it would be after `changes`: a preview. This layout is
    /// untouched.
    pub fn preview(&self, changes: &[LayoutChange]) -> Result<Layout, LayoutChangeError> {
        let mut copy = self.clone();
        copy.apply_changes(changes)?;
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
            LayoutChange::SetMarker(SetEntry {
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
            layout.apply_change(&LayoutChange::RemoveTrack(ew(0, 0))),
            Err(LayoutChangeError::UnknownTrack(ew(0, 0)))
        );
        layout
            .apply_change(&LayoutChange::AddTrack(ew(0, 0)))
            .unwrap();
        assert_eq!(
            layout.apply_change(&LayoutChange::AddTrack(ew(0, 0))),
            Err(LayoutChangeError::TrackExists(ew(0, 0)))
        );
        assert_eq!(
            layout.apply_change(&LayoutChange::SetMarker(SetEntry {
                id: ew(0, 0),
                from: Some(MarkerData::default()),
                to: None,
            })),
            Err(LayoutChangeError::MarkerMismatch(ew(0, 0)))
        );
        assert!(layout.markers.is_empty());
    }
}
