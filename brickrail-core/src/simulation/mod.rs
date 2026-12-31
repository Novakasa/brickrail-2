//! The train simulation: a pure component with three inputs, control
//! commands, marker hits and the layout changes it has accepted, and two
//! outputs, state events and driver instructions. It changes its own state
//! only by applying the events it emits, so the event stream is complete by
//! construction. Time reaches it only as the `now` carried on each input; it
//! may ask to be woken at a deadline.

pub mod event;
pub mod planner;
pub mod state;
pub mod strategy;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub use event::StateEvent;
pub use state::{
    EmergencyStopCause, Notice, Plan, SimulationState, StateEventError, StrategyState,
    StrategyStatus, TrainState,
};

use crate::driver::{DriverInstruction, MarkerHit};
use crate::layout::destination::Destination;
use crate::layout::fouling::Fouling;
use crate::layout::{Layout, LayoutChange, SetEntry};
use crate::leg_graph::LegGraph;
use crate::persistent::PersistentState;
use crate::primitives::{
    BlockID, LogicalBlockID, PulseMotorID, PulseState, SwitchID, TrackConnectionID, TrackID,
    TrainID,
};
use crate::route::RouteLeg;
use crate::time::Time;

/// What one input produced: the state events to apply and broadcast, the
/// instructions for the trains' drivers, and the next deadline at which the
/// simulation wants a tick, if any.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SimulationOutput {
    pub state_events: Vec<StateEvent>,
    pub driver_instructions: Vec<DriverInstruction>,
    pub wake_at: Option<Time>,
}

/// A request to the simulation, valid in control mode and answered with a
/// response.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ControlCommand {
    /// Set the position block of a placed, standing train: the user has
    /// moved it by hand.
    RelocateTrain {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// Dismiss a standing notice.
    DismissNotice { notice: Notice },
    /// Give a train a destination directly; replaces its current plan.
    SetDestination {
        train: TrainID,
        destination: Destination,
    },
    /// Drop a train's plan. Legs already committed are still driven.
    ClearDestination { train: TrainID },
    /// Set a switch to one of its branches. A pulse motor a committed leg
    /// holds stays as it is.
    SetSwitch {
        switch: SwitchID,
        position: TrackConnectionID,
    },
    /// Let the strategy the train follows assign destinations.
    StartStrategy { train: TrainID },
    /// Stop the strategy the train follows from assigning destinations. The
    /// train's current plan is kept.
    PauseStrategy { train: TrainID },
    /// Start the strategy of every placed train that follows one.
    StartStrategies,
    /// Pause the strategy of every placed train that follows one.
    PauseStrategies,
    /// Pause every strategy and drop every plan, so that each train comes to
    /// a stand at the end of the legs it has committed.
    StopTrains,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ControlCommandError {
    UnknownTrain(TrainID),
    UnknownBlock(BlockID),
    TrainNotPlaced(TrainID),
    /// Relocation needs an empty leg queue.
    TrainMoving(TrainID),
    BlockHeld {
        block: BlockID,
        held_by: TrainID,
    },
    /// A train is not relocated into a block that is passthrough-only for
    /// the heading it would have there.
    BlockIsPassthroughOnly(LogicalBlockID),
    DestinationUnreachable,
    UnknownSwitch(SwitchID),
    /// The position is none of the switch's branches.
    NotABranch {
        switch: SwitchID,
        position: TrackConnectionID,
    },
    /// The branch has no mapping, or a pulse motor slot of the switch is
    /// empty.
    BranchCannotBeSet {
        switch: SwitchID,
        position: TrackConnectionID,
    },
    /// A leg the train has committed holds the pulse motor in its other
    /// state.
    PulseMotorHeld {
        pulse_motor: PulseMotorID,
        held_by: TrainID,
    },
    /// The train follows no strategy: none is assigned to it and the layout
    /// has no default.
    TrainFollowsNoStrategy(TrainID),
    /// No such notice stands.
    UnknownNotice(Notice),
}

/// A marker hit the simulation cannot account for: a safety fault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub enum MarkerHitError {
    UnknownTrain(TrainID),
    /// A train with an empty queue must not move.
    TrainStanding(TrainID),
    TrainNotPlaced(TrainID),
}

/// Why the simulation cannot take a layout change while it runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LayoutChangeRefusal {
    /// A change to tracks, connections, switches, markers or blocks, which the leg
    /// graph, the lock table and every committed leg are built on.
    StructuralChange(Box<LayoutChange>),
    /// Taking a moving train off the track, by removing it or clearing its
    /// home block.
    TrainMoving(TrainID),
    /// Placing a train in a block another train holds or fouls.
    BlockHeld { block: BlockID, held_by: TrainID },
}

/// The simulation component. Holds a mirror of the layout, the leg graph
/// and the fouling relation built from it, and its own mirror of the control
/// state.
#[derive(Clone, Debug)]
pub struct Simulation {
    layout: Layout,
    leg_graph: LegGraph,
    fouling: Fouling,
    state: SimulationState,
}

impl Simulation {
    /// Begins control mode on `layout`, a valid layout, with fresh control
    /// state: no plan, every assigned strategy fresh and not running, and
    /// every placed train standing where `persistent_state`, the state
    /// kept from an earlier run, has it, or else in its home block. A record
    /// counts only for a placed train and an existing block no earlier
    /// record holds. Every pulse motor of the layout has the state recorded
    /// for it, and is unknown with none recorded.
    ///
    /// A train with nothing recorded whose home block a recorded train
    /// stands in is displaced: it takes the home block of the train in its
    /// way, or of the train in the way there, and so on to the first that is
    /// free, and a notice is raised for it. Homes being one to a block, that
    /// search ends and no two displaced trains end in the same block.
    pub fn new(layout: Layout, persistent_state: &PersistentState) -> Self {
        let leg_graph = LegGraph::build(&layout);
        let fouling = Fouling::build(&layout);
        let mut simulation = Simulation {
            layout,
            leg_graph,
            fouling,
            state: SimulationState::default(),
        };
        simulation.seed_from_persistent_state(persistent_state);
        simulation
    }

    fn seed_from_persistent_state(&mut self, persistent_state: &PersistentState) {
        // Nobody holds a mirror yet: the seeded state is the snapshot.
        let mut output = SimulationOutput::default();
        for (&pulse_motor, &state) in &persistent_state.pulse_motors {
            if self.layout.pulse_motors.contains_key(&pulse_motor) {
                self.set_pulse_motor_state(pulse_motor, Some(state), &mut output);
            }
        }
        let recorded_positions = &persistent_state.trains;
        let homes: BTreeMap<TrainID, LogicalBlockID> = self
            .layout
            .trains
            .iter()
            .filter_map(|(id, data)| Some((*id, data.home?.forward())))
            .collect();
        let mut recorded_train_in_block: BTreeMap<BlockID, TrainID> = BTreeMap::new();
        for (&train, &block) in recorded_positions {
            if homes.contains_key(&train)
                && self.layout.blocks.contains_key(&block.block)
                && !recorded_train_in_block.contains_key(&block.block)
            {
                recorded_train_in_block.insert(block.block, train);
                self.stand_train_in_block(train, block, &mut output);
            }
        }
        for (&train, &home) in &homes {
            if self.state.train_state(train).is_some() {
                continue;
            }
            let mut block = home;
            // In a valid layout the search ends within as many steps as
            // there are recorded trains.
            for _ in 0..recorded_train_in_block.len() {
                match recorded_train_in_block.get(&block.block) {
                    Some(in_the_way) => block = homes[in_the_way],
                    None => break,
                }
            }
            // Control begins with the trains where they are: a train stands
            // in its block even where another fouls it.
            let section = &self.layout.blocks[&block.block].section;
            if section
                .iter()
                .any(|d| self.state.track_locks.contains_key(&d.track))
            {
                // Only where two trains share a home: an invalid layout.
                continue;
            }
            self.stand_train_in_block(train, block, &mut output);
            if block != home {
                self.emit_state_event(
                    &mut output,
                    StateEvent::RaiseNotice(Notice::TrainDisplaced { train, block }),
                );
            }
        }
        // A recorded notice counts while the train it is about is placed.
        for &notice in &persistent_state.notices {
            let about_a_placed_train_or_none = notice
                .train()
                .is_none_or(|train| self.state.train_state(train).is_some());
            if notice.outlives_run() && about_a_placed_train_or_none {
                self.emit_state_event(&mut output, StateEvent::RaiseNotice(notice));
            }
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn leg_graph(&self) -> &LegGraph {
        &self.leg_graph
    }

    /// The current control state: what a connecting client receives as its
    /// snapshot.
    pub fn state(&self) -> &SimulationState {
        &self.state
    }

    /// The branch a switch is set to, if it has a position.
    pub fn switch_position(&self, switch: SwitchID) -> Option<TrackConnectionID> {
        self.layout
            .switch_position(switch, &self.state.pulse_motor_states)
    }

    /// Whether `legs` can be committed as far as pulse motors go: no two of
    /// their switches need one pulse motor in both its states, and none
    /// needs a held pulse motor in its other state.
    pub(super) fn pulse_motors_are_free_for(&self, legs: &[RouteLeg]) -> bool {
        let mut needed: BTreeMap<PulseMotorID, PulseState> = self
            .state
            .held_pulse_motor_states(&self.layout)
            .into_iter()
            .map(|(pulse_motor, (state, _))| (pulse_motor, state))
            .collect();
        legs.iter()
            .flat_map(|leg| self.layout.pulse_motor_states_needed_along(&leg.path()))
            .all(|(pulse_motor, state)| *needed.entry(pulse_motor).or_insert(state) == state)
    }

    /// Sets every switch a leg needs set to the branch the leg takes.
    pub(super) fn set_switches_along(&mut self, leg: &RouteLeg, output: &mut SimulationOutput) {
        for (pulse_motor, state) in self.layout.pulse_motor_states_needed_along(&leg.path()) {
            self.set_pulse_motor_state(pulse_motor, Some(state), output);
        }
    }

    /// Puts a pulse motor in a state, or makes it unknown, unless that is
    /// how it is known to be already.
    fn set_pulse_motor_state(
        &mut self,
        pulse_motor: PulseMotorID,
        state: Option<PulseState>,
        output: &mut SimulationOutput,
    ) {
        if self.state.pulse_motor_states.get(&pulse_motor).copied() != state {
            let event = StateEvent::SetPulseMotorState { pulse_motor, state };
            self.emit_state_event(output, event);
        }
    }

    /// Where a placed train is going, if it has a destination.
    pub fn plan(&self, train: TrainID) -> Option<&Plan> {
        self.state.plans.get(&train)
    }

    /// A train's strategy runtime; `None` while it is fresh.
    pub fn strategy_state_unless_fresh(&self, train: TrainID) -> Option<&StrategyState> {
        self.state.strategy_states.get(&train)
    }

    /// Handles a control command. On an error nothing has changed.
    pub fn handle_command(
        &mut self,
        now: Time,
        command: ControlCommand,
    ) -> Result<SimulationOutput, ControlCommandError> {
        let mut output = SimulationOutput::default();
        match command {
            ControlCommand::RelocateTrain { train, block } => {
                match self.defined_train_state(train)? {
                    None => return Err(ControlCommandError::TrainNotPlaced(train)),
                    Some(TrainState::Driving { .. }) => {
                        return Err(ControlCommandError::TrainMoving(train));
                    }
                    Some(TrainState::Standing(_)) => {}
                }
                if !self.layout.blocks.contains_key(&block.block) {
                    return Err(ControlCommandError::UnknownBlock(block.block));
                }
                if self.layout.is_passthrough_only(block) {
                    return Err(ControlCommandError::BlockIsPassthroughOnly(block));
                }
                if let Some(held_by) = self.other_train_holding_block(block.block, train) {
                    return Err(ControlCommandError::BlockHeld {
                        block: block.block,
                        held_by,
                    });
                }
                self.stand_train_in_block(train, block, &mut output);
                // The user has said where the train stands.
                let unverified = Notice::TrainPositionUnverified { train };
                self.clear_notices_where(|notice| *notice == unverified, &mut output);
                self.set_plan(train, None, &mut output);
            }
            ControlCommand::DismissNotice { notice } => {
                if !self.state.notices.contains(&notice) {
                    return Err(ControlCommandError::UnknownNotice(notice));
                }
                self.emit_state_event(&mut output, StateEvent::ClearNotice(notice));
            }
            ControlCommand::SetDestination { train, destination } => {
                let root = self
                    .defined_train_state(train)?
                    .ok_or(ControlCommandError::TrainNotPlaced(train))?
                    .plan_root();
                for block in destination.blocks.keys() {
                    if !self.layout.blocks.contains_key(block) {
                        return Err(ControlCommandError::UnknownBlock(*block));
                    }
                }
                let plan = self
                    .build_plan(root, destination, None)
                    .ok_or(ControlCommandError::DestinationUnreachable)?;
                self.set_plan(train, Some(plan), &mut output);
                // A destination given directly ends any dwell.
                let strategy_state = self.strategy_state(train);
                self.set_strategy_state(
                    train,
                    Some(StrategyState {
                        next_destination_due: None,
                        ..strategy_state
                    }),
                    &mut output,
                );
                self.drop_plan_if_arrived(train, now, &mut output);
            }
            ControlCommand::ClearDestination { train } => {
                self.defined_train_state(train)?;
                self.set_plan(train, None, &mut output);
            }
            ControlCommand::SetSwitch { switch, position } => {
                if !self.layout.switches.contains_key(&switch) {
                    return Err(ControlCommandError::UnknownSwitch(switch));
                }
                if !self.layout.branches(switch).contains(&position) {
                    return Err(ControlCommandError::NotABranch { switch, position });
                }
                let states = self
                    .layout
                    .pulse_motor_states_for_branch(switch, position)
                    .ok_or(ControlCommandError::BranchCannotBeSet { switch, position })?;
                let held = self.state.held_pulse_motor_states(&self.layout);
                for &(pulse_motor, state) in &states {
                    if let Some(&(held_state, held_by)) = held.get(&pulse_motor)
                        && held_state != state
                    {
                        return Err(ControlCommandError::PulseMotorHeld {
                            pulse_motor,
                            held_by,
                        });
                    }
                }
                for (pulse_motor, state) in states {
                    self.set_pulse_motor_state(pulse_motor, Some(state), &mut output);
                }
            }
            ControlCommand::StartStrategy { train } => {
                self.defined_train_state(train)?;
                self.followed_strategy(train)
                    .ok_or(ControlCommandError::TrainFollowsNoStrategy(train))?;
                self.set_strategy_status(train, StrategyStatus::Running, &mut output);
            }
            ControlCommand::PauseStrategy { train } => {
                self.defined_train_state(train)?;
                self.followed_strategy(train)
                    .ok_or(ControlCommandError::TrainFollowsNoStrategy(train))?;
                self.set_strategy_status(train, StrategyStatus::Paused, &mut output);
            }
            ControlCommand::StartStrategies
            | ControlCommand::PauseStrategies
            | ControlCommand::StopTrains => {
                let status = if command == ControlCommand::StartStrategies {
                    StrategyStatus::Running
                } else {
                    StrategyStatus::Paused
                };
                let trains: Vec<TrainID> = self.state.train_states.keys().copied().collect();
                for train in trains {
                    if self.followed_strategy(train).is_some() {
                        self.set_strategy_status(train, status, &mut output);
                    }
                    if command == ControlCommand::StopTrains {
                        self.set_plan(train, None, &mut output);
                    }
                }
            }
        }
        self.assign_due_destinations_and_run_planner(now, &mut output);
        output.wake_at = self.next_strategy_deadline();
        Ok(output)
    }

    /// Starts or pauses the strategy a train follows.
    fn set_strategy_status(
        &mut self,
        train: TrainID,
        status: StrategyStatus,
        output: &mut SimulationOutput,
    ) {
        let strategy_state = self.strategy_state(train);
        self.set_strategy_state(
            train,
            Some(StrategyState {
                status,
                ..strategy_state
            }),
            output,
        );
    }

    /// Handles a marker hit from a train's driver.
    pub fn handle_marker_hit(
        &mut self,
        now: Time,
        hit: MarkerHit,
    ) -> Result<SimulationOutput, MarkerHitError> {
        let train = hit.train;
        if !self.layout.trains.contains_key(&train) {
            return Err(MarkerHitError::UnknownTrain(train));
        }
        let marker_index = match self.state.train_state(train) {
            None => return Err(MarkerHitError::TrainNotPlaced(train)),
            Some(TrainState::Standing(_)) => return Err(MarkerHitError::TrainStanding(train)),
            Some(TrainState::Driving { progress, .. }) => progress.marker_index + 1,
        };

        let mut output = SimulationOutput::default();
        self.emit_state_event(
            &mut output,
            StateEvent::TrainMarkerHit {
                train,
                marker_index,
            },
        );
        self.complete_finished_legs(train, now, &mut output);
        self.assign_due_destinations_and_run_planner(now, &mut output);
        output.wake_at = self.next_strategy_deadline();
        Ok(output)
    }

    /// Wakes the simulation at a deadline it asked for.
    pub fn handle_deadline(&mut self, now: Time) -> SimulationOutput {
        let mut output = SimulationOutput::default();
        self.assign_due_destinations_and_run_planner(now, &mut output);
        output.wake_at = self.next_strategy_deadline();
        output
    }

    /// Whether the simulation can take `changes` while it runs: a query,
    /// nothing changes. Changes to tracks, connections, switches, markers and
    /// blocks are refused. Changes to trains, destinations and strategies are
    /// taken, except one that takes a moving train off the track, by removing
    /// it or clearing its home block, and one that places a train in a block
    /// another train holds or fouls.
    pub fn can_take_layout_changes(
        &self,
        changes: &[LayoutChange],
    ) -> Result<(), LayoutChangeRefusal> {
        for change in changes {
            match change {
                change if change.is_structural() => {
                    return Err(LayoutChangeRefusal::StructuralChange(Box::new(
                        change.clone(),
                    )));
                }
                LayoutChange::SetTrain(SetEntry { id: train, to, .. }) => {
                    let home = to.as_ref().and_then(|data| data.home);
                    match (self.state.train_state(*train), home) {
                        (Some(TrainState::Driving { .. }), None) => {
                            return Err(LayoutChangeRefusal::TrainMoving(*train));
                        }
                        (None, Some(home)) => {
                            if let Some(held_by) =
                                self.other_train_holding_block(home.block, *train)
                            {
                                return Err(LayoutChangeRefusal::BlockHeld {
                                    block: home.block,
                                    held_by,
                                });
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Takes layout changes the editor has applied, after `can_take_layout_changes` accepted
    /// them: applies them to the layout mirror and reacts. A train given a
    /// home block stands in it, and one whose home block is cleared leaves
    /// the track; a new home block for a placed train moves nothing. A train
    /// that comes to follow another strategy, by its assignment or by the
    /// default, or whose strategy was edited, gets a fresh strategy; a plan whose destination was edited is rebuilt against it,
    /// and dropped when the destination is gone. A pulse motor that is removed is unknown. A change `can_take_layout_changes` refuses
    /// is a host bug.
    pub fn handle_layout_changes(
        &mut self,
        now: Time,
        changes: &[LayoutChange],
    ) -> SimulationOutput {
        self.can_take_layout_changes(changes)
            .unwrap_or_else(|refusal| panic!("the host applied a refused change: {refusal:?}"));
        let mut output = SimulationOutput::default();
        for change in changes {
            self.layout.apply_change(change).unwrap_or_else(|e| {
                panic!("a layout change misses the simulation's mirror: {e:?}")
            });
            match change {
                LayoutChange::SetTrain(SetEntry {
                    id: train,
                    from,
                    to,
                }) => {
                    let home = to.as_ref().and_then(|data| data.home);
                    match (self.state.train_state(*train).is_some(), home) {
                        (true, None) => self.take_train_off_track(*train, &mut output),
                        (false, Some(home)) => {
                            self.stand_train_in_block(*train, home.forward(), &mut output)
                        }
                        _ => {}
                    }
                    if to.is_none() {
                        self.set_strategy_state(*train, None, &mut output);
                    } else if from.as_ref().and_then(|t| self.layout.followed_strategy(t))
                        != to.as_ref().and_then(|t| self.layout.followed_strategy(t))
                    {
                        self.reset_strategy(*train, &mut output);
                    }
                }
                LayoutChange::SetStrategy(SetEntry { id: strategy, .. }) => {
                    let following: Vec<TrainID> = self
                        .layout
                        .trains
                        .iter()
                        .filter(|(_, t)| self.layout.followed_strategy(t) == Some(*strategy))
                        .map(|(id, _)| *id)
                        .collect();
                    for train in following {
                        self.reset_strategy(train, &mut output);
                    }
                }
                LayoutChange::SetDefaultStrategy { .. } => {
                    let following: Vec<TrainID> = self
                        .layout
                        .trains
                        .iter()
                        .filter(|(_, t)| t.strategy.is_none())
                        .map(|(id, _)| *id)
                        .collect();
                    for train in following {
                        self.reset_strategy(train, &mut output);
                    }
                }
                LayoutChange::SetPulseMotor(SetEntry {
                    id: pulse_motor,
                    to: None,
                    ..
                }) => self.set_pulse_motor_state(*pulse_motor, None, &mut output),
                LayoutChange::SetDestination(SetEntry {
                    id: destination,
                    to,
                    ..
                }) => {
                    let serving: Vec<TrainID> = self
                        .state
                        .plans
                        .iter()
                        .filter(|(_, plan)| plan.layout_destination_id == Some(*destination))
                        .map(|(train, _)| *train)
                        .collect();
                    for train in serving {
                        let rebuilt = to.as_ref().and_then(|d| {
                            let root = self.state.train_state(train)?.plan_root();
                            self.build_plan(root, d.clone(), Some(*destination))
                        });
                        self.set_plan(train, rebuilt, &mut output);
                        self.drop_plan_if_arrived(train, now, &mut output);
                    }
                    if to.is_none() {
                        self.clear_notices_where(
                            |notice| {
                                matches!(notice, Notice::DestinationUnreachable { destination: d, .. }
                                    if d == destination)
                            },
                            &mut output,
                        );
                    }
                }
                _ => {}
            }
        }
        self.assign_due_destinations_and_run_planner(now, &mut output);
        output.wake_at = self.next_strategy_deadline();
        output
    }

    /// The state of a defined train: `None` while it is not placed.
    fn defined_train_state(
        &self,
        train: TrainID,
    ) -> Result<Option<&TrainState>, ControlCommandError> {
        if !self.layout.trains.contains_key(&train) {
            return Err(ControlCommandError::UnknownTrain(train));
        }
        Ok(self.state.train_state(train))
    }

    /// The train other than `train` that holds a track of `block`'s section
    /// or a track that fouls one.
    fn other_train_holding_block(&self, block: BlockID, train: TrainID) -> Option<TrainID> {
        let data = self.layout.blocks.get(&block)?;
        data.section
            .iter()
            .flat_map(|d| std::iter::once(d.track).chain(self.fouling.tracks_fouled_by(d.track)))
            .find_map(|track| self.state.track_locks.get(&track).filter(|&&h| h != train))
            .copied()
    }

    /// Stands a train that is not driving in `block`, which no other train
    /// holds: sets its position block and has it hold that block's section
    /// and nothing else.
    fn stand_train_in_block(
        &mut self,
        train: TrainID,
        block: LogicalBlockID,
        output: &mut SimulationOutput,
    ) {
        let section: BTreeSet<TrackID> = self.layout.blocks[&block.block]
            .section
            .iter()
            .map(|d| d.track)
            .collect();
        self.emit_state_event(output, StateEvent::PlaceTrain { train, block });
        self.acquire_tracks(train, &section, output);
        self.release_unneeded_tracks(train, output);
    }

    /// Takes a standing train off the track: its plan, its notices and its
    /// holdings go, then the train.
    fn take_train_off_track(&mut self, train: TrainID, output: &mut SimulationOutput) {
        self.set_plan(train, None, output);
        self.clear_notices_where(|notice| notice.train() == Some(train), output);
        for track in self.state.tracks_held_by(train) {
            self.emit_state_event(output, StateEvent::LockReleased { track });
        }
        self.emit_state_event(output, StateEvent::RemoveTrain { train });
    }

    /// Raises a notice, unless it stands already.
    pub(super) fn raise_notice(&mut self, notice: Notice, output: &mut SimulationOutput) {
        if !self.state.notices.contains(&notice) {
            self.emit_state_event(output, StateEvent::RaiseNotice(notice));
        }
    }

    /// Clears the standing notices that are about something now gone.
    fn clear_notices_where(
        &mut self,
        is_gone: impl Fn(&Notice) -> bool,
        output: &mut SimulationOutput,
    ) {
        let notices: Vec<Notice> = self
            .state
            .notices
            .iter()
            .filter(|notice| is_gone(notice))
            .copied()
            .collect();
        for notice in notices {
            self.emit_state_event(output, StateEvent::ClearNotice(notice));
        }
    }

    /// Applies an event to the simulation's own state and records it in the
    /// output. The simulation only emits events its state accepts; a
    /// rejection is a bug in the simulation, not in the caller.
    fn emit_state_event(&mut self, output: &mut SimulationOutput, event: StateEvent) {
        self.state
            .apply_state_event(&event)
            .unwrap_or_else(|e| panic!("simulation emitted an inapplicable event: {e:?}"));
        output.state_events.push(event);
    }

    /// Completes the front leg while the train stands past its Entered
    /// marker, releasing what the completed leg held and nothing else needs,
    /// then checks whether the train has arrived at its destination.
    fn complete_finished_legs(&mut self, train: TrainID, now: Time, output: &mut SimulationOutput) {
        while let Some(TrainState::Driving {
            front_leg,
            progress,
            ..
        }) = self.state.train_state(train)
        {
            if !progress.has_completed(front_leg) {
                break;
            }
            self.emit_state_event(output, StateEvent::CompleteLeg { train });
            self.release_unneeded_tracks(train, output);
        }
        self.drop_plan_if_arrived(train, now, output);
    }

    /// Drops a fulfilled plan when the train stands at its destination and
    /// hands over to the train's strategy.
    fn drop_plan_if_arrived(&mut self, train: TrainID, now: Time, output: &mut SimulationOutput) {
        let Some(TrainState::Standing(block)) = self.state.train_state(train) else {
            return;
        };
        let block = *block;
        if self.state.plans.get(&train).is_some_and(|plan| {
            self.layout
                .destination_is_satisfied_in(&plan.destination, block)
        }) {
            self.set_plan(train, None, output);
            self.start_dwell_after_arrival(train, now, output);
        }
    }
}
