//! The session: the core component that holds one layout while it is open.
//! It owns the editor and, by mode, either the persistent state or the
//! simulation and the virtual drivers, and routes between them. A host
//! passes it inputs with the current time and delivers what comes out. See
//! "The session" in `docs/design/architecture.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::driver::{DriverInstruction, MarkerHit};
use crate::editing::{self, EditResponse, LayoutCommand, LayoutEditor};
use crate::layout::{Layout, LayoutChange};
use crate::persistent::PersistentState;
use crate::primitives::{LogicalBlockID, TrainID};
use crate::simulation::{
    ControlCommand, ControlCommandError, LayoutChangeRefusal, MarkerHitError, Simulation,
    SimulationOutput, SimulationState, StateEvent,
};
use crate::time::{Duration, Time};
use crate::virtual_driver::{SpeedProfile, VirtualDriver};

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
    /// Enter control mode on the layout as it stands.
    BeginControl,
    /// Leave control mode. A train that drives comes to stand where its
    /// committed legs end.
    EndControl,
    /// Record that a train stands in a block, as the user says it does on
    /// the table: a change to persistent state alone. Valid in edit mode;
    /// control mode has a control command for it.
    RelocateTrain {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// A marker hit from outside the session: a hub, or a hand on the
    /// controls. Virtual drivers deliver theirs inside.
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
    /// Control mode began with this control state: a state mirror starts
    /// from it.
    ControlBegan(Box<SimulationState>),
    /// Control mode ended: there is no control state any more.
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
    /// train passes a marker or a deadline of the simulation falls. The host
    /// calls back with `AdvanceTime` then, or sooner.
    pub wake_at: Option<Time>,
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
    pub control_state: Option<SimulationState>,
    /// Persistent state: in edit mode, where the trains stand and how the
    /// switches are set.
    pub persistent_state: PersistentState,
}

/// What exists only while control runs.
#[derive(Clone, Debug)]
struct ControlRun {
    simulation: Simulation,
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
    /// Persistent state is what control state says, and is not held apart
    /// from it.
    Control(Box<ControlRun>),
}

#[derive(Clone, Debug)]
pub struct Session {
    layout_editor: LayoutEditor,
    mode_state: SessionModeState,
}

/// Collects what an input produces while it is handled.
#[derive(Default)]
struct PendingOutcome {
    updates: Vec<SessionUpdate>,
    virtual_marker_hit_errors: Vec<MarkerHitError>,
}

impl PendingOutcome {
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
    /// Hands the simulation's output on: instructions to the drivers, events
    /// to the pending outcome, the deadline kept.
    fn route_simulation_output(
        &mut self,
        output: SimulationOutput,
        pending_outcome: &mut PendingOutcome,
    ) {
        for instruction in output.driver_instructions {
            match instruction {
                DriverInstruction::AppendLeg { train, leg } => self
                    .virtual_drivers
                    .entry(train)
                    .or_insert_with(|| VirtualDriver::new(train, SpeedProfile::default()))
                    .append_leg(leg),
            }
        }
        self.simulation_deadline = output.wake_at;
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
    /// stands and how the switches are set.
    fn persistent_state(&self) -> PersistentState {
        let state = self.simulation.state();
        PersistentState {
            trains: state
                .train_states
                .iter()
                .map(|(&train, train_state)| (train, train_state.position_block()))
                .collect(),
            switches: state.switch_positions.clone(),
        }
    }

    /// Persistent state as control ends. Every train is driven virtually,
    /// so one that drives is taken to have driven on: it stands where its
    /// committed legs end, in a block it holds.
    fn persistent_state_as_control_ends(&self) -> PersistentState {
        let state = self.simulation.state();
        PersistentState {
            trains: state
                .train_states
                .iter()
                .map(|(&train, train_state)| (train, train_state.plan_root()))
                .collect(),
            switches: state.switch_positions.clone(),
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
    /// Opens `layout` in edit mode with the persistent state kept beside it.
    pub fn new(layout: Layout, persistent_state: PersistentState) -> Self {
        Session {
            layout_editor: LayoutEditor::new(layout),
            mode_state: SessionModeState::Edit { persistent_state },
        }
    }

    /// Opens a working copy that differs from its saved copy: the layout
    /// counts as unsaved until it is saved.
    pub fn new_with_unsaved_layout(layout: Layout, persistent_state: PersistentState) -> Self {
        Session {
            layout_editor: LayoutEditor::new_with_unsaved_layout(layout),
            mode_state: SessionModeState::Edit { persistent_state },
        }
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
            SessionModeState::Edit { persistent_state } => persistent_state.clone(),
            SessionModeState::Control(control_run) => control_run.persistent_state(),
        }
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
            control_state: self
                .simulation()
                .map(|simulation| simulation.state().clone()),
            persistent_state: self.persistent_state(),
        }
    }

    fn control_run(&self) -> Option<&ControlRun> {
        match &self.mode_state {
            SessionModeState::Control(control_run) => Some(control_run),
            SessionModeState::Edit { .. } => None,
        }
    }

    fn control_run_mut(&mut self) -> Option<&mut ControlRun> {
        match &mut self.mode_state {
            SessionModeState::Control(control_run) => Some(control_run),
            SessionModeState::Edit { .. } => None,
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
        let reply = self.dispatch_input(now, input, &mut pending_outcome);
        SessionOutcome {
            updates: pending_outcome.updates,
            reply,
            wake_at: self.control_run().and_then(ControlRun::next_event_time),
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
                self.apply_layout_command(command, pending_outcome)
            }
            SessionInput::BeginControl => {
                let SessionModeState::Edit { persistent_state } = &self.mode_state else {
                    return Err(SessionRejection::AlreadyInControlMode);
                };
                let simulation =
                    Simulation::new(self.layout_editor.layout().clone(), persistent_state);
                pending_outcome
                    .updates
                    .push(SessionUpdate::ControlBegan(Box::new(
                        simulation.state().clone(),
                    )));
                self.mode_state = SessionModeState::Control(Box::new(ControlRun {
                    simulation,
                    virtual_drivers: BTreeMap::new(),
                    simulation_time: now,
                    virtual_drivers_time: now,
                    simulation_deadline: None,
                }));
                Ok(SessionReply::Done)
            }
            SessionInput::EndControl => {
                let Some(control_run) = self.control_run() else {
                    return Err(SessionRejection::NotInControlMode);
                };
                let persistent_state = control_run.persistent_state_as_control_ends();
                self.mode_state = SessionModeState::Edit {
                    persistent_state: persistent_state.clone(),
                };
                pending_outcome.updates.push(SessionUpdate::ControlEnded);
                pending_outcome
                    .updates
                    .push(SessionUpdate::PersistentStateChanged(persistent_state));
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

    /// Carries a layout command through the editor and, in control mode,
    /// the simulation: resolved and asked about first, applied by the editor,
    /// then taken by the simulation, as one sequence.
    fn apply_layout_command(
        &mut self,
        command: LayoutCommand,
        pending_outcome: &mut PendingOutcome,
    ) -> Result<SessionReply, SessionRejection> {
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
        if let SessionModeState::Control(control_run) = &mut self.mode_state {
            let output = control_run
                .simulation
                .handle_layout_changes(control_run.simulation_time, &response.changes);
            control_run.route_simulation_output(output, pending_outcome);
            let trains = &self.layout_editor.layout().trains;
            control_run
                .virtual_drivers
                .retain(|train, _| trains.contains_key(train));
        }
        Ok(SessionReply::LayoutEdited(response))
    }
}
