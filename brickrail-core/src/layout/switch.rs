use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::primitives::{PulseMotorID, PulseState, TrackConnectionID};

/// A switch's configuration in the layout: the slots for the pulse motors
/// that move it and the states they are in for each branch. A switch is
/// identified by the track end its branches leave from and exists exactly
/// while that end has several connections; which branch it is set to
/// follows from the states of its pulse motors, which are control state.
///
/// A switch with two branches needs one slot and one with three needs two,
/// but the entry may fall short of its switch: a branch without a mapping
/// cannot be set, and neither can a switch with an empty slot.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SwitchData {
    /// The slots for the pulse motors that move the switch, in the order
    /// the mappings give their states. A slot is empty until a pulse motor
    /// is put in it. A pulse motor is in one slot of a switch at most, and
    /// may be in slots of several switches.
    #[serde(default)]
    pub pulse_motor_slots: Vec<Option<PulseMotorID>>,
    /// At most one mapping for each branch, ordered by branch, and none
    /// while the entry has no slot.
    #[serde(default)]
    pub branch_mappings: Vec<BranchMapping>,
}

/// The state the pulse motor of each of a switch's slots is in when the
/// switch is set to one of its branches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BranchMapping {
    pub branch: TrackConnectionID,
    /// A state for every slot of the switch, in the slots' order.
    pub slot_states: Vec<PulseState>,
}

impl SwitchData {
    /// The entry with its mappings ordered by branch, as it is stored.
    pub fn with_mappings_in_branch_order(mut self) -> SwitchData {
        self.branch_mappings.sort_by_key(|mapping| mapping.branch);
        self
    }

    /// The pulse motors in the entry's slots.
    pub fn pulse_motors(&self) -> impl Iterator<Item = PulseMotorID> + '_ {
        self.pulse_motor_slots.iter().flatten().copied()
    }

    /// The entry with the slot of a pulse motor empty. Its mappings stay.
    pub fn without_pulse_motor(mut self, pulse_motor: PulseMotorID) -> SwitchData {
        for slot in &mut self.pulse_motor_slots {
            slot.take_if(|held| *held == pulse_motor);
        }
        self
    }

    /// The entry without one of its slots, in its list and in every
    /// mapping. A mapping the remaining states no longer tell from another
    /// goes too, and so does every mapping with the last slot.
    pub fn without_slot(mut self, slot_number: usize) -> SwitchData {
        if slot_number >= self.pulse_motor_slots.len() {
            return self;
        }
        self.pulse_motor_slots.remove(slot_number);
        for mapping in &mut self.branch_mappings {
            if slot_number < mapping.slot_states.len() {
                mapping.slot_states.remove(slot_number);
            }
        }
        let mappings_before = self.branch_mappings.clone();
        self.branch_mappings.retain(|mapping| {
            let mapped_alike = mappings_before
                .iter()
                .filter(|other| other.slot_states == mapping.slot_states);
            mapped_alike.count() == 1 && !mapping.slot_states.is_empty()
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

/// The state each pulse motor is known to be in. A pulse motor with no
/// entry is unknown: pulse motors give no feedback, so only a state that was
/// set is known.
pub type PulseMotorStates = BTreeMap<PulseMotorID, PulseState>;
