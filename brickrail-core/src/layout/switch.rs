use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::primitives::{PulseMotorID, PulseState, SwitchID, TrackConnectionID};

/// A switch's configuration in the layout: the pulse motors that move it and
/// the states they are in for each branch. A switch is identified by the
/// track end its branches leave from and exists exactly while that end has
/// several connections; which branch it is set to is control state.
///
/// A switch with two branches needs one pulse motor and one with three
/// needs two, but the entry may fall short of its switch: a branch without
/// a mapping cannot be set.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SwitchData {
    /// The pulse motors that move the switch. One pulse motor may move
    /// several switches.
    #[serde(default)]
    pub pulse_motors: BTreeSet<PulseMotorID>,
    /// At most one mapping for each branch, ordered by branch, and none
    /// while the entry lists no pulse motor.
    #[serde(default)]
    pub branch_mappings: Vec<BranchMapping>,
}

/// The state each of a switch's pulse motors is in when the switch is set to
/// one of its branches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BranchMapping {
    pub branch: TrackConnectionID,
    /// A state for every pulse motor of the switch, and for no other.
    pub pulse_motor_states: BTreeMap<PulseMotorID, PulseState>,
}

impl SwitchData {
    /// The entry with its mappings ordered by branch, as it is stored.
    pub fn with_mappings_in_branch_order(mut self) -> SwitchData {
        self.branch_mappings.sort_by_key(|mapping| mapping.branch);
        self
    }

    /// The entry without a pulse motor, in its list and in every mapping.
    /// A mapping the remaining states no longer tell from another goes too,
    /// and so does every mapping with the last pulse motor.
    pub fn without_pulse_motor(mut self, pulse_motor: PulseMotorID) -> SwitchData {
        self.pulse_motors.remove(&pulse_motor);
        for mapping in &mut self.branch_mappings {
            mapping.pulse_motor_states.remove(&pulse_motor);
        }
        let mappings_before = self.branch_mappings.clone();
        self.branch_mappings.retain(|mapping| {
            let mapped_alike = mappings_before
                .iter()
                .filter(|other| other.pulse_motor_states == mapping.pulse_motor_states);
            mapped_alike.count() == 1 && !mapping.pulse_motor_states.is_empty()
        });
        self
    }

    /// The entry without the mapping of a branch.
    pub fn without_branch(mut self, branch: TrackConnectionID) -> SwitchData {
        self.branch_mappings
            .retain(|mapping| mapping.branch != branch);
        self
    }
}

/// The branch each switch is set to. A switch with no entry, or with one
/// that is none of its branches, is at its default branch.
pub type SwitchPositions = BTreeMap<SwitchID, TrackConnectionID>;
