//! The transport: what the hardware component asks of the radio and what it
//! hears back. A host carries out each request and feeds in each event; the
//! bytes mean nothing to it. See "The hardware component" in
//! `docs/design/hubs.md`.

use serde::{Deserialize, Serialize};

/// Hardware component → transport. A hub is named by its Bluetooth name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TransportRequest {
    /// Look for the hub until it is found or `StopFinding` arrives. Looking
    /// does not fail.
    Find {
        hub: String,
    },
    StopFinding {
        hub: String,
    },
    /// Connect to a hub that was found. Answered by `Connected` or
    /// `Disconnected`.
    Connect {
        hub: String,
    },
    /// Write to the hub's command characteristic. Answered by `WriteAccepted`
    /// or `WriteRejected`; the component sends no second write to the hub
    /// before the answer.
    Write {
        hub: String,
        bytes: Vec<u8>,
    },
    /// Answered by `Disconnected`.
    Disconnect {
        hub: String,
    },
    /// Tell of every hub heard advertising, each once, until
    /// `StopDiscovering` arrives.
    Discover,
    StopDiscovering,
}

/// Transport → hardware component.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TransportEvent {
    Found {
        hub: String,
    },
    Connected {
        hub: String,
        info: HubInfo,
    },
    WriteAccepted {
        hub: String,
    },
    WriteRejected {
        hub: String,
    },
    /// A notification from the hub's event characteristic.
    Notification {
        hub: String,
        bytes: Vec<u8>,
    },
    /// The connection ended or could not be made, whoever caused it, and the
    /// radio has let go of the hub.
    Disconnected {
        hub: String,
    },
    /// A hub was heard advertising while the transport discovers.
    Discovered {
        hub: String,
    },
}

impl TransportEvent {
    pub fn hub(&self) -> &str {
        match self {
            TransportEvent::Found { hub }
            | TransportEvent::Connected { hub, .. }
            | TransportEvent::WriteAccepted { hub }
            | TransportEvent::WriteRejected { hub }
            | TransportEvent::Notification { hub, .. }
            | TransportEvent::Disconnected { hub }
            | TransportEvent::Discovered { hub } => hub,
        }
    }
}

/// What a hub says of itself on connecting, as the transport read it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubInfo {
    /// The firmware revision string, such as `4.1.3`.
    pub firmware: Vec<u8>,
    /// The software revision string, which is the version of the Pybricks
    /// profile, such as `1.7.0`.
    pub profile: Vec<u8>,
    /// The hub capabilities characteristic.
    pub capabilities: Vec<u8>,
}
