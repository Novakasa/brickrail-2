//! The hardware mirror: hardware state as any holder has it, with the one
//! function that applies a change of it. See "Hardware state" in
//! `docs/design/hubs.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::hardware::link::{HubFailure, HubState};
use crate::primitives::HubID;

/// A hub's state and, where it became disconnected unasked, why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubStatus {
    pub state: HubState,
    pub failure: Option<HubFailure>,
}

impl HubStatus {
    pub const DISCONNECTED: HubStatus = HubStatus {
        state: HubState::Disconnected,
        failure: None,
    };
}

/// Hardware state changed: the hub now has this status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubStatusChange {
    pub hub: HubID,
    pub status: HubStatus,
}

/// The status of each hub. A hub it holds nothing of is disconnected
/// without a failure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HardwareMirror {
    pub hubs: BTreeMap<HubID, HubStatus>,
}

impl HardwareMirror {
    pub fn apply_hub_status_change(&mut self, change: &HubStatusChange) {
        if change.status == HubStatus::DISCONNECTED {
            self.hubs.remove(&change.hub);
        } else {
            self.hubs.insert(change.hub, change.status);
        }
    }

    pub fn hub_status(&self, hub: HubID) -> HubStatus {
        self.hubs
            .get(&hub)
            .copied()
            .unwrap_or(HubStatus::DISCONNECTED)
    }
}
