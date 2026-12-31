//! The hardware mirror: hardware state as any holder has it, with the one
//! function that applies a change of it. See "Hardware state" in
//! `docs/design/hubs.md`.

use std::collections::{BTreeMap, BTreeSet};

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

/// How far the download of a program to a hub is: how many of its writes
/// the hub has accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DownloadProgress {
    pub accepted_write_count: u32,
    pub write_count: u32,
}

/// The hubs every discovery since the layout was opened heard advertising,
/// by Bluetooth name, and whether a discovery goes on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubDiscovery {
    pub is_under_way: bool,
    pub discovered_hub_names: BTreeSet<String>,
}

/// One change of hardware state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HardwareStateChange {
    HubStatusChanged(HubStatusChange),
    /// The download to the hub is this far, or with `None` there is none
    /// whose progress is known.
    HubDownloadProgressed {
        hub: HubID,
        progress: Option<DownloadProgress>,
    },
    /// A discovery began. The hubs discovered before stay known.
    HubDiscoveryBegan,
    HubDiscovered {
        hub_name: String,
    },
    HubDiscoveryEnded,
}

/// The status of each hub, how far each download is, and what discovery
/// heard. A hub it holds nothing of is disconnected without a failure.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HardwareMirror {
    pub hubs: BTreeMap<HubID, HubStatus>,
    /// The progress of the download to each hub that writes one.
    pub download_progress: BTreeMap<HubID, DownloadProgress>,
    pub discovery: HubDiscovery,
}

impl HardwareMirror {
    pub fn apply_change(&mut self, change: &HardwareStateChange) {
        match change {
            HardwareStateChange::HubStatusChanged(change) => {
                if change.status == HubStatus::DISCONNECTED {
                    self.hubs.remove(&change.hub);
                } else {
                    self.hubs.insert(change.hub, change.status);
                }
            }
            HardwareStateChange::HubDownloadProgressed { hub, progress } => match progress {
                Some(progress) => {
                    self.download_progress.insert(*hub, *progress);
                }
                None => {
                    self.download_progress.remove(hub);
                }
            },
            HardwareStateChange::HubDiscoveryBegan => self.discovery.is_under_way = true,
            HardwareStateChange::HubDiscovered { hub_name } => {
                self.discovery.discovered_hub_names.insert(hub_name.clone());
            }
            HardwareStateChange::HubDiscoveryEnded => self.discovery.is_under_way = false,
        }
    }

    pub fn hub_status(&self, hub: HubID) -> HubStatus {
        self.hubs
            .get(&hub)
            .copied()
            .unwrap_or(HubStatus::DISCONNECTED)
    }
}
