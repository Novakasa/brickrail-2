//! Persistent state: what the session knows of the table from one run to the
//! next that the layout does not say. See "Layout, state and modes" in
//! `docs/design/architecture.md`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::layout::switch::PulseMotorStates;
use crate::primitives::{LogicalBlockID, TrainID};
use crate::simulation::Notice;

/// Where each train stands, the state of each pulse motor, the notices about the
/// table that stand and whether the layout is virtual only. A cache: a
/// record that no longer fits the layout is ignored when control begins.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub struct PersistentState {
    /// The position block of each train on the track.
    pub trains: BTreeMap<TrainID, LogicalBlockID>,
    /// The state each pulse motor was last set to.
    #[serde(default)]
    pub pulse_motors: PulseMotorStates,
    /// Whether the layout is detached from the hardware on the table: control
    /// then drives no hub.
    #[serde(default)]
    pub layout_is_virtual_only: bool,
    /// The notices that outlive a run and have not been dismissed, such as
    /// a train whose position is unverified after an emergency stop.
    #[serde(default)]
    pub notices: BTreeSet<Notice>,
}
