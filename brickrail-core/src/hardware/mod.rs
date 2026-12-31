//! The hardware component: the hardware as the core sees it. It owns hardware
//! state and speaks the hub protocol; bytes and time go in, bytes come out.
//! See `docs/design/hubs.md`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::driver::{DriverLeg, MarkerHit};
use crate::layout::Layout;
use crate::layout::hub::Binding;
use crate::layout::switch::PulseMotorStates;
use crate::primitives::{HubID, PulseMotorID, TrainID};
use crate::time::{Duration, Time};

pub mod hub_driver;
pub mod link;
pub mod mirror;
pub mod pilot;
pub mod programs;
pub mod puppet;
pub mod pybricks;
pub mod setup;
pub mod transport;

use hub_driver::HubDriver;
use link::HubLink;
pub use link::{HubFailure, HubFailureReason, HubState};
pub use mirror::{
    DownloadProgress, HardwareMirror, HardwareStateChange, HubDiscovery, HubStatus, HubStatusChange,
};
use pilot::PilotFault;
use programs::{HubProgram, PUPPET_HUB};
use puppet::{PortDesiredState, PuppetDesiredState};
use setup::hub_setups_of_layout;
use transport::{TransportEvent, TransportRequest};

/// What the user asks of a hub. Valid in every mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HubCommand {
    /// Connect the hub and bring it to ready.
    Connect {
        hub: HubID,
    },
    Disconnect {
        hub: HubID,
    },
    /// Discover the hubs that advertise, for a while.
    DiscoverHubs,
}

/// How long a discovery lasts.
pub const DISCOVERY_DURATION: Duration = Duration::from_secs(10);

/// Something that reaches the hardware component from outside. Every input
/// carries the current time beside it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareInput {
    Command(HubCommand),
    /// Connect every hub with a binding that is disconnected, as
    /// `HubCommand::Connect` does.
    MakeBoundHardwareReady,
    Transport(TransportEvent),
    /// Nothing happened but time.
    AdvanceTime,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareOutput {
    /// For the transport to carry out.
    Transport(TransportRequest),
    /// Hardware state changed, for every hardware mirror.
    StateChanged(HardwareStateChange),
    /// A download to the hub of this name completed, for the host's record.
    Downloaded { hub_name: String },
    /// A line the hub's program printed, or a remark on the hub.
    Log { hub: HubID, line: String },
    /// A train that a hub drives passed a marker.
    MarkerHit(MarkerHit),
    /// The pilot hub of a train raised a fault and stopped the train.
    TrainFaulted { train: TrainID, fault: PilotFault },
    /// A hub with a binding left ready, or a pilot hub's program began
    /// again and lost its legs.
    HubLost { hub: HubID },
}

/// Why an input was not carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HardwareRejection {
    /// The component holds no such hub.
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
#[derive(Clone, Debug, Default)]
pub struct Hardware {
    links: BTreeMap<HubID, HubLink>,
    /// The hubs the layout binds a part to.
    hubs_with_binding: BTreeSet<HubID>,
    /// The hub driver of each train whose sensor the layout binds to a hub.
    /// It lasts while that binding does, so its epoch goes on from one run
    /// to the next.
    hub_drivers: BTreeMap<TrainID, HubDriver>,
    /// Where each pulse motor the layout binds is plugged in.
    pulse_motor_bindings: BTreeMap<PulseMotorID, Binding>,
    /// The state the session asks of each pulse motor it asks one of,
    /// which it does in a real run only.
    pulse_motor_states: PulseMotorStates,
    /// The puppet hubs whose desired state was last set from the hub
    /// drivers and the pulse motor states.
    puppet_hubs_with_desired_state: BTreeSet<HubID>,
    /// The Bluetooth names of the hubs a program was downloaded to: a
    /// program is started only on these.
    download_record: BTreeSet<String>,
    discovery: HubDiscovery,
    /// When the discovery under way ends.
    discovery_end_time: Option<Time>,
}

impl Hardware {
    pub fn new() -> Hardware {
        Hardware::default()
    }

    /// Takes the host's record of the hubs that were downloaded to, by
    /// Bluetooth name. The component adds to it with every download it
    /// completes, and tells the host of each.
    pub fn set_download_record(&mut self, hub_names: BTreeSet<String>) {
        self.download_record = hub_names;
    }

    pub fn download_record(&self) -> &BTreeSet<String> {
        &self.download_record
    }

    /// Replaces the component's hubs with those of a valid layout, each with
    /// the program and the configuration that follow from its bindings. A
    /// hub the component already has keeps its connection and takes its
    /// configuration in place. One whose name or program is no longer the
    /// same is disconnected.
    pub fn set_layout(&mut self, now: Time, layout: &Layout) -> HardwareOutcome {
        let before = self.mirror();
        let mut outputs = vec![];
        let setups = hub_setups_of_layout(layout);
        let gone: Vec<HubID> = self
            .links
            .iter()
            .filter(|(hub, link)| {
                setups.get(hub).is_none_or(|setup| {
                    setup.hub_name != link.hub_name() || setup.config.program() != link.program()
                })
            })
            .map(|(hub, _)| *hub)
            .collect();
        for hub in gone {
            self.disconnect_and_remove_hub(hub, &mut outputs);
        }
        let mut hubs_with_binding = BTreeSet::new();
        for (hub, setup) in setups {
            if setup.has_binding {
                hubs_with_binding.insert(hub);
            }
            self.add_or_reconfigure_hub(
                hub,
                &setup.hub_name,
                setup.config.program(),
                setup.config.encode(),
            );
        }
        self.set_hub_drivers_of_layout(layout);
        self.pulse_motor_bindings = layout
            .pulse_motors
            .iter()
            .filter_map(|(&pulse_motor, data)| Some((pulse_motor, data.binding?)))
            .collect();
        self.pulse_motor_states
            .retain(|pulse_motor, _| layout.pulse_motors.contains_key(pulse_motor));
        // A hub that left ready is lost if it had a binding until now.
        let outcome = self.run_links_and_report_changes(now, before, outputs, Ok(()));
        self.hubs_with_binding = hubs_with_binding;
        outcome
    }

    /// Gives each train whose sensor is bound a hub driver, and takes away
    /// the driver of every other train. A driver whose pilot hub is still
    /// the same stays, with what it has sent and heard.
    fn set_hub_drivers_of_layout(&mut self, layout: &Layout) {
        let mut hub_drivers = BTreeMap::new();
        for (&train, data) in &layout.trains {
            let hardware = &data.hardware;
            let Some(sensor_binding) = hardware.sensor_binding else {
                continue;
            };
            let pilot_hub = sensor_binding.hub;
            let puppet_motor_bindings: Vec<Binding> = hardware
                .motors
                .iter()
                .filter_map(|motor| motor.binding)
                .filter(|binding| binding.hub != pilot_hub)
                .collect();
            let speed_configuration = hardware.speed_configuration;
            let hub_driver = match self.hub_drivers.remove(&train) {
                Some(mut hub_driver) if hub_driver.pilot_hub() == pilot_hub => {
                    hub_driver
                        .set_puppet_motors_and_speeds(puppet_motor_bindings, speed_configuration);
                    hub_driver
                }
                _ => HubDriver::new(pilot_hub, puppet_motor_bindings, speed_configuration),
            };
            hub_drivers.insert(train, hub_driver);
        }
        self.hub_drivers = hub_drivers;
    }

    /// Whether a hub drives the train in a real run: its sensor is bound.
    pub fn has_hub_driver(&self, train: TrainID) -> bool {
        self.hub_drivers.contains_key(&train)
    }

    /// Appends a committed leg to the queue of a train's hub driver. A train
    /// without a hub driver takes none: its sensor's binding went, and with
    /// it the hub was lost.
    pub fn append_leg(&mut self, now: Time, train: TrainID, leg: DriverLeg) -> HardwareOutcome {
        let before = self.mirror();
        if let Some(hub_driver) = self.hub_drivers.get_mut(&train) {
            hub_driver.append_leg(leg);
        }
        self.run_links_and_report_changes(now, before, vec![], Ok(()))
    }

    /// Takes the state the session asks of each pulse motor. The hub of a
    /// bound one is told it, and pulses the motor where that is not the
    /// state it last pulsed it to. A pulse motor without a state here is
    /// left alone.
    pub fn set_pulse_motor_states(
        &mut self,
        now: Time,
        pulse_motor_states: PulseMotorStates,
    ) -> HardwareOutcome {
        let before = self.mirror();
        self.pulse_motor_states = pulse_motor_states;
        self.run_links_and_report_changes(now, before, vec![], Ok(()))
    }

    /// Stops every train a hub drives: a new epoch on each pilot hub, and
    /// with it no speed on any puppet hub's train motor.
    pub fn stop_trains(&mut self, now: Time) -> HardwareOutcome {
        let before = self.mirror();
        for hub_driver in self.hub_drivers.values_mut() {
            hub_driver.stop();
        }
        self.run_links_and_report_changes(now, before, vec![], Ok(()))
    }

    /// Adds a hub running `program` with `config`, by hand: what a bench
    /// does that has no layout. The hub counts as one without a binding. A
    /// hub the component already has keeps its connection and takes the
    /// configuration in place; its name and program do not change.
    pub fn set_hub(
        &mut self,
        now: Time,
        hub: HubID,
        hub_name: &str,
        program: &'static HubProgram,
        config: Vec<u8>,
    ) -> HardwareOutcome {
        let before = self.mirror();
        self.add_or_reconfigure_hub(hub, hub_name, program, config);
        self.run_links_and_report_changes(now, before, vec![], Ok(()))
    }

    fn add_or_reconfigure_hub(
        &mut self,
        hub: HubID,
        hub_name: &str,
        program: &'static HubProgram,
        config: Vec<u8>,
    ) {
        match self.links.get_mut(&hub) {
            Some(link) => {
                assert!(link.hub_name() == hub_name, "a held hub's name is fixed");
                assert!(link.program() == program, "a held hub's program is fixed");
                link.set_config(config);
            }
            None => {
                assert!(
                    self.hub_named(hub_name).is_none(),
                    "two hubs are named {hub_name}"
                );
                let link = HubLink::new(hub, hub_name.to_string(), program, config);
                self.links.insert(hub, link);
            }
        }
    }

    /// Lets go of a hub and forgets it.
    pub fn remove_hub(&mut self, now: Time, hub: HubID) -> HardwareOutcome {
        let before = self.mirror();
        let mut outputs = vec![];
        let reply = if self.links.contains_key(&hub) {
            self.disconnect_and_remove_hub(hub, &mut outputs);
            Ok(())
        } else {
            Err(HardwareRejection::UnknownHub)
        };
        let outcome = self.run_links_and_report_changes(now, before, outputs, reply);
        self.hubs_with_binding.remove(&hub);
        outcome
    }

    fn disconnect_and_remove_hub(&mut self, hub: HubID, outputs: &mut Vec<HardwareOutput>) {
        if let Some(mut link) = self.links.remove(&hub) {
            link.disconnect(outputs);
        }
    }

    /// Sets the desired state of a hub, as its program's protocol encodes
    /// it.
    pub fn set_desired_state(
        &mut self,
        now: Time,
        hub: HubID,
        desired_state: Vec<u8>,
    ) -> HardwareOutcome {
        let before = self.mirror();
        let reply = self
            .link_mut(hub)
            .map(|link| link.set_desired_state(desired_state));
        self.run_links_and_report_changes(now, before, vec![], reply)
    }

    pub fn handle_input(&mut self, now: Time, input: HardwareInput) -> HardwareOutcome {
        let before = self.mirror();
        let mut outputs = vec![];
        let reply = match input {
            HardwareInput::Command(HubCommand::Connect { hub }) => {
                let download_record = &self.download_record;
                self.links
                    .get_mut(&hub)
                    .ok_or(HardwareRejection::UnknownHub)
                    .map(|link| {
                        let download_recorded = download_record.contains(link.hub_name());
                        link.connect(download_recorded, &mut outputs)
                    })
            }
            HardwareInput::Command(HubCommand::Disconnect { hub }) => {
                self.link_mut(hub).map(|link| link.disconnect(&mut outputs))
            }
            HardwareInput::Command(HubCommand::DiscoverHubs) => {
                // One that is under way goes on, for the whole time again.
                if !self.discovery.is_under_way {
                    let began = HardwareStateChange::HubDiscoveryBegan;
                    mirror_change(&mut self.discovery, &began);
                    outputs.push(HardwareOutput::Transport(TransportRequest::Discover));
                    outputs.push(HardwareOutput::StateChanged(began));
                }
                self.discovery_end_time = Some(now + DISCOVERY_DURATION);
                Ok(())
            }
            HardwareInput::MakeBoundHardwareReady => {
                for hub in &self.hubs_with_binding {
                    let link = self.links.get_mut(hub).expect("a bound hub is held");
                    // A link that is not disconnected takes no connect.
                    let download_recorded = self.download_record.contains(link.hub_name());
                    link.connect(download_recorded, &mut outputs);
                }
                Ok(())
            }
            HardwareInput::Transport(TransportEvent::Discovered { hub: hub_name }) => {
                let is_new = !self.discovery.discovered_hub_names.contains(&hub_name);
                if self.discovery.is_under_way && is_new {
                    let discovered = HardwareStateChange::HubDiscovered { hub_name };
                    mirror_change(&mut self.discovery, &discovered);
                    outputs.push(HardwareOutput::StateChanged(discovered));
                }
                Ok(())
            }
            HardwareInput::Transport(event) => {
                // What the transport says of a hub no longer held is late.
                if let Some(hub) = self.hub_named(event.hub()) {
                    let link = self.links.get_mut(&hub).expect("a named hub is held");
                    link.handle_transport_event(now, event, &mut outputs);
                }
                Ok(())
            }
            HardwareInput::AdvanceTime => Ok(()),
        };
        self.run_links_and_report_changes(now, before, outputs, reply)
    }

    /// The status of a hub the component holds.
    pub fn hub_status(&self, hub: HubID) -> Option<HubStatus> {
        self.links.get(&hub).map(status_of_link)
    }

    /// Hardware state, as a mirror that every status change since keeps up
    /// to date.
    pub fn mirror(&self) -> HardwareMirror {
        let mut mirror = HardwareMirror {
            discovery: self.discovery.clone(),
            ..HardwareMirror::default()
        };
        for (&hub, link) in &self.links {
            let status = status_of_link(link);
            let change = HubStatusChange { hub, status };
            mirror.apply_change(&HardwareStateChange::HubStatusChanged(change));
            if let Some(progress) = link.download_progress() {
                mirror.download_progress.insert(hub, progress);
            }
        }
        mirror
    }

    /// Whether every hub the layout binds a part to is ready.
    pub fn is_bound_hardware_ready(&self) -> bool {
        self.hubs_with_binding
            .iter()
            .all(|hub| self.links[hub].hub_state() == HubState::Ready)
    }

    /// The report of a ready hub's latest status.
    pub fn latest_report(&self, hub: HubID) -> Option<&[u8]> {
        self.links.get(&hub)?.latest_report()
    }

    pub fn hubs(&self) -> impl Iterator<Item = HubID> + '_ {
        self.links.keys().copied()
    }

    /// The Bluetooth name of a hub the component holds.
    pub fn hub_name(&self, hub: HubID) -> Option<&str> {
        self.links.get(&hub).map(HubLink::hub_name)
    }

    /// The hub the component holds under a Bluetooth name.
    pub fn hub_named(&self, hub_name: &str) -> Option<HubID> {
        self.links
            .iter()
            .find(|(_, link)| link.hub_name() == hub_name)
            .map(|(hub, _)| *hub)
    }

    fn link_mut(&mut self, hub: HubID) -> Result<&mut HubLink, HardwareRejection> {
        self.links
            .get_mut(&hub)
            .ok_or(HardwareRejection::UnknownHub)
    }

    /// Takes each pilot hub's latest report into its train's hub driver and
    /// adds an output for what is new in it.
    fn take_pilot_reports(&mut self, outputs: &mut Vec<HardwareOutput>) {
        for (&train, hub_driver) in &mut self.hub_drivers {
            let hub = hub_driver.pilot_hub();
            let Some(report) = self.links.get(&hub).and_then(HubLink::latest_report) else {
                continue;
            };
            let progress = hub_driver.take_pilot_report(report);
            for _ in 0..progress.marker_hits {
                outputs.push(HardwareOutput::MarkerHit(MarkerHit { train }));
            }
            if let Some(fault) = progress.fault {
                let line = format!("fault: {fault:?}");
                outputs.push(HardwareOutput::Log { hub, line });
                outputs.push(HardwareOutput::TrainFaulted { train, fault });
            }
            if progress.legs_lost {
                let line = "the program began again and lost its legs".to_string();
                outputs.push(HardwareOutput::Log { hub, line });
                outputs.push(HardwareOutput::HubLost { hub });
            }
        }
    }

    /// Sets the desired state of every hub a hub driver has a part on or a
    /// pulse motor with a state is bound to: the leg window of each pilot
    /// hub, and on a puppet hub the speed of each train motor and the state
    /// of each pulse motor.
    fn set_desired_states_of_hubs(&mut self) {
        let mut puppet_desired_states: BTreeMap<HubID, PuppetDesiredState> = self
            .puppet_hubs_with_desired_state
            .iter()
            .map(|&hub| (hub, PuppetDesiredState::default()))
            .collect();
        self.puppet_hubs_with_desired_state.clear();
        for (pulse_motor, &state) in &self.pulse_motor_states {
            let Some(binding) = self.pulse_motor_bindings.get(pulse_motor) else {
                continue;
            };
            let desired_state = puppet_desired_states.entry(binding.hub).or_default();
            desired_state.ports[binding.port.index()] = PortDesiredState::Pulse(state);
            self.puppet_hubs_with_desired_state.insert(binding.hub);
        }
        for hub_driver in self.hub_drivers.values() {
            if let Some(link) = self.links.get_mut(&hub_driver.pilot_hub()) {
                link.set_desired_state(hub_driver.pilot_desired_state());
            }
            let duty = hub_driver.puppet_motor_duty();
            for binding in hub_driver.puppet_motor_bindings() {
                let desired_state = puppet_desired_states.entry(binding.hub).or_default();
                desired_state.ports[binding.port.index()] = PortDesiredState::Speed(duty);
                self.puppet_hubs_with_desired_state.insert(binding.hub);
            }
        }
        for (hub, desired_state) in puppet_desired_states {
            if let Some(link) = self.links.get_mut(&hub)
                && link.program() == &PUPPET_HUB
            {
                link.set_desired_state(desired_state.encode());
            }
        }
    }

    /// Ends every input: takes what the pilot hubs reported, lets each link
    /// run its timeouts and writes at the time, adds an output for each hub
    /// whose status is no longer what it was before the input, and says
    /// when the component next wants to be woken.
    fn run_links_and_report_changes(
        &mut self,
        now: Time,
        mut mirror_before: HardwareMirror,
        mut outputs: Vec<HardwareOutput>,
        reply: Result<(), HardwareRejection>,
    ) -> HardwareOutcome {
        self.take_pilot_reports(&mut outputs);
        self.set_desired_states_of_hubs();
        for link in self.links.values_mut() {
            link.run_timeouts_and_writes(now, &mut outputs);
        }
        if self.discovery_end_time.is_some_and(|time| time <= now) {
            self.discovery_end_time = None;
            let ended = HardwareStateChange::HubDiscoveryEnded;
            mirror_change(&mut self.discovery, &ended);
            outputs.push(HardwareOutput::Transport(TransportRequest::StopDiscovering));
            outputs.push(HardwareOutput::StateChanged(ended));
        }
        for output in &outputs {
            if let HardwareOutput::Downloaded { hub_name } = output {
                self.download_record.insert(hub_name.clone());
            }
        }
        let mirror_after = self.mirror();
        // A hub that was removed is in neither map afterwards.
        let hubs: BTreeSet<HubID> = mirror_before
            .hubs
            .keys()
            .chain(mirror_after.hubs.keys())
            .copied()
            .collect();
        for hub in hubs {
            let status = mirror_after.hub_status(hub);
            let was_ready = mirror_before.hub_status(hub).state == HubState::Ready;
            if was_ready && status.state != HubState::Ready && self.hubs_with_binding.contains(&hub)
            {
                outputs.push(HardwareOutput::HubLost { hub });
            }
            if status != mirror_before.hub_status(hub) {
                let change = HardwareStateChange::HubStatusChanged(HubStatusChange { hub, status });
                mirror_before.apply_change(&change);
                outputs.push(HardwareOutput::StateChanged(change));
            }
            let progress = mirror_after.download_progress.get(&hub).copied();
            if progress != mirror_before.download_progress.get(&hub).copied() {
                let change = HardwareStateChange::HubDownloadProgressed { hub, progress };
                outputs.push(HardwareOutput::StateChanged(change));
            }
        }
        HardwareOutcome {
            outputs,
            reply,
            wake_at: self.next_wake_time(),
        }
    }

    /// When the component next has something to do without an input.
    pub fn next_wake_time(&self) -> Option<Time> {
        let links = self.links.values().filter_map(HubLink::next_wake_time);
        links.chain(self.discovery_end_time).min()
    }
}

/// Applies a change of the discovery to the component's own copy of it, as
/// every mirror applies it.
fn mirror_change(discovery: &mut HubDiscovery, change: &HardwareStateChange) {
    let mut mirror = HardwareMirror {
        discovery: std::mem::take(discovery),
        ..HardwareMirror::default()
    };
    mirror.apply_change(change);
    *discovery = mirror.discovery;
}

fn status_of_link(link: &HubLink) -> HubStatus {
    HubStatus {
        state: link.hub_state(),
        failure: link.failure(),
    }
}
