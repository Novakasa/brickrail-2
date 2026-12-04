//! The train simulation: a pure component with two inputs, control commands
//! and marker hits, and two outputs, state events and driver instructions.
//! It changes its own state only by applying the events it emits, so the
//! event stream is complete by construction. Time reaches it only as the
//! `now` carried on each input; it may ask to be woken at a deadline.

pub mod event;
pub mod planner;
pub mod state;
pub mod strategy;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub use event::StateEvent;
pub use planner::{Destination, Plan};
pub use state::{ApplyError, SimulationState, TrainState};
pub use strategy::{Strategy, StrategyState};

use crate::driver::{DriverInstruction, MarkerHit};
use crate::layout::Layout;
use crate::leg_graph::LegGraph;
use crate::primitives::{BlockID, LogicalBlockID, TrackID, TrainID};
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
pub enum ControlCommand {
    /// Put a standing train in a block. How a train enters the layout.
    PlaceTrain {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// Give a train a destination; replaces its current plan.
    SetDestination {
        train: TrainID,
        destination: Destination,
    },
    /// Drop a train's plan. Legs already committed are still driven.
    ClearDestination { train: TrainID },
    /// Attach or remove a strategy that assigns destinations over time.
    SetStrategy {
        train: TrainID,
        strategy: Option<Strategy>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandError {
    UnknownTrain(TrainID),
    UnknownBlock(BlockID),
    TrainNotPlaced(TrainID),
    /// Placement needs an empty leg queue.
    TrainMoving(TrainID),
    BlockHeld {
        block: BlockID,
        by: TrainID,
    },
    Unreachable,
}

/// A marker hit the simulation cannot account for: a safety fault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkerHitError {
    UnknownTrain(TrainID),
    /// A train with an empty queue must not move.
    TrainStanding(TrainID),
    TrainNotPlaced(TrainID),
}

/// The simulation component. Holds the static layout it was given, its own
/// copy of the control state, and the planner's plans and strategies.
#[derive(Clone, Debug)]
pub struct Simulation {
    layout: Layout,
    leg_graph: LegGraph,
    state: SimulationState,
    plans: BTreeMap<TrainID, Plan>,
    strategies: BTreeMap<TrainID, StrategyState>,
}

impl Simulation {
    /// Begins control mode on `layout` with fresh control state.
    pub fn new(layout: Layout) -> Self {
        let leg_graph = LegGraph::build(&layout);
        let state = SimulationState::new(&layout);
        Simulation {
            layout,
            leg_graph,
            state,
            plans: BTreeMap::new(),
            strategies: BTreeMap::new(),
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

    pub fn plan(&self, train: TrainID) -> Option<&Plan> {
        self.plans.get(&train)
    }

    pub fn strategy(&self, train: TrainID) -> Option<&StrategyState> {
        self.strategies.get(&train)
    }

    /// Handles a control command. On an error nothing has changed.
    pub fn command(&mut self, now: Time, command: ControlCommand) -> Result<Output, CommandError> {
        let mut out = Output::default();
        match command {
            ControlCommand::PlaceTrain { train, block } => {
                match self.train(train)? {
                    TrainState::Driving { .. } => return Err(CommandError::TrainMoving(train)),
                    TrainState::NotPlaced | TrainState::Standing(_) => {}
                }
                let data = self
                    .layout
                    .blocks
                    .get(&block.block)
                    .ok_or(CommandError::UnknownBlock(block.block))?;
                let section: BTreeSet<TrackID> = data.section.iter().map(|d| d.track).collect();
                if let Some(held) = section
                    .iter()
                    .find_map(|t| self.state.locks.get(t).filter(|&&h| h != train))
                {
                    return Err(CommandError::BlockHeld {
                        block: block.block,
                        by: *held,
                    });
                }
                self.emit(&mut out, StateEvent::PlaceTrain { train, block });
                self.acquire(train, &section, &mut out);
                self.release_unneeded(train, &mut out);
                self.plans.remove(&train);
            }
            ControlCommand::SetDestination { train, destination } => {
                let root = self
                    .train(train)?
                    .plan_root()
                    .ok_or(CommandError::TrainNotPlaced(train))?;
                for block in &destination.blocks {
                    if !self.layout.blocks.contains_key(block) {
                        return Err(CommandError::UnknownBlock(*block));
                    }
                }
                let plan = self
                    .build_plan(root, destination)
                    .ok_or(CommandError::Unreachable)?;
                self.plans.insert(train, plan);
                if let Some(strategy) = self.strategies.get_mut(&train) {
                    strategy.due = None;
                }
                self.check_arrival(train, now);
            }
            ControlCommand::ClearDestination { train } => {
                self.train(train)?;
                self.plans.remove(&train);
            }
            ControlCommand::SetStrategy { train, strategy } => {
                self.train(train)?;
                match strategy {
                    Some(strategy) => {
                        self.strategies.insert(train, StrategyState::new(strategy));
                    }
                    None => {
                        self.strategies.remove(&train);
                    }
                }
            }
        }
        self.strategies_step(now, &mut out);
        out.wake_at = self.next_due();
        Ok(out)
    }

    /// Handles a marker hit from a train's driver.
    pub fn marker_hit(&mut self, now: Time, hit: MarkerHit) -> Result<Output, MarkerHitError> {
        let train = hit.train;
        let state = self
            .state
            .train(train)
            .ok_or(MarkerHitError::UnknownTrain(train))?;
        let marker_index = match state {
            TrainState::NotPlaced => return Err(MarkerHitError::TrainNotPlaced(train)),
            TrainState::Standing(_) => return Err(MarkerHitError::TrainStanding(train)),
            TrainState::Driving { progress, .. } => progress.marker_index + 1,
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

    fn train(&self, train: TrainID) -> Result<&TrainState, CommandError> {
        self.state
            .train(train)
            .ok_or(CommandError::UnknownTrain(train))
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
        loop {
            let Some(state) = self.state.train(train) else {
                return;
            };
            let TrainState::Driving {
                front, progress, ..
            } = state
            else {
                break;
            };
            if !progress.has_completed(front) {
                break;
            }
            self.emit(out, StateEvent::CompleteLeg { train });
            self.release_unneeded(train, out);
        }
        self.check_arrival(train, now);
    }

    /// Drops a fulfilled plan when the train stands at its destination and
    /// hands over to the train's strategy.
    fn check_arrival(&mut self, train: TrainID, now: Time) {
        let Some(state) = self.state.train(train) else {
            return;
        };
        let TrainState::Standing(block) = *state else {
            return;
        };
        if self
            .plans
            .get(&train)
            .is_some_and(|plan| plan.destination.matches(block))
        {
            self.plans.remove(&train);
            self.strategy_arrived(train, now);
        }
    }
}
