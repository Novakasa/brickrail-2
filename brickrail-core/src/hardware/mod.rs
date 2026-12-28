//! The hardware component: the hardware as the core sees it. It owns hardware
//! state and speaks the hub protocol; bytes and time go in, bytes come out.
//! See `docs/design/hubs.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::time::Time;

pub mod link;
pub mod pilot;
pub mod programs;
pub mod puppet;
pub mod pybricks;
pub mod transport;

use link::HubLink;
pub use link::{HubFailure, HubState};
use programs::HubProgram;
use transport::{TransportEvent, TransportRequest};

/// What the user asks of a hub. Valid in edit mode and in control mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HubCommand {
    /// Connect the hub and bring it to ready. `download_recorded` is the
    /// host's record of whether this component downloaded a program to the hub:
    /// a program is started only then.
    Connect {
        hub: String,
        download_recorded: bool,
    },
    Disconnect {
        hub: String,
    },
}

/// Something that reaches the hardware component from outside. Every input
/// carries the current time beside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareInput {
    Command(HubCommand),
    Transport(TransportEvent),
    /// Nothing happened but time.
    AdvanceTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareOutput {
    /// For the transport to carry out.
    Transport(TransportRequest),
    /// Hardware state changed: the hub is now in this state.
    State {
        hub: String,
        state: HubState,
        failure: Option<HubFailure>,
    },
    /// A download to the hub completed, for the host's record.
    Downloaded { hub: String },
    /// A line the hub's program printed, or a remark on the hub.
    Log { hub: String, line: String },
}

/// Why an input was not carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareRejection {
    /// The component holds no hub of that name.
    UnknownHub,
}

/// What one input produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HardwareOutcome {
    pub outputs: Vec<HardwareOutput>,
    pub reply: Result<(), HardwareRejection>,
    /// When the component next has something to do without an input. The
    /// host calls back with `AdvanceTime` then, or sooner.
    pub wake_at: Option<Time>,
}

/// The hubs of the open layout, each with its link.
#[derive(Debug, Default)]
pub struct Hardware {
    links: BTreeMap<String, HubLink>,
}

/// The state of each hub by its name and, where it became disconnected
/// unasked, why.
type HubStates = BTreeMap<String, (HubState, Option<HubFailure>)>;

impl Hardware {
    pub fn new() -> Hardware {
        Hardware::default()
    }

    /// Holds a hub of this name, running `program` with `config`. Until the
    /// layout holds hubs and bindings, this stands in for deriving both from
    /// them. A hub already held keeps its connection and takes the
    /// configuration in place; its program does not change.
    pub fn set_hub(
        &mut self,
        now: Time,
        hub_name: &str,
        program: &'static HubProgram,
        config: Vec<u8>,
    ) -> HardwareOutcome {
        let states_before = self.hub_states();
        match self.links.get_mut(hub_name) {
            Some(link) => {
                assert!(link.program() == program, "a held hub's program is fixed");
                link.set_config(config);
            }
            None => {
                let link = HubLink::new(hub_name.to_string(), program, config);
                self.links.insert(hub_name.to_string(), link);
            }
        }
        self.run_links_and_report_state_changes(now, states_before, vec![], Ok(()))
    }

    /// Lets go of a hub and forgets it.
    pub fn remove_hub(&mut self, now: Time, hub_name: &str) -> HardwareOutcome {
        let states_before = self.hub_states();
        let mut outputs = vec![];
        let reply = match self.links.remove(hub_name) {
            Some(mut link) => {
                if link.hub_state() != HubState::Disconnected {
                    link.disconnect(&mut outputs);
                    outputs.push(HardwareOutput::State {
                        hub: hub_name.to_string(),
                        state: HubState::Disconnected,
                        failure: None,
                    });
                }
                Ok(())
            }
            None => Err(HardwareRejection::UnknownHub),
        };
        self.run_links_and_report_state_changes(now, states_before, outputs, reply)
    }

    /// Sets the desired state of a hub, as its program's protocol encodes
    /// it.
    pub fn set_desired_state(
        &mut self,
        now: Time,
        hub_name: &str,
        desired_state: Vec<u8>,
    ) -> HardwareOutcome {
        let states_before = self.hub_states();
        let reply = self
            .link_mut(hub_name)
            .map(|link| link.set_desired_state(desired_state));
        self.run_links_and_report_state_changes(now, states_before, vec![], reply)
    }

    pub fn handle_input(&mut self, now: Time, input: HardwareInput) -> HardwareOutcome {
        let states_before = self.hub_states();
        let mut outputs = vec![];
        let reply = match input {
            HardwareInput::Command(HubCommand::Connect {
                hub,
                download_recorded,
            }) => self
                .link_mut(&hub)
                .map(|link| link.connect(download_recorded, &mut outputs)),
            HardwareInput::Command(HubCommand::Disconnect { hub }) => self
                .link_mut(&hub)
                .map(|link| link.disconnect(&mut outputs)),
            HardwareInput::Transport(event) => {
                // What the transport says of a hub no longer held is late.
                if let Some(link) = self.links.get_mut(event.hub()) {
                    link.handle_transport_event(now, event, &mut outputs);
                }
                Ok(())
            }
            HardwareInput::AdvanceTime => Ok(()),
        };
        self.run_links_and_report_state_changes(now, states_before, outputs, reply)
    }

    /// The state of a hub and, where it became disconnected unasked, why.
    pub fn hub_state(&self, hub_name: &str) -> Option<(HubState, Option<HubFailure>)> {
        self.links
            .get(hub_name)
            .map(|link| (link.hub_state(), link.failure()))
    }

    /// The report of a ready hub's latest status.
    pub fn latest_report(&self, hub_name: &str) -> Option<&[u8]> {
        self.links.get(hub_name)?.latest_report()
    }

    pub fn hub_names(&self) -> impl Iterator<Item = &str> {
        self.links.keys().map(String::as_str)
    }

    fn link_mut(&mut self, hub_name: &str) -> Result<&mut HubLink, HardwareRejection> {
        self.links
            .get_mut(hub_name)
            .ok_or(HardwareRejection::UnknownHub)
    }

    fn hub_states(&self) -> HubStates {
        self.links
            .iter()
            .map(|(hub_name, link)| (hub_name.clone(), (link.hub_state(), link.failure())))
            .collect()
    }

    /// Ends every input: lets each link run its timeouts and writes at the
    /// time, adds a `State` output for each hub whose state is no longer what
    /// it was before the input, and says when the component next wants to be
    /// woken.
    fn run_links_and_report_state_changes(
        &mut self,
        now: Time,
        states_before: HubStates,
        mut outputs: Vec<HardwareOutput>,
        reply: Result<(), HardwareRejection>,
    ) -> HardwareOutcome {
        for (hub_name, link) in &mut self.links {
            link.run_timeouts_and_writes(now, &mut outputs);
            let state_after = (link.hub_state(), link.failure());
            let state_before = states_before
                .get(hub_name)
                .copied()
                .unwrap_or((HubState::Disconnected, None));
            if state_after != state_before {
                outputs.push(HardwareOutput::State {
                    hub: hub_name.clone(),
                    state: state_after.0,
                    failure: state_after.1,
                });
            }
        }
        HardwareOutcome {
            outputs,
            reply,
            wake_at: self
                .links
                .values()
                .filter_map(HubLink::next_wake_time)
                .min(),
        }
    }
}
