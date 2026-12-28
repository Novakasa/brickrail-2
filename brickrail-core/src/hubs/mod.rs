//! The hubs component: the hardware as the core sees it. It owns hardware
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

use link::Link;
pub use link::{Failure, HubState};
use programs::Program;
use transport::{TransportEvent, TransportRequest};

/// What the user asks of a hub. Valid in edit mode and in control mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HubCommand {
    /// Connect the hub and bring it to ready. `downloaded` is the host's
    /// record of whether this component downloaded a program to the hub: a
    /// program is started only then.
    Connect {
        hub: String,
        downloaded: bool,
    },
    Disconnect {
        hub: String,
    },
}

/// Something that reaches the hubs component from outside. Every input
/// carries the current time beside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Input {
    Command(HubCommand),
    Transport(TransportEvent),
    /// Nothing happened but time.
    Advance,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Output {
    /// For the transport to carry out.
    Transport(TransportRequest),
    /// Hardware state changed: the hub is now in this state.
    State {
        hub: String,
        state: HubState,
        failure: Option<Failure>,
    },
    /// A download to the hub completed, for the host's record.
    Downloaded { hub: String },
    /// A line the hub's program printed, or a remark on the hub.
    Log { hub: String, line: String },
}

/// Why an input was not carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rejection {
    /// The component holds no hub of that name.
    UnknownHub,
}

/// What one input produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub outputs: Vec<Output>,
    pub reply: Result<(), Rejection>,
    /// When the component next has something to do without an input. The
    /// host calls back with `Advance` then, or sooner.
    pub wake_at: Option<Time>,
}

/// The hubs of the open layout, each with its link.
#[derive(Debug, Default)]
pub struct Hubs {
    links: BTreeMap<String, Link>,
}

impl Hubs {
    pub fn new() -> Hubs {
        Hubs::default()
    }

    /// Holds a hub of this name, running `program` with `config`. Until the
    /// layout holds hubs and bindings, this stands in for deriving both from
    /// them. A hub already held keeps its connection and takes the
    /// configuration in place; its program does not change.
    pub fn set_hub(
        &mut self,
        now: Time,
        hub: &str,
        program: &'static Program,
        config: Vec<u8>,
    ) -> Outcome {
        self.step(now, |links, _| {
            match links.get_mut(hub) {
                Some(link) => {
                    assert!(link.program() == program, "a held hub's program is fixed");
                    link.set_config(config);
                }
                None => {
                    links.insert(hub.to_string(), Link::new(hub.to_string(), program, config));
                }
            }
            Ok(())
        })
    }

    /// Lets go of a hub and forgets it.
    pub fn remove_hub(&mut self, now: Time, hub: &str) -> Outcome {
        self.step(now, |links, out| {
            let mut link = links.remove(hub).ok_or(Rejection::UnknownHub)?;
            if link.state() != HubState::Disconnected {
                link.disconnect(out);
                out.push(Output::State {
                    hub: hub.to_string(),
                    state: HubState::Disconnected,
                    failure: None,
                });
            }
            Ok(())
        })
    }

    /// Sets the desired state of a hub, as its program's protocol encodes
    /// it.
    pub fn set_desired(&mut self, now: Time, hub: &str, desired: Vec<u8>) -> Outcome {
        self.step(now, |links, _| {
            links
                .get_mut(hub)
                .ok_or(Rejection::UnknownHub)?
                .set_desired(desired);
            Ok(())
        })
    }

    pub fn handle(&mut self, now: Time, input: Input) -> Outcome {
        self.step(now, |links, out| match input {
            Input::Command(HubCommand::Connect { hub, downloaded }) => {
                links
                    .get_mut(&hub)
                    .ok_or(Rejection::UnknownHub)?
                    .connect(downloaded, out);
                Ok(())
            }
            Input::Command(HubCommand::Disconnect { hub }) => {
                links
                    .get_mut(&hub)
                    .ok_or(Rejection::UnknownHub)?
                    .disconnect(out);
                Ok(())
            }
            Input::Transport(event) => {
                // What the transport says of a hub no longer held is late.
                if let Some(link) = links.get_mut(event.hub()) {
                    link.transport(now, event, out);
                }
                Ok(())
            }
            Input::Advance => Ok(()),
        })
    }

    /// The state of a hub and, where it became disconnected unasked, why.
    pub fn state(&self, hub: &str) -> Option<(HubState, Option<Failure>)> {
        self.links
            .get(hub)
            .map(|link| (link.state(), link.failure()))
    }

    /// The report of a ready hub's latest status.
    pub fn report(&self, hub: &str) -> Option<&[u8]> {
        self.links.get(hub)?.report()
    }

    pub fn hubs(&self) -> impl Iterator<Item = &str> {
        self.links.keys().map(String::as_str)
    }

    /// Applies one input, then lets every link act on the time, and reports
    /// each hub whose state is no longer what it was.
    fn step(
        &mut self,
        now: Time,
        apply: impl FnOnce(&mut BTreeMap<String, Link>, &mut Vec<Output>) -> Result<(), Rejection>,
    ) -> Outcome {
        let before: BTreeMap<String, _> = self
            .links
            .iter()
            .map(|(hub, link)| (hub.clone(), (link.state(), link.failure())))
            .collect();
        let mut outputs = vec![];
        let reply = apply(&mut self.links, &mut outputs);
        for (hub, link) in &mut self.links {
            link.settle(now, &mut outputs);
            let after = (link.state(), link.failure());
            let was = before
                .get(hub)
                .copied()
                .unwrap_or((HubState::Disconnected, None));
            if after != was {
                outputs.push(Output::State {
                    hub: hub.clone(),
                    state: after.0,
                    failure: after.1,
                });
            }
        }
        Outcome {
            outputs,
            reply,
            wake_at: self.links.values().filter_map(Link::wake_at).min(),
        }
    }
}
