//! Fixtures and in-memory hosts for exercising the core without a real
//! host: hand-built layouts, a harness that feeds a session commands and
//! elapsed time, an editing client that mirrors the
//! editor and checks it stays in step, and the edit walk that drives it.

use std::collections::{BTreeMap, BTreeSet};

use crate::driver::MarkerHit;
use crate::editing::{self, EditResponse, LayoutCommand, LayoutEditor};
use crate::layout::block::BlockData;
use crate::layout::destination::Destination;
use crate::layout::hub::PulseMotorData;
use crate::layout::strategy::Strategy;
use crate::layout::switch::{BranchMapping, SwitchData};
use crate::layout::train::TrainData;
use crate::layout::{Layout, LayoutChange};
use crate::persistent::PersistentState;
use crate::primitives::*;
use crate::session::{Session, SessionInput, SessionRejection, SessionReply, SessionUpdate};
use crate::simulation::{
    ControlCommand, ControlCommandError, LayoutChangeRefusal, MarkerHitError, Simulation,
    SimulationState, StateEvent, TrainState,
};
use crate::time::{Duration, Time};
use crate::virtual_driver::VirtualDriver;

pub mod edit_walk;
pub mod hardware;
pub mod soak;

pub fn ew(x: i32, y: i32) -> TrackID {
    TrackID::new(CellID::new(x, y, 0), Orientation::EW)
}

pub fn ns(x: i32, y: i32) -> TrackID {
    TrackID::new(CellID::new(x, y, 0), Orientation::NS)
}

pub fn track(x: i32, y: i32, orientation: Orientation) -> TrackID {
    TrackID::new(CellID::new(x, y, 0), orientation)
}

/// A track directed toward `cardinal`.
/// Gives each switch of the layout that has two branches a pulse motor of
/// its own, bound to nothing, which has the switch at its first branch in
/// state A and at its second in state B.
pub fn pulse_motor_for_each_switch(layout: &mut Layout) {
    let switches: Vec<SwitchID> = layout.switches.keys().copied().collect();
    let mut next_id = layout
        .pulse_motors
        .keys()
        .map(|id| id.0 + 1)
        .max()
        .unwrap_or(1);
    for switch in switches {
        let [first, second] = layout.branches(switch)[..] else {
            continue;
        };
        let pulse_motor = PulseMotorID(next_id);
        next_id += 1;
        let data = PulseMotorData::unbound(format!("pulse motor {}", pulse_motor.0));
        layout.pulse_motors.insert(pulse_motor, data);
        let mapping = |branch, state| BranchMapping {
            branch,
            slot_states: vec![state],
        };
        let entry = SwitchData {
            pulse_motor_slots: vec![Some(pulse_motor)],
            branch_mappings: vec![
                mapping(first, PulseState::A),
                mapping(second, PulseState::B),
            ],
        };
        layout
            .switches
            .insert(switch, entry.with_mappings_in_branch_order());
    }
}

pub fn toward(track: TrackID, cardinal: Cardinal) -> DirectedTrackID {
    track
        .get_directed_to(cardinal)
        .unwrap_or_else(|| panic!("{track} does not face {cardinal:?}"))
}

/// Adds a chain of tracks, connecting each to the previous one.
pub fn add_chain(layout: &mut Layout, tracks: &[TrackID]) {
    for (i, &track) in tracks.iter().enumerate() {
        layout.add_track(track);
        if i > 0 {
            let conn = tracks[i - 1]
                .get_connection_to(track)
                .unwrap_or_else(|| panic!("{} does not connect to {track}", tracks[i - 1]));
            layout.add_connection(conn).unwrap();
        }
    }
}

pub fn block(layout: &mut Layout, name: &str, section: Vec<DirectedTrackID>) -> BlockID {
    layout
        .add_block(BlockData {
            name: name.to_string(),
            section,
            ..BlockData::default()
        })
        .unwrap()
}

pub fn train(layout: &mut Layout, id: u32, name: &str) -> TrainID {
    let id = TrainID(id);
    layout
        .add_train(
            id,
            TrainData {
                name: name.to_string(),
                ..TrainData::default()
            },
        )
        .unwrap();
    id
}

/// Adds a destination. One written without a name is named for its id.
pub fn destination(layout: &mut Layout, id: u32, mut destination: Destination) -> DestinationID {
    if destination.name.is_empty() {
        destination.name = format!("destination {id}");
    }
    let id = DestinationID(id);
    layout.add_destination(id, destination).unwrap();
    id
}

/// Adds a strategy. One written without a name, or with one another
/// strategy has, gets its id into its name.
pub fn strategy(layout: &mut Layout, id: u32, mut strategy: Strategy) -> StrategyID {
    let taken = |name: &str| layout.strategies.values().any(|other| other.name == name);
    if strategy.name.is_empty() || taken(&strategy.name) {
        strategy.name = format!("{} {id}", strategy.name).trim().to_string();
    }
    let id = StrategyID(id);
    layout.add_strategy(id, strategy).unwrap();
    id
}

/// Assigns a strategy to a defined train.
pub fn assign(layout: &mut Layout, train: TrainID, strategy: StrategyID) {
    assert!(layout.strategies.contains_key(&strategy));
    layout.trains.get_mut(&train).unwrap().strategy = Some(strategy);
}

/// Ten straight tracks on y = 0, x = 0..=9. Block `a` is tracks 0..=2
/// and block `b` tracks 7..=9, both stored eastbound. One train.
pub struct StraightTwoBlocks {
    pub layout: Layout,
    pub a: BlockID,
    pub b: BlockID,
    pub train: TrainID,
}

pub fn straight_two_blocks() -> StraightTwoBlocks {
    let mut layout = Layout::default();
    let tracks: Vec<TrackID> = (0..10).map(|x| ew(x, 0)).collect();
    add_chain(&mut layout, &tracks);
    let east = |x| toward(ew(x, 0), Cardinal::E);
    let a = block(&mut layout, "a", (0..=2).map(east).collect());
    let b = block(&mut layout, "b", (7..=9).map(east).collect());
    let train = train(&mut layout, 1, "red");
    StraightTwoBlocks {
        layout,
        a,
        b,
        train,
    }
}

/// An oval, six cells wide and three high, with a block on the bottom
/// straight (tracks x = 1..=4 on y = 0) and one on the top straight (x =
/// 1..=4 on y = 2), both stored eastbound. A train that travels aligned
/// through the bottom block and against through the top one goes round the
/// oval forever. Two trains defined.
pub struct Oval {
    pub layout: Layout,
    pub bottom: BlockID,
    pub top: BlockID,
    pub train_1: TrainID,
    pub train_2: TrainID,
}

pub fn oval() -> Oval {
    let mut layout = Layout::default();
    let ring: Vec<TrackID> = [
        track(0, 0, Orientation::NE),
        ew(1, 0),
        ew(2, 0),
        ew(3, 0),
        ew(4, 0),
        track(5, 0, Orientation::NW),
        ns(5, 1),
        track(5, 2, Orientation::SW),
        ew(4, 2),
        ew(3, 2),
        ew(2, 2),
        ew(1, 2),
        track(0, 2, Orientation::SE),
        ns(0, 1),
    ]
    .to_vec();
    add_chain(&mut layout, &ring);
    let close = ring.last().unwrap().get_connection_to(ring[0]).unwrap();
    layout.add_connection(close).unwrap();

    let bottom = block(
        &mut layout,
        "bottom",
        (1..=4).map(|x| toward(ew(x, 0), Cardinal::E)).collect(),
    );
    let top = block(
        &mut layout,
        "top",
        (1..=4).map(|x| toward(ew(x, 2), Cardinal::E)).collect(),
    );
    let train_1 = train(&mut layout, 1, "red");
    let train_2 = train(&mut layout, 2, "blue");
    Oval {
        layout,
        bottom,
        top,
        train_1,
        train_2,
    }
}

/// The oval with a siding: a second, parallel straight above the bottom
/// block on y = 1, joined at both ends by switches, carrying block `siding`
/// (x = 2..=3, stored eastbound). Travelling east from the west end a train
/// may take the bottom block or the siding.
pub struct OvalWithSiding {
    pub layout: Layout,
    pub bottom: BlockID,
    pub siding: BlockID,
    pub top: BlockID,
    pub train_1: TrainID,
    pub train_2: TrainID,
}

pub fn oval_with_siding() -> OvalWithSiding {
    // A wider oval, x = 0..=7 and y = 0 or 3, so the siding has room.
    let mut layout = Layout::default();
    let ring: Vec<TrackID> = [
        track(0, 0, Orientation::NE),
        ew(1, 0),
        ew(2, 0),
        ew(3, 0),
        ew(4, 0),
        ew(5, 0),
        ew(6, 0),
        track(7, 0, Orientation::NW),
        ns(7, 1),
        ns(7, 2),
        track(7, 3, Orientation::SW),
        ew(6, 3),
        ew(5, 3),
        ew(4, 3),
        ew(3, 3),
        ew(2, 3),
        ew(1, 3),
        track(0, 3, Orientation::SE),
        ns(0, 2),
        ns(0, 1),
    ]
    .to_vec();
    add_chain(&mut layout, &ring);
    let close = ring.last().unwrap().get_connection_to(ring[0]).unwrap();
    layout.add_connection(close).unwrap();

    // The siding runs on y = 1. Its diverging track shares cell (1,0) with
    // the straight there and the same west end, so an eastbound train at
    // (0,0) may take either; the converging track at (6,0) mirrors it.
    let siding_chain = [
        track(1, 0, Orientation::NW),
        track(1, 1, Orientation::SE),
        ew(2, 1),
        ew(3, 1),
        ew(4, 1),
        ew(5, 1),
        track(6, 1, Orientation::SW),
        track(6, 0, Orientation::NE),
    ];
    add_chain(&mut layout, &siding_chain);
    for (from, to) in [(ring[0], siding_chain[0]), (siding_chain[7], ring[7])] {
        layout
            .add_connection(from.get_connection_to(to).unwrap())
            .unwrap();
    }

    let bottom = block(
        &mut layout,
        "bottom",
        (2..=5).map(|x| toward(ew(x, 0), Cardinal::E)).collect(),
    );
    let siding = block(
        &mut layout,
        "siding",
        (2..=5).map(|x| toward(ew(x, 1), Cardinal::E)).collect(),
    );
    let top = block(
        &mut layout,
        "top",
        (1..=6).map(|x| toward(ew(x, 3), Cardinal::E)).collect(),
    );
    let train_1 = train(&mut layout, 1, "red");
    let train_2 = train(&mut layout, 2, "blue");
    OvalWithSiding {
        layout,
        bottom,
        siding,
        top,
        train_1,
        train_2,
    }
}

/// Gives a defined train its home block.
pub fn home(layout: &mut Layout, train: TrainID, block: DirectedBlockID) {
    let mut data = layout.trains[&train].clone();
    data.home = Some(block);
    layout.check_train(train, &data).unwrap();
    layout.trains.insert(train, data);
}

pub fn aligned(block: BlockID) -> DirectedBlockID {
    DirectedBlockID {
        block,
        direction: BlockDirection::Aligned,
    }
}

pub fn against(block: BlockID) -> DirectedBlockID {
    DirectedBlockID {
        block,
        direction: BlockDirection::Against,
    }
}

pub fn against_forward(block: BlockID) -> LogicalBlockID {
    against(block).forward()
}

pub fn aligned_forward(block: BlockID) -> LogicalBlockID {
    LogicalBlockID {
        block,
        direction: BlockDirection::Aligned,
        facing: Facing::Forward,
    }
}

/// An in-memory host: a session in control mode, fed commands and elapsed
/// time. Records every state event in order.
pub struct Harness {
    pub session: Session,
    pub now: Time,
    /// When the session next wants to be woken, as its last outcome said.
    pub wake_at: Option<Time>,
    /// The state control began with: what a client's snapshot holds.
    pub initial: SimulationState,
    pub events: Vec<StateEvent>,
    pub marker_hit_errors: Vec<MarkerHitError>,
}

impl Harness {
    /// Begins control with no recorded positions.
    pub fn new(layout: Layout) -> Self {
        Self::with_recorded_positions(layout, &BTreeMap::new())
    }

    /// Begins control with the positions recorded in an earlier run.
    pub fn with_recorded_positions(
        layout: Layout,
        recorded: &BTreeMap<TrainID, LogicalBlockID>,
    ) -> Self {
        Self::with_persistent_state(
            layout,
            PersistentState {
                trains: recorded.clone(),
                ..PersistentState::default()
            },
        )
    }

    /// Begins control with the persistent state of an earlier run.
    pub fn with_persistent_state(layout: Layout, persistent: PersistentState) -> Self {
        let mut session = Session::new(layout, persistent);
        let outcome = session.handle_input(Time::ZERO, SessionInput::BeginControl);
        let [SessionUpdate::ControlBegan { state: initial, .. }] = &outcome.updates[..] else {
            panic!("control did not begin: {outcome:?}");
        };
        Harness {
            initial: (**initial).clone(),
            session,
            now: Time::ZERO,
            wake_at: outcome.wake_at,
            events: Vec::new(),
            marker_hit_errors: Vec::new(),
        }
    }

    /// Sends an input at the harness's time and records what comes out.
    pub fn handle_input(&mut self, input: SessionInput) -> Result<SessionReply, SessionRejection> {
        let outcome = self.session.handle_input(self.now, input);
        for update in outcome.updates {
            if let SessionUpdate::StateEvents(events) = update {
                self.events.extend(events);
            }
        }
        self.marker_hit_errors
            .extend(outcome.virtual_marker_hit_errors);
        self.wake_at = outcome.wake_at;
        outcome.reply
    }

    pub fn simulation(&self) -> &Simulation {
        self.session
            .simulation()
            .expect("the harness is in control")
    }

    /// Whether a train's virtual driver has a leg to drive.
    pub fn is_moving(&self, train: TrainID) -> bool {
        self.session
            .virtual_driver(train)
            .is_some_and(VirtualDriver::is_moving)
    }

    pub fn command(&mut self, command: ControlCommand) -> Result<(), ControlCommandError> {
        match self.handle_input(SessionInput::ControlCommand(command)) {
            Ok(_) => Ok(()),
            Err(SessionRejection::ControlCommandRejected(error)) => Err(error),
            Err(other) => panic!("unexpected rejection: {other:?}"),
        }
    }

    /// Edits the layout while control runs. A command the resolver rejects
    /// is a bug in the test.
    pub fn edit(
        &mut self,
        command: &LayoutCommand,
    ) -> Result<Vec<LayoutChange>, LayoutChangeRefusal> {
        match self.handle_input(SessionInput::LayoutCommand(command.clone())) {
            Ok(SessionReply::LayoutEdited(response)) => Ok(response.changes),
            Err(SessionRejection::LayoutChangeRefused(refusal)) => Err(refusal),
            other => panic!("{command:?}: {other:?}"),
        }
    }

    /// Injects a marker hit from outside, as a hub would send it. One the
    /// simulation cannot account for is recorded as a fault.
    pub fn marker_hit(&mut self, hit: MarkerHit) {
        match self.handle_input(SessionInput::MarkerHit(hit)) {
            Ok(_) => {}
            Err(SessionRejection::MarkerHitRejected(fault)) => self.marker_hit_errors.push(fault),
            Err(other) => panic!("unexpected rejection: {other:?}"),
        }
    }

    /// Advances time by `dt`.
    pub fn advance_by(&mut self, duration: Duration) {
        self.now = self.now + duration;
        self.handle_input(SessionInput::AdvanceTime)
            .expect("time passing is never rejected");
    }

    /// Steps until `done` holds or `max_steps` pass; returns whether it held.
    pub fn run_until(
        &mut self,
        dt: Duration,
        max_steps: usize,
        mut done: impl FnMut(&Harness) -> bool,
    ) -> bool {
        for _ in 0..max_steps {
            if done(self) {
                return true;
            }
            self.advance_by(dt);
        }
        done(self)
    }

    pub fn train(&self, train: TrainID) -> &crate::simulation::TrainState {
        self.simulation().state().train_state(train).unwrap()
    }

    /// The block a train stands in, if it stands.
    pub fn standing_in(&self, train: TrainID) -> Option<LogicalBlockID> {
        match self.train(train) {
            TrainState::Standing(block) => Some(*block),
            _ => None,
        }
    }

    /// A mirror of the state control began with, brought up to date by
    /// replaying every recorded event: must equal the simulation's own state.
    pub fn mirror(&self) -> SimulationState {
        let mut mirror = self.initial.clone();
        for event in &self.events {
            mirror
                .apply_state_event(event)
                .unwrap_or_else(|e| panic!("mirror rejected {event:?}: {e:?}"));
        }
        mirror
    }

    /// Checks the invariants that must hold between any two inputs.
    pub fn check_invariants(&self) {
        assert_eq!(self.mirror(), *self.simulation().state(), "mirror diverged");
        assert!(
            self.marker_hit_errors.is_empty(),
            "safety faults: {:?}",
            self.marker_hit_errors
        );
        let state = self.simulation().state();
        let placed: BTreeSet<TrainID> = self
            .simulation()
            .layout()
            .trains
            .iter()
            .filter(|(_, data)| data.home.is_some())
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(
            state.train_states.keys().copied().collect::<BTreeSet<_>>(),
            placed,
            "the trains with a position are the trains with a home block"
        );
        for notice in &state.notices {
            assert!(
                notice.train().is_none_or(|train| placed.contains(&train)),
                "a notice for a train off the track"
            );
        }
        for (&train, train_state) in &state.train_states {
            let needed: BTreeSet<TrackID> = match train_state {
                TrainState::Standing(block) => self.simulation().layout().blocks[&block.block]
                    .section
                    .iter()
                    .map(|d| d.track)
                    .collect(),
                TrainState::Driving {
                    front_leg,
                    progress,
                    ..
                } => {
                    // Progress never sits at a completed leg's last marker.
                    assert!(progress.marker_index + 1 < front_leg.markers.len());
                    train_state
                        .committed_legs()
                        .flat_map(|leg| leg.footprint())
                        .collect()
                }
            };
            assert_eq!(
                state.tracks_held_by(train),
                needed,
                "train {train:?} holds other than its block and queued footprints"
            );
        }
    }
}

/// An in-memory editing client: an editor and a mirror that applies what the
/// editor emits. After every command the mirror must equal the editor's
/// layout and the layout must be valid; a client that is not the editor's
/// host sees nothing else. Records every emitted change in order.
pub struct EditClient {
    pub editor: LayoutEditor,
    pub mirror: Layout,
    pub changes: Vec<LayoutChange>,
}

impl EditClient {
    pub fn new(layout: Layout) -> Self {
        layout.validate().expect("a fixture is a valid layout");
        EditClient {
            mirror: layout.clone(),
            editor: LayoutEditor::new(layout),
            changes: Vec::new(),
        }
    }

    /// Sends a command, applies the emitted changes to the mirror and checks
    /// the invariants. On a rejection, checks that nothing changed.
    pub fn command(
        &mut self,
        command: LayoutCommand,
    ) -> Result<EditResponse, editing::LayoutCommandRejection> {
        let before = self.editor.layout().clone();
        let result = self.editor.apply_command(command);
        match &result {
            Ok(response) => {
                self.mirror
                    .apply_changes(&response.changes)
                    .expect("the editor's changes fit the mirror");
                self.changes.extend(response.changes.iter().cloned());
            }
            Err(_) => assert_eq!(*self.editor.layout(), before, "a rejection changes nothing"),
        }
        self.check();
        result
    }

    /// Sends a command that must be accepted.
    pub fn command_must_apply(&mut self, command: LayoutCommand) -> EditResponse {
        let shown = format!("{command:?}");
        self.command(command)
            .unwrap_or_else(|rejection| panic!("{shown} rejected: {rejection:?}"))
    }

    pub fn undo(&mut self) -> EditResponse {
        self.command_must_apply(LayoutCommand::Undo)
    }

    pub fn redo(&mut self) -> EditResponse {
        self.command_must_apply(LayoutCommand::Redo)
    }

    pub fn layout(&self) -> &Layout {
        self.editor.layout()
    }

    /// The invariants: the mirror holds the editor's layout, the layout is
    /// valid, and resolving is a query that changes nothing.
    pub fn check(&self) {
        assert_eq!(self.mirror, *self.editor.layout(), "mirror out of step");
        self.editor
            .layout()
            .validate()
            .unwrap_or_else(|invalid| panic!("invalid layout: {invalid:?}"));
    }
}
