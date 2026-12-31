//! The session: the core component that holds one layout while it is open.
//! It owns the editor and, by mode, either the persistent state or the
//! simulation and the virtual drivers, and routes between them. A host
//! passes it inputs with the current time and delivers what comes out. See
//! "The session" in `docs/design/architecture.md`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::driver::{DriverInstruction, DriverLeg, MarkerHit};
use crate::editing::{self, EditResponse, LayoutCommand, LayoutEditor};
use crate::hardware::transport::{TransportEvent, TransportRequest};
use crate::hardware::{
    Hardware, HardwareInput, HardwareMirror, HardwareOutput, HardwareRejection,
    HardwareStateChange, HubCommand,
};
use crate::layout::switch::PulseMotorStates;
use crate::layout::{Layout, LayoutChange};
use crate::persistent::PersistentState;
use crate::primitives::{HubID, LogicalBlockID, TrainID};
use crate::simulation::{
    ControlCommand, ControlCommandError, EmergencyStopCause, LayoutChangeRefusal, MarkerHitError,
    Notice, Simulation, SimulationOutput, SimulationState, StateEvent,
};
use crate::time::{Duration, Time};
use crate::virtual_driver::{SpeedProfile, VirtualDriver};

/// Whether a run drives the hardware the layout binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RunKind {
    /// Bound trains and accessories are moved by hardware.
    Real,
    /// No hardware is driven and the bindings are ignored.
    Virtual,
}

/// The mode the application is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SessionMode {
    Edit,
    /// A real run waits for the bound hardware to become ready.
    Connecting,
    Control {
        run: RunKind,
        /// Whether the command that ends control was given while a train
        /// that a hub drives was moving: the trains have been told to
        /// stop, and control ends by itself once those trains stand.
        ends_once_trains_stand: bool,
    },
}

/// A line a hub's program printed, or a remark on the hub.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubLogLine {
    pub hub: HubID,
    pub line: String,
}

/// Something that reaches the session from outside. Every input carries the
/// current time beside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SessionInput {
    /// Edit the layout. In control mode only within what the simulation can
    /// take.
    LayoutCommand(LayoutCommand),
    /// Ask the simulation for something. Valid in control mode.
    ControlCommand(ControlCommand),
    /// In control mode that ends once the trains stand: let control go on
    /// after all. Otherwise:
    ///
    /// Enter control mode on the layout as it stands. The run is a real
    /// one unless persistent state has the layout virtual only or the host has no
    /// transport. A real run whose bound hardware is not ready enters
    /// connecting mode first, and control begins by itself once the
    /// hardware is ready.
    BeginControl,
    /// Set whether the layout is virtual only: a change to persistent state
    /// alone. Valid in edit mode.
    SetLayoutVirtualOnly(bool),
    /// Leave control mode, or leave connecting mode. A virtual train that
    /// drives comes to stand where its committed legs end. While a train
    /// that a hub drives is moving, control does not end yet: every train
    /// is stopped as `ControlCommand::StopTrains` stops it, and control
    /// ends by itself once those trains stand.
    EndControl,
    /// Stop every train at once and end control mode, whatever the trains
    /// are doing. Valid in control mode.
    EmergencyStop,
    /// Dismiss a notice that persistent state holds. Valid in edit mode;
    /// control mode has a control command for it.
    DismissNotice { notice: Notice },
    /// Ask the hardware component for something. Valid in every mode, on a
    /// host with a transport.
    HubCommand(HubCommand),
    /// What the host's transport did or heard.
    Transport(TransportEvent),
    /// Record that a train stands in a block, as the user says it does on
    /// the table: a change to persistent state alone. Valid in edit mode;
    /// control mode has a control command for it.
    RelocateTrain {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// A marker hit from outside the session: a hand on the controls.
    /// Virtual drivers and hub drivers deliver theirs inside.
    MarkerHit(MarkerHit),
    /// Nothing happened but time.
    AdvanceTime,
}

/// One step of what every holder of the mirrors has to follow, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SessionUpdate {
    /// Layout changes, for layout mirrors.
    LayoutChanges(Vec<LayoutChange>),
    /// State events, for state mirrors.
    StateEvents(Vec<StateEvent>),
    /// A hub's status changed, for hardware mirrors.
    HardwareStateChanged(HardwareStateChange),
    /// Connecting mode began.
    ConnectingBegan,
    /// Connecting mode ended without control beginning.
    ConnectingEnded,
    /// Whether control ends once the trains that hubs drive stand is now
    /// this.
    ControlEndsOnceTrainsStand(bool),
    /// Control mode began with this control state: a state mirror starts
    /// from it. Connecting mode, if the session was in it, has ended.
    ControlBegan {
        run: RunKind,
        state: Box<SimulationState>,
    },
    /// Control mode ended, by a command or by an emergency stop: there is
    /// no control state any more.
    ControlEnded,
    /// Persistent state is now this. Sent in edit mode, where no control
    /// state says where the trains stand: as control ends, and whenever
    /// persistent state changes after.
    PersistentStateChanged(PersistentState),
}

/// What the sender of an accepted input is answered with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SessionReply {
    Done,
    /// A layout command was applied.
    LayoutEdited(EditResponse),
}

/// Why an input was not carried out. Nothing it asked for has happened.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub enum SessionRejection {
    /// The layout command does not resolve.
    LayoutCommandRejected(editing::LayoutCommandRejection),
    /// The simulation cannot take the command's changes while it runs.
    LayoutChangeRefused(LayoutChangeRefusal),
    ControlCommandRejected(ControlCommandError),
    MarkerHitRejected(MarkerHitError),
    /// The input is valid in control mode only.
    NotInControlMode,
    AlreadyInControlMode,
    /// The input is valid in edit mode only.
    NotInEditMode,
    /// Connecting mode takes neither a layout command nor a second
    /// beginning of control.
    InConnectingMode,
    /// Control ends once the trains stand, and takes no command that
    /// sends a train on.
    ControlIsEnding,
    /// The host has no transport, so no hub is reached.
    NoTransport,
    HubCommandRejected(HardwareRejection),
}

/// What one input produced.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionOutcome {
    /// For every client, in order. Time that passed before the input was
    /// handled may have produced updates even where the input is rejected.
    pub updates: Vec<SessionUpdate>,
    /// For the sender of the input.
    pub reply: Result<SessionReply, SessionRejection>,
    /// The next time at which something happens without an input: a virtual
    /// train passes a marker, a deadline of the simulation falls or the
    /// hardware component has something to do. The host calls back with
    /// `AdvanceTime` then, or sooner.
    pub wake_at: Option<Time>,
    /// For the host's transport to carry out, in order.
    pub transport_requests: Vec<TransportRequest>,
    /// The Bluetooth names of the hubs a download completed to, for the
    /// host's record.
    pub downloaded_hub_names: Vec<String>,
    pub hub_log_lines: Vec<HubLogLine>,
    /// Whether persistent state differs from what it was before the input:
    /// the host's cue to write it.
    pub persistent_state_changed: bool,
    /// Marker hits from virtual drivers that the simulation could not
    /// account for. Always a defect in the core.
    pub virtual_marker_hit_errors: Vec<MarkerHitError>,
}

/// The layout, whether it has unsaved changes and, in control mode, the
/// control state: what a client that connects starts from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionSnapshot {
    pub layout: Layout,
    /// Whether the layout differs from what was last saved.
    pub has_unsaved_changes: bool,
    pub mode: SessionMode,
    pub hardware_state: HardwareMirror,
    /// Whether the host has a transport: without one it rejects hub commands
    /// and every run is a virtual one.
    pub has_transport: bool,
    pub control_state: Option<SimulationState>,
    /// Persistent state: in edit mode, where the trains stand and how the
    /// switches are set.
    pub persistent_state: PersistentState,
}

/// How control mode ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ControlEnding {
    /// By the command that ends it, with every train that a hub drives
    /// standing.
    Command,
    /// At once, whatever the trains are doing. `cause` is `None` where the
    /// user asked for it.
    EmergencyStop { cause: Option<EmergencyStopCause> },
}

/// What exists only while control runs.
#[derive(Clone, Debug)]
struct ControlRun {
    run: RunKind,
    /// What persistent state had as the run began, which no run changes.
    layout_is_virtual_only: bool,
    simulation: Simulation,
    /// The trains whose driver is a hub driver, which the hardware
    /// component holds: in a real run, those whose sensor was bound as the
    /// run began. Every other train has a virtual driver.
    hub_driven_trains: BTreeSet<TrainID>,
    /// Whether the command that ends control was given while a train that
    /// a hub drives was moving, so that control ends once those stand.
    ends_once_trains_stand: bool,
    virtual_drivers: BTreeMap<TrainID, VirtualDriver>,
    /// The time the simulation has been brought up to.
    simulation_time: Time,
    /// The time the drivers have been advanced to. They are advanced only
    /// to a happening or to an input that reaches the simulation, never for
    /// time passing alone, so where a train is at a happening does not
    /// depend on how often the host called in between.
    virtual_drivers_time: Time,
    /// The deadline the simulation last asked to be woken at.
    simulation_deadline: Option<Time>,
}

/// What the session holds only in one mode: the state that belongs to the
/// mode the application is in.
#[derive(Clone, Debug)]
enum SessionModeState {
    /// Persistent state is held as it is: what the last run left, changed
    /// since only by relocating trains.
    Edit { persistent_state: PersistentState },
    /// Persistent state is held as in edit mode, for the real run that
    /// begins once the bound hardware is ready.
    Connecting { persistent_state: PersistentState },
    /// Persistent state is what control state says, and is not held apart
    /// from it.
    Control(Box<ControlRun>),
}

#[derive(Clone, Debug)]
pub struct Session {
    layout_editor: LayoutEditor,
    mode_state: SessionModeState,
    /// The hubs of the layout, as the layout stands.
    hardware: Hardware,
    /// Whether the host carries out transport requests.
    has_transport: bool,
}

/// Collects what an input produces while it is handled.
#[derive(Default)]
struct PendingOutcome {
    updates: Vec<SessionUpdate>,
    transport_requests: Vec<TransportRequest>,
    downloaded_hub_names: Vec<String>,
    hub_log_lines: Vec<HubLogLine>,
    virtual_marker_hit_errors: Vec<MarkerHitError>,
    /// Legs the simulation committed for trains that hubs drive, which the
    /// hardware component has yet to take.
    legs_for_hub_drivers: Vec<(TrainID, DriverLeg)>,
    /// The pulse motor states of a real run after the simulation set one,
    /// which the hardware component has yet to take.
    pulse_motor_states_for_hubs: Option<PulseMotorStates>,
    /// Marker hits from hub drivers, which the simulation has yet to take.
    marker_hits_from_hub_drivers: Vec<MarkerHit>,
    /// Why a real run ends in an emergency stop, when it does: the first
    /// cause there was.
    emergency_stop_cause: Option<EmergencyStopCause>,
}

impl PendingOutcome {
    /// Takes what the hardware component produced.
    fn push_hardware_outputs(&mut self, outputs: Vec<HardwareOutput>) {
        for output in outputs {
            match output {
                HardwareOutput::Transport(request) => self.transport_requests.push(request),
                HardwareOutput::StateChanged(change) => self
                    .updates
                    .push(SessionUpdate::HardwareStateChanged(change)),
                HardwareOutput::Downloaded { hub_name } => self.downloaded_hub_names.push(hub_name),
                HardwareOutput::Log { hub, line } => {
                    self.hub_log_lines.push(HubLogLine { hub, line })
                }
                HardwareOutput::MarkerHit(hit) => self.marker_hits_from_hub_drivers.push(hit),
                HardwareOutput::TrainFaulted { train, fault } => {
                    let fault = fault.into();
                    self.emergency_stop_cause
                        .get_or_insert(EmergencyStopCause::TrainFaulted { train, fault });
                }
                HardwareOutput::HubLost { .. } => {
                    self.emergency_stop_cause
                        .get_or_insert(EmergencyStopCause::HardwareLost);
                }
            }
        }
    }

    fn push_layout_changes(&mut self, changes: &[LayoutChange]) {
        if !changes.is_empty() {
            self.updates
                .push(SessionUpdate::LayoutChanges(changes.to_vec()));
        }
    }

    /// Adds events to the run of events at the end, or starts one.
    fn push_state_events(&mut self, events: Vec<StateEvent>) {
        if events.is_empty() {
            return;
        }
        match self.updates.last_mut() {
            Some(SessionUpdate::StateEvents(run)) => run.extend(events),
            _ => self.updates.push(SessionUpdate::StateEvents(events)),
        }
    }
}

impl ControlRun {
    /// Hands the simulation's output on: instructions to the virtual
    /// drivers or, for the hub drivers, to the pending outcome, events to
    /// the pending outcome, the deadline kept. In a real run the pulse
    /// motor states go to the pending outcome when one was set.
    fn route_simulation_output(
        &mut self,
        output: SimulationOutput,
        pending_outcome: &mut PendingOutcome,
    ) {
        for instruction in output.driver_instructions {
            match instruction {
                DriverInstruction::AppendLeg { train, leg }
                    if self.hub_driven_trains.contains(&train) =>
                {
                    pending_outcome.legs_for_hub_drivers.push((train, leg))
                }
                DriverInstruction::AppendLeg { train, leg } => self
                    .virtual_drivers
                    .entry(train)
                    .or_insert_with(|| VirtualDriver::new(train, SpeedProfile::default()))
                    .append_leg(leg),
            }
        }
        self.simulation_deadline = output.wake_at;
        let sets_a_pulse_motor =
            |event: &StateEvent| matches!(event, StateEvent::SetPulseMotorState { .. });
        if self.run == RunKind::Real && output.state_events.iter().any(sets_a_pulse_motor) {
            let pulse_motor_states = self.simulation.state().pulse_motor_states.clone();
            pending_outcome.pulse_motor_states_for_hubs = Some(pulse_motor_states);
        }
        pending_outcome.push_state_events(output.state_events);
    }

    /// The next time at which a driver passes a marker or the simulation's
    /// deadline falls. Whole milliseconds, never earlier than the happening
    /// itself and always after `simulation_time`, so that advancing to it makes progress.
    fn next_event_time(&self) -> Option<Time> {
        let soonest = self.simulation_time + Duration::from_millis(1);
        let next_hit = self
            .virtual_drivers
            .values()
            .filter_map(VirtualDriver::time_to_next_hit)
            .min()
            .map(|wait| {
                let millis = (wait.as_secs_f64() * 1000.0).ceil() as u64;
                (self.virtual_drivers_time + Duration::from_millis(millis)).max(soonest)
            });
        let deadline = self
            .simulation_deadline
            .map(|deadline| deadline.max(soonest));
        match (next_hit, deadline) {
            (Some(hit), Some(deadline)) => Some(hit.min(deadline)),
            (hit, deadline) => hit.or(deadline),
        }
    }

    /// Advances the virtual drivers to `simulation_time` and delivers the markers they passed.
    fn advance_virtual_drivers(&mut self, pending_outcome: &mut PendingOutcome) {
        let elapsed = self.simulation_time.since(self.virtual_drivers_time);
        self.virtual_drivers_time = self.simulation_time;
        if elapsed.is_zero() {
            return;
        }
        let hits: Vec<MarkerHit> = self
            .virtual_drivers
            .values_mut()
            .flat_map(|driver| driver.advance(elapsed))
            .collect();
        for hit in hits {
            match self.simulation.handle_marker_hit(self.simulation_time, hit) {
                Ok(output) => self.route_simulation_output(output, pending_outcome),
                Err(error) => pending_outcome.virtual_marker_hit_errors.push(error),
            }
        }
    }

    /// Persistent state as control state has it: where each placed train
    /// stands and the state of each pulse motor.
    fn persistent_state(&self) -> PersistentState {
        let state = self.simulation.state();
        PersistentState {
            trains: state
                .train_states
                .iter()
                .map(|(&train, train_state)| (train, train_state.position_block()))
                .collect(),
            pulse_motors: state.pulse_motor_states.clone(),
            layout_is_virtual_only: self.layout_is_virtual_only,
            notices: self.notices_that_outlive_the_run(),
        }
    }

    /// The standing notices that persistent state holds.
    fn notices_that_outlive_the_run(&self) -> BTreeSet<Notice> {
        let notices = self.simulation.state().notices.iter().copied();
        notices.filter(Notice::outlives_run).collect()
    }

    /// A train that a hub drives and that has not come to a stand.
    fn moving_hub_driven_train(&self) -> Option<TrainID> {
        let train_states = &self.simulation.state().train_states;
        self.hub_driven_trains.iter().copied().find(|train| {
            train_states
                .get(train)
                .is_some_and(|state| !state.is_standing())
        })
    }

    /// Persistent state as control ends. A virtual train that drives is
    /// taken to have driven on: it stands where its committed legs end, in a
    /// block it holds. A train that a hub drives moves only in an emergency
    /// stop, and is recorded in the block it last fully entered.
    ///
    /// An emergency stop leaves notices: one for its cause, where it has
    /// one, and one for each train whose position is unverified, which are
    /// the trains that hubs were driving and the train the cause lies with.
    fn persistent_state_as_control_ends(&self, ending: ControlEnding) -> PersistentState {
        let state = self.simulation.state();
        let mut notices = self.notices_that_outlive_the_run();
        if let ControlEnding::EmergencyStop { cause } = ending {
            notices.extend(cause.map(|cause| Notice::EmergencyStop { cause }));
            let cause_train = cause.and_then(|cause| cause.train());
            for (&train, train_state) in &state.train_states {
                let driven_by_a_hub = self.hub_driven_trains.contains(&train);
                if driven_by_a_hub && (!train_state.is_standing() || cause_train == Some(train)) {
                    notices.insert(Notice::TrainPositionUnverified { train });
                }
            }
        }
        PersistentState {
            trains: state
                .train_states
                .iter()
                .map(|(&train, train_state)| {
                    let block = if self.hub_driven_trains.contains(&train) {
                        train_state.position_block()
                    } else {
                        train_state.plan_root()
                    };
                    (train, block)
                })
                .collect(),
            pulse_motors: state.pulse_motor_states.clone(),
            layout_is_virtual_only: self.layout_is_virtual_only,
            notices,
        }
    }

    /// Brings the simulation up to `target_time`, delivering each marker hit and each
    /// deadline at the time it falls, in order.
    fn advance_to_time(&mut self, target_time: Time, pending_outcome: &mut PendingOutcome) {
        while self.simulation_time < target_time {
            match self.next_event_time() {
                Some(next) if next <= target_time => {
                    self.simulation_time = next;
                    self.advance_virtual_drivers(pending_outcome);
                    if self
                        .simulation_deadline
                        .is_some_and(|deadline| deadline <= self.simulation_time)
                    {
                        let output = self.simulation.handle_deadline(self.simulation_time);
                        self.route_simulation_output(output, pending_outcome);
                    }
                }
                _ => self.simulation_time = target_time,
            }
        }
    }
}

impl Session {
    /// Opens `layout` in edit mode with the persistent state kept beside it,
    /// on a host without a transport.
    pub fn new(layout: Layout, persistent_state: PersistentState) -> Self {
        Session::with_layout_editor(LayoutEditor::new(layout), persistent_state)
    }

    /// Opens a working copy that differs from its saved copy: the layout
    /// counts as unsaved until it is saved.
    pub fn new_with_unsaved_layout(layout: Layout, persistent_state: PersistentState) -> Self {
        let layout_editor = LayoutEditor::new_with_unsaved_layout(layout);
        Session::with_layout_editor(layout_editor, persistent_state)
    }

    fn with_layout_editor(layout_editor: LayoutEditor, persistent_state: PersistentState) -> Self {
        let mut hardware = Hardware::new();
        // Every hub is disconnected, so there is nothing to carry out.
        hardware.set_layout(Time::ZERO, layout_editor.layout());
        Session {
            layout_editor,
            mode_state: SessionModeState::Edit { persistent_state },
            hardware,
            has_transport: false,
        }
    }

    /// The session on a host whose transport carries out the session's
    /// transport requests. `download_record` is the host's record of the
    /// hubs that were downloaded to, by Bluetooth name.
    pub fn with_transport(mut self, download_record: BTreeSet<String>) -> Self {
        self.has_transport = true;
        self.hardware.set_download_record(download_record);
        self
    }

    pub fn hardware(&self) -> &Hardware {
        &self.hardware
    }

    /// Whether the layout differs from what was last saved.
    pub fn has_unsaved_changes(&self) -> bool {
        self.layout_editor.has_unsaved_changes()
    }

    pub fn layout(&self) -> &Layout {
        self.layout_editor.layout()
    }

    pub fn layout_editor(&self) -> &LayoutEditor {
        &self.layout_editor
    }

    /// Records that the layout as it stands has been saved.
    pub fn mark_layout_saved(&mut self) {
        self.layout_editor.mark_layout_saved();
    }

    /// Persistent state as it is now: in edit mode what the session holds,
    /// in control mode what control state says.
    pub fn persistent_state(&self) -> PersistentState {
        match &self.mode_state {
            SessionModeState::Edit { persistent_state }
            | SessionModeState::Connecting { persistent_state } => persistent_state.clone(),
            SessionModeState::Control(control_run) => control_run.persistent_state(),
        }
    }

    pub fn mode(&self) -> SessionMode {
        match &self.mode_state {
            SessionModeState::Edit { .. } => SessionMode::Edit,
            SessionModeState::Connecting { .. } => SessionMode::Connecting,
            SessionModeState::Control(control_run) => SessionMode::Control {
                run: control_run.run,
                ends_once_trains_stand: control_run.ends_once_trains_stand,
            },
        }
    }

    fn is_in_real_run(&self) -> bool {
        self.control_run()
            .is_some_and(|control_run| control_run.run == RunKind::Real)
    }

    pub fn is_in_control_mode(&self) -> bool {
        self.control_run().is_some()
    }

    /// The simulation, while control runs.
    pub fn simulation(&self) -> Option<&Simulation> {
        self.control_run()
            .map(|control_run| &control_run.simulation)
    }

    /// A train's virtual driver, once it has been handed a leg.
    pub fn virtual_driver(&self, train: TrainID) -> Option<&VirtualDriver> {
        self.control_run()?.virtual_drivers.get(&train)
    }

    pub fn snapshot(&self) -> SessionSnapshot {
        SessionSnapshot {
            layout: self.layout().clone(),
            has_unsaved_changes: self.has_unsaved_changes(),
            mode: self.mode(),
            hardware_state: self.hardware.mirror(),
            has_transport: self.has_transport,
            control_state: self
                .simulation()
                .map(|simulation| simulation.state().clone()),
            persistent_state: self.persistent_state(),
        }
    }

    fn control_run(&self) -> Option<&ControlRun> {
        match &self.mode_state {
            SessionModeState::Control(control_run) => Some(control_run),
            SessionModeState::Edit { .. } | SessionModeState::Connecting { .. } => None,
        }
    }

    fn control_run_mut(&mut self) -> Option<&mut ControlRun> {
        match &mut self.mode_state {
            SessionModeState::Control(control_run) => Some(control_run),
            SessionModeState::Edit { .. } | SessionModeState::Connecting { .. } => None,
        }
    }

    /// Handles an input at `now`. Time that has passed since the last input
    /// is played out first, so the input meets the state it would have met
    /// had the host called at every instant in between.
    pub fn handle_input(&mut self, now: Time, input: SessionInput) -> SessionOutcome {
        let persistent_state_before = self.persistent_state();
        let mut pending_outcome = PendingOutcome::default();
        if let Some(control_run) = self.control_run_mut() {
            control_run.advance_to_time(now, &mut pending_outcome);
            if input != SessionInput::AdvanceTime {
                control_run.advance_virtual_drivers(&mut pending_outcome);
            }
        }
        self.handle_hardware_input(now, HardwareInput::AdvanceTime, &mut pending_outcome)
            .expect("time passing is not rejected");
        let reply = self.dispatch_input(now, input, &mut pending_outcome);
        self.route_between_hub_drivers_and_simulation(now, &mut pending_outcome);
        if let Some(cause) = pending_outcome.emergency_stop_cause.take()
            && self.is_in_real_run()
        {
            let ending = ControlEnding::EmergencyStop { cause: Some(cause) };
            self.end_control(now, ending, &mut pending_outcome);
        }
        if let Some(control_run) = self.control_run()
            && control_run.ends_once_trains_stand
            && control_run.moving_hub_driven_train().is_none()
        {
            self.end_control(now, ControlEnding::Command, &mut pending_outcome);
        }
        if let SessionModeState::Connecting { persistent_state } = &self.mode_state
            && self.hardware.is_bound_hardware_ready()
        {
            let persistent_state = persistent_state.clone();
            self.begin_control(now, RunKind::Real, &persistent_state, &mut pending_outcome);
        }
        let wake_at = [
            self.control_run().and_then(ControlRun::next_event_time),
            self.hardware.next_wake_time(),
        ]
        .into_iter()
        .flatten()
        .min();
        SessionOutcome {
            updates: pending_outcome.updates,
            reply,
            wake_at,
            transport_requests: pending_outcome.transport_requests,
            downloaded_hub_names: pending_outcome.downloaded_hub_names,
            hub_log_lines: pending_outcome.hub_log_lines,
            persistent_state_changed: self.persistent_state() != persistent_state_before,
            virtual_marker_hit_errors: pending_outcome.virtual_marker_hit_errors,
        }
    }

    fn dispatch_input(
        &mut self,
        now: Time,
        input: SessionInput,
        pending_outcome: &mut PendingOutcome,
    ) -> Result<SessionReply, SessionRejection> {
        match input {
            SessionInput::AdvanceTime => Ok(SessionReply::Done),
            SessionInput::LayoutCommand(command) => {
                self.apply_layout_command(now, command, pending_outcome)
            }
            SessionInput::HubCommand(command) => {
                if !self.has_transport {
                    return Err(SessionRejection::NoTransport);
                }
                self.handle_hardware_input(now, HardwareInput::Command(command), pending_outcome)
                    .map_err(SessionRejection::HubCommandRejected)?;
                Ok(SessionReply::Done)
            }
            SessionInput::Transport(event) => {
                self.handle_hardware_input(now, HardwareInput::Transport(event), pending_outcome)
                    .expect("what the transport says is not rejected");
                Ok(SessionReply::Done)
            }
            SessionInput::BeginControl => {
                let persistent_state = match &mut self.mode_state {
                    SessionModeState::Edit { persistent_state } => persistent_state.clone(),
                    SessionModeState::Connecting { .. } => {
                        return Err(SessionRejection::InConnectingMode);
                    }
                    SessionModeState::Control(control_run)
                        if control_run.ends_once_trains_stand =>
                    {
                        control_run.ends_once_trains_stand = false;
                        let goes_on = SessionUpdate::ControlEndsOnceTrainsStand(false);
                        pending_outcome.updates.push(goes_on);
                        return Ok(SessionReply::Done);
                    }
                    SessionModeState::Control(_) => {
                        return Err(SessionRejection::AlreadyInControlMode);
                    }
                };
                let run = if persistent_state.layout_is_virtual_only || !self.has_transport {
                    RunKind::Virtual
                } else {
                    RunKind::Real
                };
                if run == RunKind::Real && !self.hardware.is_bound_hardware_ready() {
                    self.mode_state = SessionModeState::Connecting { persistent_state };
                    pending_outcome.updates.push(SessionUpdate::ConnectingBegan);
                    let make_ready = HardwareInput::MakeBoundHardwareReady;
                    self.handle_hardware_input(now, make_ready, pending_outcome)
                        .expect("making hardware ready is not rejected");
                } else {
                    self.begin_control(now, run, &persistent_state, pending_outcome);
                }
                Ok(SessionReply::Done)
            }
            SessionInput::EndControl => {
                match &mut self.mode_state {
                    SessionModeState::Edit { .. } => {
                        return Err(SessionRejection::NotInControlMode);
                    }
                    SessionModeState::Connecting { persistent_state } => {
                        pending_outcome.updates.push(SessionUpdate::ConnectingEnded);
                        let persistent_state = persistent_state.clone();
                        self.mode_state = SessionModeState::Edit { persistent_state };
                    }
                    SessionModeState::Control(control_run) => {
                        if control_run.moving_hub_driven_train().is_none() {
                            self.end_control(now, ControlEnding::Command, pending_outcome);
                        } else if !control_run.ends_once_trains_stand {
                            // The trains come to a stand where their
                            // committed legs end, and control ends then.
                            let output = control_run
                                .simulation
                                .handle_command(
                                    control_run.simulation_time,
                                    ControlCommand::StopTrains,
                                )
                                .map_err(SessionRejection::ControlCommandRejected)?;
                            control_run.route_simulation_output(output, pending_outcome);
                            control_run.ends_once_trains_stand = true;
                            let ending = SessionUpdate::ControlEndsOnceTrainsStand(true);
                            pending_outcome.updates.push(ending);
                        }
                    }
                }
                Ok(SessionReply::Done)
            }
            SessionInput::EmergencyStop => {
                if !self.is_in_control_mode() {
                    return Err(SessionRejection::NotInControlMode);
                }
                // The user knows why: it leaves no notice of its cause.
                let ending = ControlEnding::EmergencyStop { cause: None };
                self.end_control(now, ending, pending_outcome);
                Ok(SessionReply::Done)
            }
            SessionInput::DismissNotice { notice } => {
                let SessionModeState::Edit { persistent_state } = &mut self.mode_state else {
                    return Err(SessionRejection::NotInEditMode);
                };
                if !persistent_state.notices.remove(&notice) {
                    let unknown = ControlCommandError::UnknownNotice(notice);
                    return Err(SessionRejection::ControlCommandRejected(unknown));
                }
                pending_outcome
                    .updates
                    .push(SessionUpdate::PersistentStateChanged(
                        persistent_state.clone(),
                    ));
                Ok(SessionReply::Done)
            }
            SessionInput::SetLayoutVirtualOnly(layout_is_virtual_only) => {
                let SessionModeState::Edit { persistent_state } = &mut self.mode_state else {
                    return Err(SessionRejection::NotInEditMode);
                };
                persistent_state.layout_is_virtual_only = layout_is_virtual_only;
                pending_outcome
                    .updates
                    .push(SessionUpdate::PersistentStateChanged(
                        persistent_state.clone(),
                    ));
                Ok(SessionReply::Done)
            }
            SessionInput::RelocateTrain { train, block } => {
                let SessionModeState::Edit { persistent_state } = &mut self.mode_state else {
                    return Err(SessionRejection::NotInEditMode);
                };
                // The train is moved as control would move it, from where
                // control would begin with it: what that refuses is refused.
                let mut resting =
                    Simulation::new(self.layout_editor.layout().clone(), persistent_state);
                resting
                    .handle_command(now, ControlCommand::RelocateTrain { train, block })
                    .map_err(SessionRejection::ControlCommandRejected)?;
                persistent_state.trains.insert(train, block);
                // The user has said where the train stands.
                let unverified = Notice::TrainPositionUnverified { train };
                persistent_state.notices.remove(&unverified);
                pending_outcome
                    .updates
                    .push(SessionUpdate::PersistentStateChanged(
                        persistent_state.clone(),
                    ));
                Ok(SessionReply::Done)
            }
            SessionInput::ControlCommand(command) => {
                let control_run = self
                    .control_run_mut()
                    .ok_or(SessionRejection::NotInControlMode)?;
                let sends_a_train_on = matches!(
                    command,
                    ControlCommand::SetDestination { .. }
                        | ControlCommand::StartStrategy { .. }
                        | ControlCommand::StartStrategies
                );
                if control_run.ends_once_trains_stand && sends_a_train_on {
                    return Err(SessionRejection::ControlIsEnding);
                }
                let output = control_run
                    .simulation
                    .handle_command(control_run.simulation_time, command)
                    .map_err(SessionRejection::ControlCommandRejected)?;
                control_run.route_simulation_output(output, pending_outcome);
                Ok(SessionReply::Done)
            }
            SessionInput::MarkerHit(hit) => {
                let control_run = self
                    .control_run_mut()
                    .ok_or(SessionRejection::NotInControlMode)?;
                let output = control_run
                    .simulation
                    .handle_marker_hit(control_run.simulation_time, hit)
                    .map_err(SessionRejection::MarkerHitRejected)?;
                control_run.route_simulation_output(output, pending_outcome);
                Ok(SessionReply::Done)
            }
        }
    }

    /// Hands the hardware component an input and takes what it produces.
    fn handle_hardware_input(
        &mut self,
        now: Time,
        input: HardwareInput,
        pending_outcome: &mut PendingOutcome,
    ) -> Result<(), HardwareRejection> {
        let outcome = self.hardware.handle_input(now, input);
        pending_outcome.push_hardware_outputs(outcome.outputs);
        outcome.reply
    }

    /// Passes on what the simulation and the hardware component have for
    /// each other, until neither has more: pulse motor states and committed
    /// legs to the hardware component, marker hits to the simulation. A
    /// leg follows the pulse motor states it was committed with.
    fn route_between_hub_drivers_and_simulation(
        &mut self,
        now: Time,
        pending_outcome: &mut PendingOutcome,
    ) {
        loop {
            let pulse_motor_states = pending_outcome.pulse_motor_states_for_hubs.take();
            let legs = std::mem::take(&mut pending_outcome.legs_for_hub_drivers);
            let marker_hits = std::mem::take(&mut pending_outcome.marker_hits_from_hub_drivers);
            if pulse_motor_states.is_none() && legs.is_empty() && marker_hits.is_empty() {
                break;
            }
            if let Some(pulse_motor_states) = pulse_motor_states {
                let outcome = self
                    .hardware
                    .set_pulse_motor_states(now, pulse_motor_states);
                pending_outcome.push_hardware_outputs(outcome.outputs);
            }
            for (train, leg) in legs {
                let outcome = self.hardware.append_leg(now, train, leg);
                pending_outcome.push_hardware_outputs(outcome.outputs);
            }
            // A hub passes markers in every mode, as when a train is pushed
            // by hand; they count only for the trains of a run it drives.
            let Some(control_run) = self.control_run_mut() else {
                continue;
            };
            for hit in marker_hits {
                if !control_run.hub_driven_trains.contains(&hit.train) {
                    continue;
                }
                control_run.advance_virtual_drivers(pending_outcome);
                let simulation_time = control_run.simulation_time;
                match control_run
                    .simulation
                    .handle_marker_hit(simulation_time, hit)
                {
                    Ok(output) => control_run.route_simulation_output(output, pending_outcome),
                    // The train is not where the simulation has it.
                    Err(_) => {
                        let train = hit.train;
                        pending_outcome
                            .emergency_stop_cause
                            .get_or_insert(EmergencyStopCause::UnaccountedMarkerHit { train });
                    }
                }
            }
        }
    }

    /// Ends control mode, by a command or as an emergency stop: the trains
    /// that hubs drive are stopped and persistent state is what the run
    /// leaves.
    fn end_control(
        &mut self,
        now: Time,
        ending: ControlEnding,
        pending_outcome: &mut PendingOutcome,
    ) {
        let SessionModeState::Control(control_run) = &self.mode_state else {
            return;
        };
        let run = control_run.run;
        let persistent_state = control_run.persistent_state_as_control_ends(ending);
        pending_outcome.updates.push(SessionUpdate::ControlEnded);
        pending_outcome
            .updates
            .push(SessionUpdate::PersistentStateChanged(
                persistent_state.clone(),
            ));
        self.mode_state = SessionModeState::Edit { persistent_state };
        if run == RunKind::Real {
            let outcome = self.hardware.stop_trains(now);
            pending_outcome.push_hardware_outputs(outcome.outputs);
            // A pulse motor is asked a state of in a real run only. It
            // stays as it is, and a hub prepared from here on pulses none.
            let outcome = self
                .hardware
                .set_pulse_motor_states(now, PulseMotorStates::new());
            pending_outcome.push_hardware_outputs(outcome.outputs);
        }
        // What the hubs said in the run that ended reaches no later one,
        // and what the run had yet to tell them is not told.
        pending_outcome.pulse_motor_states_for_hubs = None;
        pending_outcome.legs_for_hub_drivers.clear();
        pending_outcome.marker_hits_from_hub_drivers.clear();
        pending_outcome.emergency_stop_cause = None;
    }

    fn begin_control(
        &mut self,
        now: Time,
        run: RunKind,
        persistent_state: &PersistentState,
        pending_outcome: &mut PendingOutcome,
    ) {
        let simulation = Simulation::new(self.layout_editor.layout().clone(), persistent_state);
        let mut hub_driven_trains = BTreeSet::new();
        if run == RunKind::Real {
            // A new epoch: a pilot hub forgets a fault it raised before the
            // run, as when its train was pushed past a marker by hand.
            let outcome = self.hardware.stop_trains(now);
            pending_outcome.push_hardware_outputs(outcome.outputs);
            // The hardware follows the simulation: every pulse motor whose
            // state is known is put in it.
            let pulse_motor_states = simulation.state().pulse_motor_states.clone();
            let outcome = self
                .hardware
                .set_pulse_motor_states(now, pulse_motor_states);
            pending_outcome.push_hardware_outputs(outcome.outputs);
            hub_driven_trains = simulation
                .layout()
                .trains
                .keys()
                .copied()
                .filter(|train| self.hardware.has_hub_driver(*train))
                .collect();
        }
        // Nothing a hub said before the run counts in it.
        pending_outcome.marker_hits_from_hub_drivers.clear();
        pending_outcome.emergency_stop_cause = None;
        pending_outcome.updates.push(SessionUpdate::ControlBegan {
            run,
            state: Box::new(simulation.state().clone()),
        });
        self.mode_state = SessionModeState::Control(Box::new(ControlRun {
            run,
            layout_is_virtual_only: persistent_state.layout_is_virtual_only,
            simulation,
            hub_driven_trains,
            ends_once_trains_stand: false,
            virtual_drivers: BTreeMap::new(),
            simulation_time: now,
            virtual_drivers_time: now,
            simulation_deadline: None,
        }));
    }

    /// Carries a layout command through the editor and, in control mode,
    /// the simulation: resolved and asked about first, applied by the editor,
    /// then taken by the simulation, as one sequence.
    fn apply_layout_command(
        &mut self,
        now: Time,
        command: LayoutCommand,
        pending_outcome: &mut PendingOutcome,
    ) -> Result<SessionReply, SessionRejection> {
        if let SessionModeState::Connecting { .. } = &self.mode_state {
            return Err(SessionRejection::InConnectingMode);
        }
        if let SessionModeState::Control(control_run) = &self.mode_state {
            let changes = self
                .layout_editor
                .resolve_command(&command)
                .map_err(SessionRejection::LayoutCommandRejected)?;
            control_run
                .simulation
                .can_take_layout_changes(&changes)
                .map_err(SessionRejection::LayoutChangeRefused)?;
        }
        let response = self
            .layout_editor
            .apply_command(command)
            .map_err(SessionRejection::LayoutCommandRejected)?;
        pending_outcome.push_layout_changes(&response.changes);
        let outcome = self.hardware.set_layout(now, self.layout_editor.layout());
        pending_outcome.push_hardware_outputs(outcome.outputs);
        if let SessionModeState::Control(control_run) = &mut self.mode_state {
            let output = control_run
                .simulation
                .handle_layout_changes(control_run.simulation_time, &response.changes);
            control_run.route_simulation_output(output, pending_outcome);
            let trains = &self.layout_editor.layout().trains;
            control_run
                .virtual_drivers
                .retain(|train, _| trains.contains_key(train));
            control_run
                .hub_driven_trains
                .retain(|train| trains.contains_key(train));
        }
        Ok(SessionReply::LayoutEdited(response))
    }
}
