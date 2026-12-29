use serde::{Deserialize, Serialize};

use crate::primitives::{HubID, Port};
use crate::time::Duration;

/// A hub's entry in the layout. What the hub does follows from what is bound
/// to it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubData {
    /// The Bluetooth name the hub is discovered by.
    pub name: String,
}

/// Where a part, a motor or a sensor, is plugged in: one port of one hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Binding {
    pub hub: HubID,
    pub port: Port,
}

/// A pulse motor's entry in the layout: a motor beside the track that is
/// powered briefly to throw something over. Which of its two states it is in
/// is control state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PulseMotorData {
    pub name: String,
    pub binding: Option<Binding>,
    /// Whether the motor is mounted the other way round, which swaps its two
    /// states. No switch entry's mapping changes with it.
    pub inverted: bool,
    #[cfg_attr(feature = "ts", ts(type = "{ secs: number, nanos: number }"))]
    pub pulse_length: Duration,
    /// The duty of a pulse, in percent.
    pub pulse_strength: u8,
}

impl PulseMotorData {
    /// A pulse motor as it is first made: plugged in nowhere, with a pulse
    /// that throws a switch.
    pub fn unbound(name: String) -> PulseMotorData {
        PulseMotorData {
            name,
            binding: None,
            inverted: false,
            pulse_length: Duration::from_millis(200),
            pulse_strength: 80,
        }
    }
}
