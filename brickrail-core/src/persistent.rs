//! Persistent state: what is true on the table from one run to the next that
//! the layout does not say. See "Layout, state and modes" in
//! `docs/design/architecture.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::layout::switch::SwitchPositions;
use crate::primitives::{LogicalBlockID, TrainID};

/// Where each train stands and how each switch is set. A cache: a record
/// that no longer fits the layout is ignored when control begins.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub struct PersistentState {
    /// The position block of each train on the track.
    pub trains: BTreeMap<TrainID, LogicalBlockID>,
    /// The branch each switch that has been set is set to.
    pub switches: SwitchPositions,
}
