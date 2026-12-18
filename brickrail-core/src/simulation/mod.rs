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
    ApplyError, Notice, Plan, SimulationState, StrategyState, StrategyStatus, TrainState,
};

use crate::driver::{DriverInstruction, MarkerHit};
use crate::layout::destination::Destination;
use crate::layout::fouling::Fouling;
use crate::layout::{Layout, LayoutChange, Set};
use crate::leg_graph::LegGraph;
use crate::persistent::PersistentState;
use crate::primitives::{BlockID, LogicalBlockID, SwitchID, TrackConnectionID, TrackID, TrainID};
use crate::time::Time;

/// What one input produced: the state events to apply and broadcast, the
/// instructions for the trains' drivers, and the next deadline at which the
/// simulation wants a tick, if any.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub events: Vec<StateEvent>,
    pub instructions: Vec<DriverInstruction>,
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
    /// Set a switch to one of its branches. A switch on a track a train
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
pub enum CommandError {
    UnknownTrain(TrainID),
    UnknownBlock(BlockID),
    TrainNotPlaced(TrainID),
    /// Relocation needs an empty leg queue.
    TrainMoving(TrainID),
    BlockHeld {
        block: BlockID,
        by: TrainID,
    },
    /// A train is not relocated into a block that is passthrough-only for
    /// the heading it would have there.
    PassthroughOnly(LogicalBlockID),
    Unreachable,
    UnknownSwitch(SwitchID),
    /// The position is none of the switch's branches.
    NotABranch {
        switch: SwitchID,
        position: TrackConnectionID,
    },
    /// The switch's track is held by a train.
    SwitchHeld {
        switch: SwitchID,
        by: TrainID,
    },
    /// The train follows no strategy: none is assigned to it and the layout
    /// has no default.
    NoStrategy(TrainID),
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
pub enum ChangeRefusal {
    /// A change to tracks, connections, switches, markers or blocks, which the leg
    /// graph, the lock table and every committed leg are built on.
    Structural(Box<LayoutChange>),
    /// Taking a moving train off the track, by removing it or clearing its
    /// home block.
    TrainMoving(TrainID),
    /// Placing a train in a block another train holds or fouls.
    BlockHeld { block: BlockID, by: TrainID },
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
    /// every placed train standing where `recorded`, the persistent state
    /// kept from an earlier run, has it, or else in its home block. A record
    /// counts only for a placed train and an existing block no earlier
    /// record holds. Every switch is set as recorded, or else to its default
    /// branch; a record counts only for a branch of an existing switch.
    ///
    /// A train with nothing recorded whose home block a recorded train
    /// stands in is displaced: it takes the home block of the train in its
    /// way, or of the train in the way there, and so on to the first that is
    /// free, and a notice is raised for it. Homes being one to a block, that
    /// search ends and no two displaced trains end in the same block.
    pub fn new(layout: Layout, recorded: &PersistentState) -> Self {
        let leg_graph = LegGraph::build(&layout);
        let fouling = Fouling::build(&layout);
        let mut simulation = Simulation {
            layout,
            leg_graph,
            fouling,
            state: SimulationState::default(),
        };
        simulation.seed(recorded);
        simulation
    }

    fn seed(&mut self, recorded: &PersistentState) {
        // Nobody holds a mirror yet: the seeded state is the snapshot.
        let mut out = Output::default();
        for (&switch, &position) in &recorded.switches {
            let branches = self.layout.branches(switch);
            if self.layout.switches.contains_key(&switch)
                && branches.contains(&position)
                && branches.first() != Some(&position)
            {
                self.emit(&mut out, StateEvent::SetSwitch { switch, position });
            }
        }
        let recorded = &recorded.trains;
        let homes: BTreeMap<TrainID, LogicalBlockID> = self
            .layout
            .trains
            .iter()
            .filter_map(|(id, data)| Some((*id, data.home?.forward())))
            .collect();
        let mut recorded_in: BTreeMap<BlockID, TrainID> = BTreeMap::new();
        for (&train, &block) in recorded {
            if homes.contains_key(&train)
                && self.layout.blocks.contains_key(&block.block)
                && !recorded_in.contains_key(&block.block)
            {
                recorded_in.insert(block.block, train);
                self.stand(train, block, &mut out);
            }
        }
        for (&train, &home) in &homes {
            if self.state.train(train).is_some() {
                continue;
            }
            let mut block = home;
            // In a valid layout the search ends within as many steps as
            // there are recorded trains.
            for _ in 0..recorded_in.len() {
                match recorded_in.get(&block.block) {
                    Some(in_the_way) => block = homes[in_the_way],
                    None => break,
                }
            }
            // Control begins with the trains where they are: a train stands
            // in its block even where another fouls it.
            let section = &self.layout.blocks[&block.block].section;
            if section
                .iter()
                .any(|d| self.state.locks.contains_key(&d.track))
            {
                // Only where two trains share a home: an invalid layout.
                continue;
            }
            self.stand(train, block, &mut out);
            if block != home {
                self.emit(
                    &mut out,
                    StateEvent::RaiseNotice(Notice::Displaced { train, block }),
                );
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

    /// The branch a switch is set to; `None` for no switch of the layout.
    pub fn switch_position(&self, switch: SwitchID) -> Option<TrackConnectionID> {
        self.layout.switches.get(&switch)?;
        Layout::switch_position(switch, &self.layout.branches(switch), &self.state.switches)
    }

    /// Where a placed train is going, if it has a destination.
    pub fn plan(&self, train: TrainID) -> Option<&Plan> {
        self.state.plans.get(&train)
    }

    /// A train's strategy runtime; `None` while it is fresh.
    pub fn strategy(&self, train: TrainID) -> Option<&StrategyState> {
        self.state.strategies.get(&train)
    }

    /// Handles a control command. On an error nothing has changed.
    pub fn command(&mut self, now: Time, command: ControlCommand) -> Result<Output, CommandError> {
        let mut out = Output::default();
        match command {
            ControlCommand::RelocateTrain { train, block } => {
                match self.train(train)? {
                    None => return Err(CommandError::TrainNotPlaced(train)),
                    Some(TrainState::Driving { .. }) => {
                        return Err(CommandError::TrainMoving(train));
                    }
                    Some(TrainState::Standing(_)) => {}
                }
                if !self.layout.blocks.contains_key(&block.block) {
                    return Err(CommandError::UnknownBlock(block.block));
                }
                if self.layout.is_passthrough_only(block) {
                    return Err(CommandError::PassthroughOnly(block));
                }
                if let Some(by) = self.holder(block.block, train) {
                    return Err(CommandError::BlockHeld {
                        block: block.block,
                        by,
                    });
                }
                self.stand(train, block, &mut out);
                self.set_plan(train, None, &mut out);
            }
            ControlCommand::DismissNotice { notice } => {
                if !self.state.notices.contains(&notice) {
                    return Err(CommandError::UnknownNotice(notice));
                }
                self.emit(&mut out, StateEvent::ClearNotice(notice));
            }
            ControlCommand::SetDestination { train, destination } => {
                let root = self
                    .train(train)?
                    .ok_or(CommandError::TrainNotPlaced(train))?
                    .plan_root();
                for block in destination.blocks.keys() {
                    if !self.layout.blocks.contains_key(block) {
                        return Err(CommandError::UnknownBlock(*block));
                    }
                }
                let plan = self
                    .build_plan(root, destination, None)
                    .ok_or(CommandError::Unreachable)?;
                self.set_plan(train, Some(plan), &mut out);
                // A destination given directly ends any dwell.
                let run = self.strategy_state(train);
                self.set_strategy_state(train, Some(StrategyState { due: None, ..run }), &mut out);
                self.check_arrival(train, now, &mut out);
            }
            ControlCommand::ClearDestination { train } => {
                self.train(train)?;
                self.set_plan(train, None, &mut out);
            }
            ControlCommand::SetSwitch { switch, position } => {
                if !self.layout.switches.contains_key(&switch) {
                    return Err(CommandError::UnknownSwitch(switch));
                }
                if !self.layout.branches(switch).contains(&position) {
                    return Err(CommandError::NotABranch { switch, position });
                }
                if let Some(&by) = self.state.locks.get(&switch.0.track) {
                    return Err(CommandError::SwitchHeld { switch, by });
                }
                if self.switch_position(switch) != Some(position) {
                    self.emit(&mut out, StateEvent::SetSwitch { switch, position });
                }
            }
            ControlCommand::StartStrategy { train } => {
                self.train(train)?;
                self.followed_strategy(train)
                    .ok_or(CommandError::NoStrategy(train))?;
                self.run_strategy(train, StrategyStatus::Running, &mut out);
            }
            ControlCommand::PauseStrategy { train } => {
                self.train(train)?;
                self.followed_strategy(train)
                    .ok_or(CommandError::NoStrategy(train))?;
                self.run_strategy(train, StrategyStatus::Paused, &mut out);
            }
            ControlCommand::StartStrategies
            | ControlCommand::PauseStrategies
            | ControlCommand::StopTrains => {
                let status = if command == ControlCommand::StartStrategies {
                    StrategyStatus::Running
                } else {
                    StrategyStatus::Paused
                };
                let trains: Vec<TrainID> = self.state.trains.keys().copied().collect();
                for train in trains {
                    if self.followed_strategy(train).is_some() {
                        self.run_strategy(train, status, &mut out);
                    }
                    if command == ControlCommand::StopTrains {
                        self.set_plan(train, None, &mut out);
                    }
                }
            }
        }
        self.strategies_step(now, &mut out);
        out.wake_at = self.next_due();
        Ok(out)
    }

    /// Starts or pauses the strategy a train follows.
    fn run_strategy(&mut self, train: TrainID, status: StrategyStatus, out: &mut Output) {
        let run = self.strategy_state(train);
        self.set_strategy_state(train, Some(StrategyState { status, ..run }), out);
    }

    /// Handles a marker hit from a train's driver.
    pub fn marker_hit(&mut self, now: Time, hit: MarkerHit) -> Result<Output, MarkerHitError> {
        let train = hit.train;
        if !self.layout.trains.contains_key(&train) {
            return Err(MarkerHitError::UnknownTrain(train));
        }
        let marker_index = match self.state.train(train) {
            None => return Err(MarkerHitError::TrainNotPlaced(train)),
            Some(TrainState::Standing(_)) => return Err(MarkerHitError::TrainStanding(train)),
            Some(TrainState::Driving { progress, .. }) => progress.marker_index + 1,
        };

        let mut out = Output::default();
        self.emit(
            &mut out,
            StateEvent::TrainMarkerHit {
                train,
                marker_index,
            },
        );
        self.settle(train, now, &mut out);
        self.strategies_step(now, &mut out);
        out.wake_at = self.next_due();
        Ok(out)
    }

    /// Wakes the simulation at a deadline it asked for.
    pub fn tick(&mut self, now: Time) -> Output {
        let mut out = Output::default();
        self.strategies_step(now, &mut out);
        out.wake_at = self.next_due();
        out
    }

    /// Whether the simulation can take `changes` while it runs: a query,
    /// nothing changes. Changes to tracks, connections, switches, markers and
    /// blocks are refused. Changes to trains, destinations and strategies are
    /// taken, except one that takes a moving train off the track, by removing
    /// it or clearing its home block, and one that places a train in a block
    /// another train holds or fouls.
    pub fn can_take(&self, changes: &[LayoutChange]) -> Result<(), ChangeRefusal> {
        for change in changes {
            match change {
                change if change.is_structural() => {
                    return Err(ChangeRefusal::Structural(Box::new(change.clone())));
                }
                LayoutChange::SetTrain(Set { id: train, to, .. }) => {
                    let home = to.as_ref().and_then(|data| data.home);
                    match (self.state.train(*train), home) {
                        (Some(TrainState::Driving { .. }), None) => {
                            return Err(ChangeRefusal::TrainMoving(*train));
                        }
                        (None, Some(home)) => {
                            if let Some(by) = self.holder(home.block, *train) {
                                return Err(ChangeRefusal::BlockHeld {
                                    block: home.block,
                                    by,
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

    /// Takes layout changes the editor has applied, after `can_take` accepted
    /// them: applies them to the layout mirror and reacts. A train given a
    /// home block stands in it, and one whose home block is cleared leaves
    /// the track; a new home block for a placed train moves nothing. A train
    /// that comes to follow another strategy, by its assignment or by the
    /// default, or whose strategy was edited, gets a fresh strategy; a plan whose destination was edited is rebuilt against it,
    /// and dropped when the destination is gone. A change `can_take` refuses
    /// is a host bug.
    pub fn layout_changed(&mut self, now: Time, changes: &[LayoutChange]) -> Output {
        self.can_take(changes)
            .unwrap_or_else(|refusal| panic!("the host applied a refused change: {refusal:?}"));
        let mut out = Output::default();
        for change in changes {
            self.layout.apply(change).unwrap_or_else(|e| {
                panic!("a layout change misses the simulation's mirror: {e:?}")
            });
            match change {
                LayoutChange::SetTrain(Set {
                    id: train,
                    from,
                    to,
                }) => {
                    let home = to.as_ref().and_then(|data| data.home);
                    match (self.state.train(*train).is_some(), home) {
                        (true, None) => self.take_off(*train, &mut out),
                        (false, Some(home)) => self.stand(*train, home.forward(), &mut out),
                        _ => {}
                    }
                    if to.is_none() {
                        self.set_strategy_state(*train, None, &mut out);
                    } else if from.as_ref().and_then(|t| self.layout.followed_strategy(t))
                        != to.as_ref().and_then(|t| self.layout.followed_strategy(t))
                    {
                        self.reset_strategy(*train, &mut out);
                    }
                }
                LayoutChange::SetStrategy(Set { id: strategy, .. }) => {
                    let following: Vec<TrainID> = self
                        .layout
                        .trains
                        .iter()
                        .filter(|(_, t)| self.layout.followed_strategy(t) == Some(*strategy))
                        .map(|(id, _)| *id)
                        .collect();
                    for train in following {
                        self.reset_strategy(train, &mut out);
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
                        self.reset_strategy(train, &mut out);
                    }
                }
                LayoutChange::SetDestination(Set {
                    id: destination,
                    to,
                    ..
                }) => {
                    let serving: Vec<TrainID> = self
                        .state
                        .plans
                        .iter()
                        .filter(|(_, plan)| plan.source == Some(*destination))
                        .map(|(train, _)| *train)
                        .collect();
                    for train in serving {
                        let rebuilt = to.as_ref().and_then(|d| {
                            let root = self.state.train(train)?.plan_root();
                            self.build_plan(root, d.clone(), Some(*destination))
                        });
                        self.set_plan(train, rebuilt, &mut out);
                        self.check_arrival(train, now, &mut out);
                    }
                    if to.is_none() {
                        self.clear_notices(
                            |notice| {
                                matches!(notice, Notice::Unreachable { destination: d, .. }
                                    if d == destination)
                            },
                            &mut out,
                        );
                    }
                }
                _ => {}
            }
        }
        self.strategies_step(now, &mut out);
        out.wake_at = self.next_due();
        out
    }

    /// The state of a defined train: `None` while it is not placed.
    fn train(&self, train: TrainID) -> Result<Option<&TrainState>, CommandError> {
        if !self.layout.trains.contains_key(&train) {
            return Err(CommandError::UnknownTrain(train));
        }
        Ok(self.state.train(train))
    }

    /// The train other than `train` that holds a track of `block`'s section
    /// or a track that fouls one.
    fn holder(&self, block: BlockID, train: TrainID) -> Option<TrainID> {
        let data = self.layout.blocks.get(&block)?;
        data.section
            .iter()
            .flat_map(|d| std::iter::once(d.track).chain(self.fouling.of(d.track)))
            .find_map(|track| self.state.locks.get(&track).filter(|&&h| h != train))
            .copied()
    }

    /// Stands a train that is not driving in `block`, which no other train
    /// holds: sets its position block and has it hold that block's section
    /// and nothing else.
    fn stand(&mut self, train: TrainID, block: LogicalBlockID, out: &mut Output) {
        let section: BTreeSet<TrackID> = self.layout.blocks[&block.block]
            .section
            .iter()
            .map(|d| d.track)
            .collect();
        self.emit(out, StateEvent::PlaceTrain { train, block });
        self.acquire(train, &section, out);
        self.release_unneeded(train, out);
    }

    /// Takes a standing train off the track: its plan, its notices and its
    /// holdings go, then the train.
    fn take_off(&mut self, train: TrainID, out: &mut Output) {
        self.set_plan(train, None, out);
        self.clear_notices(|notice| notice.train() == train, out);
        for track in self.state.holdings(train) {
            self.emit(out, StateEvent::LockReleased { track });
        }
        self.emit(out, StateEvent::RemoveTrain { train });
    }

    /// Raises a notice, unless it stands already.
    pub(super) fn raise_notice(&mut self, notice: Notice, out: &mut Output) {
        if !self.state.notices.contains(&notice) {
            self.emit(out, StateEvent::RaiseNotice(notice));
        }
    }

    /// Clears the standing notices that are about something now gone.
    fn clear_notices(&mut self, gone: impl Fn(&Notice) -> bool, out: &mut Output) {
        let notices: Vec<Notice> = self
            .state
            .notices
            .iter()
            .filter(|notice| gone(notice))
            .copied()
            .collect();
        for notice in notices {
            self.emit(out, StateEvent::ClearNotice(notice));
        }
    }

    /// Applies an event to the simulation's own state and records it in the
    /// output. The simulation only emits events its state accepts; a
    /// rejection is a bug in the simulation, not in the caller.
    fn emit(&mut self, out: &mut Output, event: StateEvent) {
        self.state
            .apply(&event)
            .unwrap_or_else(|e| panic!("simulation emitted an inapplicable event: {e:?}"));
        out.events.push(event);
    }

    /// Completes the front leg while the train stands past its Entered
    /// marker, releasing what the completed leg held and nothing else needs,
    /// then checks whether the train has arrived at its destination.
    fn settle(&mut self, train: TrainID, now: Time, out: &mut Output) {
        while let Some(TrainState::Driving {
            front, progress, ..
        }) = self.state.train(train)
        {
            if !progress.has_completed(front) {
                break;
            }
            self.emit(out, StateEvent::CompleteLeg { train });
            self.release_unneeded(train, out);
        }
        self.check_arrival(train, now, out);
    }

    /// Drops a fulfilled plan when the train stands at its destination and
    /// hands over to the train's strategy.
    fn check_arrival(&mut self, train: TrainID, now: Time, out: &mut Output) {
        let Some(TrainState::Standing(block)) = self.state.train(train) else {
            return;
        };
        let block = *block;
        if self
            .state
            .plans
            .get(&train)
            .is_some_and(|plan| self.layout.satisfies(&plan.destination, block))
        {
            self.set_plan(train, None, out);
            self.strategy_arrived(train, now, out);
        }
    }
}
