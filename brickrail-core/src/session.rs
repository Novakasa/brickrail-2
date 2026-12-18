//! The session: the core component that holds one layout while it is open.
//! It owns the editor, the persistent state and, in control mode, the
//! simulation and the virtual drivers, and routes between them. A host
//! passes it inputs with the current time and delivers what comes out. See
//! "The session" in `docs/design/architecture.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::driver::{DriverInstruction, MarkerHit};
use crate::editing::{self, EditResponse, Editor, LayoutCommand};
use crate::layout::{Layout, LayoutChange};
use crate::persistent::PersistentState;
use crate::primitives::{LogicalBlockID, TrainID};
use crate::simulation::{
    ChangeRefusal, CommandError, ControlCommand, MarkerHitError, Output, Simulation,
    SimulationState, StateEvent,
};
use crate::time::{Duration, Time};
use crate::virtual_driver::{SpeedProfile, VirtualDriver};

/// Something that reaches the session from outside. Every input carries the
/// current time beside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Input {
    /// Edit the layout. In control mode only within what the simulation can
    /// take.
    Layout(LayoutCommand),
    /// Ask the simulation for something. Valid in control mode.
    Control(ControlCommand),
    /// Enter control mode on the layout as it stands.
    BeginControl,
    /// Leave control mode. A train that drives comes to stand where its
    /// committed legs end.
    EndControl,
    /// Record that a train stands in a block, as the user says it does on
    /// the table: a change to persistent state alone. Valid in edit mode;
    /// control mode has a control command for it.
    Relocate {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// A marker hit from outside the session: a hub, or a hand on the
    /// controls. Virtual drivers deliver theirs inside.
    MarkerHit(MarkerHit),
    /// Nothing happened but time.
    Advance,
}

/// One step of what every holder of the mirrors has to follow, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Update {
    /// Layout changes, for layout mirrors.
    Changes(Vec<LayoutChange>),
    /// State events, for state mirrors.
    Events(Vec<StateEvent>),
    /// Control mode began with this control state: a state mirror starts
    /// from it.
    ControlBegan(Box<SimulationState>),
    /// Control mode ended: there is no control state any more.
    ControlEnded,
    /// Persistent state is now this. Sent in edit mode, where no control
    /// state says where the trains stand: as control ends, and whenever
    /// persistent state changes after.
    Recorded(PersistentState),
}

/// What the sender of an accepted input is answered with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Reply {
    Done,
    /// A layout command was applied.
    Edit(EditResponse),
}

/// Why an input was not carried out. Nothing it asked for has happened.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub enum Rejection {
    /// The layout command does not resolve.
    Layout(editing::Rejection),
    /// The simulation cannot take the command's changes while it runs.
    Refused(ChangeRefusal),
    Control(CommandError),
    MarkerHit(MarkerHitError),
    /// The input is valid in control mode only.
    NotInControl,
    AlreadyInControl,
    /// The input is valid in edit mode only.
    InControl,
}

/// What one input produced.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Outcome {
    /// For every client, in order. Time that passed before the input was
    /// handled may have produced updates even where the input is rejected.
    pub updates: Vec<Update>,
    /// For the sender of the input.
    pub reply: Result<Reply, Rejection>,
    /// The next time at which something happens without an input: a virtual
    /// train passes a marker or a deadline of the simulation falls. The host
    /// calls back with `Advance` then, or sooner.
    pub wake_at: Option<Time>,
    /// Whether persistent state differs from what it was before the input:
    /// the host's cue to write it.
    pub persistent_changed: bool,
    /// Marker hits from virtual drivers that the simulation could not
    /// account for. Always a defect in the core.
    pub faults: Vec<MarkerHitError>,
}

/// The layout, whether it has unsaved changes and, in control mode, the
/// control state: what a client that connects starts from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Snapshot {
    pub layout: Layout,
    /// Whether the layout differs from what was last saved.
    pub dirty: bool,
    pub state: Option<SimulationState>,
    /// Persistent state: in edit mode, where the trains stand and how the
    /// switches are set.
    pub persistent: PersistentState,
}

/// What exists only while control runs.
#[derive(Clone, Debug)]
struct Control {
    simulation: Simulation,
    drivers: BTreeMap<TrainID, VirtualDriver>,
    /// The time the simulation has been brought up to.
    now: Time,
    /// The time the drivers have been advanced to. They are advanced only
    /// to a happening or to an input that reaches the simulation, never for
    /// time passing alone, so where a train is at a happening does not
    /// depend on how often the host called in between.
    driven_to: Time,
    /// The deadline the simulation last asked to be woken at.
    deadline: Option<Time>,
}

#[derive(Clone, Debug)]
pub struct Session {
    editor: Editor,
    persistent: PersistentState,
    control: Option<Control>,
}

/// Collects what an input produces while it is handled.
#[derive(Default)]
struct Collected {
    updates: Vec<Update>,
    faults: Vec<MarkerHitError>,
}

impl Collected {
    fn changes(&mut self, changes: &[LayoutChange]) {
        if !changes.is_empty() {
            self.updates.push(Update::Changes(changes.to_vec()));
        }
    }

    /// Adds events to the run of events at the end, or starts one.
    fn events(&mut self, events: Vec<StateEvent>) {
        if events.is_empty() {
            return;
        }
        match self.updates.last_mut() {
            Some(Update::Events(run)) => run.extend(events),
            _ => self.updates.push(Update::Events(events)),
        }
    }
}

impl Control {
    /// Hands the simulation's output on: instructions to the drivers, events
    /// to the collection, the deadline kept.
    fn route(&mut self, out: Output, collected: &mut Collected) {
        for instruction in out.instructions {
            match instruction {
                DriverInstruction::AppendLeg { train, leg } => self
                    .drivers
                    .entry(train)
                    .or_insert_with(|| VirtualDriver::new(train, SpeedProfile::default()))
                    .append_leg(leg),
            }
        }
        self.deadline = out.wake_at;
        collected.events(out.events);
    }

    /// The next time at which a driver passes a marker or the simulation's
    /// deadline falls. Whole milliseconds, never earlier than the happening
    /// itself and always after `now`, so that advancing to it makes progress.
    fn next_happening(&self) -> Option<Time> {
        let soonest = self.now + Duration::from_millis(1);
        let next_hit = self
            .drivers
            .values()
            .filter_map(VirtualDriver::time_to_next_hit)
            .min()
            .map(|wait| {
                let millis = (wait.as_secs_f64() * 1000.0).ceil() as u64;
                (self.driven_to + Duration::from_millis(millis)).max(soonest)
            });
        let deadline = self.deadline.map(|deadline| deadline.max(soonest));
        match (next_hit, deadline) {
            (Some(hit), Some(deadline)) => Some(hit.min(deadline)),
            (hit, deadline) => hit.or(deadline),
        }
    }

    /// Advances the drivers to `now` and delivers the markers they passed.
    fn drive_to_now(&mut self, collected: &mut Collected) {
        let elapsed = self.now.since(self.driven_to);
        self.driven_to = self.now;
        if elapsed.is_zero() {
            return;
        }
        let hits: Vec<MarkerHit> = self
            .drivers
            .values_mut()
            .flat_map(|driver| driver.advance(elapsed))
            .collect();
        for hit in hits {
            match self.simulation.marker_hit(self.now, hit) {
                Ok(out) => self.route(out, collected),
                Err(fault) => collected.faults.push(fault),
            }
        }
    }

    /// Brings the simulation up to `to`, delivering each marker hit and each
    /// deadline at the time it falls, in order.
    fn advance_to(&mut self, to: Time, collected: &mut Collected) {
        while self.now < to {
            match self.next_happening() {
                Some(next) if next <= to => {
                    self.now = next;
                    self.drive_to_now(collected);
                    if self.deadline.is_some_and(|deadline| deadline <= self.now) {
                        let out = self.simulation.tick(self.now);
                        self.route(out, collected);
                    }
                }
                _ => self.now = to,
            }
        }
    }
}

impl Session {
    /// Opens `layout` in edit mode with the persistent state kept beside it.
    pub fn new(layout: Layout, persistent: PersistentState) -> Self {
        Session {
            editor: Editor::new(layout),
            persistent,
            control: None,
        }
    }

    /// Opens a working copy that differs from its saved copy: the layout
    /// counts as unsaved until it is saved.
    pub fn unsaved(layout: Layout, persistent: PersistentState) -> Self {
        Session {
            editor: Editor::unsaved(layout),
            persistent,
            control: None,
        }
    }

    /// Whether the layout differs from what was last saved.
    pub fn is_dirty(&self) -> bool {
        self.editor.is_dirty()
    }

    pub fn layout(&self) -> &Layout {
        self.editor.layout()
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// Records that the layout as it stands has been saved.
    pub fn mark_saved(&mut self) {
        self.editor.mark_saved();
    }

    pub fn persistent(&self) -> &PersistentState {
        &self.persistent
    }

    pub fn in_control(&self) -> bool {
        self.control.is_some()
    }

    /// The simulation, while control runs.
    pub fn simulation(&self) -> Option<&Simulation> {
        self.control.as_ref().map(|control| &control.simulation)
    }

    /// A train's virtual driver, once it has been handed a leg.
    pub fn driver(&self, train: TrainID) -> Option<&VirtualDriver> {
        self.control.as_ref()?.drivers.get(&train)
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            layout: self.layout().clone(),
            dirty: self.is_dirty(),
            state: self
                .simulation()
                .map(|simulation| simulation.state().clone()),
            persistent: self.persistent.clone(),
        }
    }

    /// Handles an input at `now`. Time that has passed since the last input
    /// is played out first, so the input meets the state it would have met
    /// had the host called at every instant in between.
    pub fn handle(&mut self, now: Time, input: Input) -> Outcome {
        let before = self.persistent.clone();
        let mut collected = Collected::default();
        if let Some(control) = &mut self.control {
            control.advance_to(now, &mut collected);
        }
        if let Some(control) = self.control.as_mut().filter(|_| input != Input::Advance) {
            control.drive_to_now(&mut collected);
        }
        let reply = self.dispatch(now, input, &mut collected);
        self.record();
        Outcome {
            updates: collected.updates,
            reply,
            wake_at: self.control.as_ref().and_then(Control::next_happening),
            persistent_changed: self.persistent != before,
            faults: collected.faults,
        }
    }

    fn dispatch(
        &mut self,
        now: Time,
        input: Input,
        collected: &mut Collected,
    ) -> Result<Reply, Rejection> {
        match input {
            Input::Advance => Ok(Reply::Done),
            Input::Layout(command) => self.edit(command, collected),
            Input::BeginControl => {
                if self.control.is_some() {
                    return Err(Rejection::AlreadyInControl);
                }
                let simulation = Simulation::new(self.layout().clone(), &self.persistent);
                collected
                    .updates
                    .push(Update::ControlBegan(Box::new(simulation.state().clone())));
                self.control = Some(Control {
                    simulation,
                    drivers: BTreeMap::new(),
                    now,
                    driven_to: now,
                    deadline: None,
                });
                Ok(Reply::Done)
            }
            Input::EndControl => {
                if self.control.is_none() {
                    return Err(Rejection::NotInControl);
                }
                self.record();
                // Every train is driven virtually, so one that drives is
                // taken to have driven on: it stands where its committed
                // legs end, in a block it holds.
                if let Some(control) = self.control.take() {
                    for (&train, state) in &control.simulation.state().trains {
                        self.persistent.trains.insert(train, state.plan_root());
                    }
                }
                collected.updates.push(Update::ControlEnded);
                collected
                    .updates
                    .push(Update::Recorded(self.persistent.clone()));
                Ok(Reply::Done)
            }
            Input::Relocate { train, block } => {
                if self.control.is_some() {
                    return Err(Rejection::InControl);
                }
                // The train is moved as control would move it, from where
                // control would begin with it: what that refuses is refused.
                let mut resting = Simulation::new(self.layout().clone(), &self.persistent);
                resting
                    .command(now, ControlCommand::RelocateTrain { train, block })
                    .map_err(Rejection::Control)?;
                self.persistent.trains.insert(train, block);
                collected
                    .updates
                    .push(Update::Recorded(self.persistent.clone()));
                Ok(Reply::Done)
            }
            Input::Control(command) => {
                let control = self.control.as_mut().ok_or(Rejection::NotInControl)?;
                let out = control
                    .simulation
                    .command(control.now, command)
                    .map_err(Rejection::Control)?;
                control.route(out, collected);
                Ok(Reply::Done)
            }
            Input::MarkerHit(hit) => {
                let control = self.control.as_mut().ok_or(Rejection::NotInControl)?;
                let out = control
                    .simulation
                    .marker_hit(control.now, hit)
                    .map_err(Rejection::MarkerHit)?;
                control.route(out, collected);
                Ok(Reply::Done)
            }
        }
    }

    /// Carries a layout command through the editor and, in control mode,
    /// the simulation: resolved and asked about first, applied by the editor,
    /// then taken by the simulation, as one sequence.
    fn edit(
        &mut self,
        command: LayoutCommand,
        collected: &mut Collected,
    ) -> Result<Reply, Rejection> {
        if let Some(control) = &self.control {
            let changes = self.editor.resolve(&command).map_err(Rejection::Layout)?;
            control
                .simulation
                .can_take(&changes)
                .map_err(Rejection::Refused)?;
        }
        let response = self.editor.command(command).map_err(Rejection::Layout)?;
        collected.changes(&response.changes);
        if let Some(control) = &mut self.control {
            let out = control
                .simulation
                .layout_changed(control.now, &response.changes);
            control.route(out, collected);
            let trains = &self.editor.layout().trains;
            control
                .drivers
                .retain(|train, _| trains.contains_key(train));
        }
        Ok(Reply::Edit(response))
    }

    /// Brings persistent state up to what control state says. Outside
    /// control mode it keeps what the last run left.
    fn record(&mut self) {
        let Some(control) = &self.control else {
            return;
        };
        let state = control.simulation.state();
        self.persistent = PersistentState {
            trains: state
                .trains
                .iter()
                .map(|(&train, train_state)| (train, train_state.position()))
                .collect(),
            switches: state.switches.clone(),
        };
    }
}
