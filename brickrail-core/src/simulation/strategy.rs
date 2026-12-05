//! Strategy runtime: whether a train's assigned strategy is running, where
//! its schedule stands and when its next destination is due. The strategies
//! themselves are layout entities (`crate::layout::strategy`). See
//! "Strategies" in `docs/design/train-simulation.md`.

use serde::{Deserialize, Serialize};

use super::{Output, Simulation};
use crate::layout::destination::Destination;
use crate::layout::strategy::{Policy, Strategy};
use crate::primitives::{StrategyID, TrainID};
use crate::time::Time;

/// The runtime state of the strategy assigned to one train.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategyState {
    pub strategy: StrategyID,
    /// Whether the strategy assigns destinations. The user starts and pauses
    /// it; a paused strategy keeps the train's current plan.
    pub running: bool,
    /// Index of the next schedule entry, or the random generator's state.
    cursor: u64,
    /// When the next destination is due, if the train is dwelling.
    pub due: Option<Time>,
}

impl StrategyState {
    /// Fresh state for `strategy`, not running.
    pub fn new(id: StrategyID, strategy: &Strategy) -> Self {
        let cursor = match &strategy.policy {
            Policy::Schedule { .. } => 0,
            Policy::Random { seed, .. } => *seed,
        };
        StrategyState {
            strategy: id,
            running: false,
            cursor,
            due: None,
        }
    }
}

/// splitmix64: a small deterministic generator, enough to pick blocks.
fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Simulation {
    /// Seeds strategy state from the layout's assignments: fresh and not
    /// running, as control mode begins.
    pub(super) fn seed_strategies(&mut self) {
        let trains: Vec<TrainID> = self.layout.trains.keys().copied().collect();
        for train in trains {
            self.reset_strategy(train);
        }
    }

    /// Makes a train's strategy state match its assignment afresh, keeping
    /// only whether it was running. Called when the assignment or the
    /// assigned strategy changes.
    pub(super) fn reset_strategy(&mut self, train: TrainID) {
        let running = self.strategies.get(&train).is_some_and(|s| s.running);
        let assigned = self
            .layout
            .trains
            .get(&train)
            .and_then(|t| t.strategy)
            .and_then(|id| self.layout.strategies.get(&id).map(|s| (id, s)));
        match assigned {
            Some((id, strategy)) => {
                let mut state = StrategyState::new(id, strategy);
                state.running = running;
                self.strategies.insert(train, state);
            }
            None => {
                self.strategies.remove(&train);
            }
        }
    }

    /// Called when a train has reached its destination and stands still:
    /// starts the dwell if the train's strategy is running.
    pub(super) fn strategy_arrived(&mut self, train: TrainID, now: Time) {
        if let Some(state) = self.strategies.get_mut(&train)
            && state.running
            && let Some(strategy) = self.layout.strategies.get(&state.strategy)
        {
            state.due = Some(now + strategy.dwell());
        }
    }

    /// Assigns destinations to every running strategy whose dwell has
    /// elapsed, and to every running strategy whose train stands with
    /// neither a plan nor a dwell. Then runs the planner.
    pub(super) fn strategies_step(&mut self, now: Time, out: &mut Output) {
        let trains: Vec<TrainID> = self.strategies.keys().copied().collect();
        for train in trains {
            let state = &self.strategies[&train];
            if !state.running {
                continue;
            }
            let standing_without_plan = !self.plans.contains_key(&train)
                && self.state.train(train).is_some_and(|t| t.is_standing());
            let dwell_over = state.due.is_some_and(|due| due <= now);
            if dwell_over || (state.due.is_none() && standing_without_plan) {
                self.assign_next_destination(train, now);
            }
        }
        self.advance_all(now, out);
    }

    /// The earliest moment a running strategy needs waking.
    pub(super) fn next_due(&self) -> Option<Time> {
        self.strategies
            .values()
            .filter(|s| s.running)
            .filter_map(|s| s.due)
            .min()
    }

    /// Assigns the strategy's next destination. A destination the train
    /// already stands at counts as reached, so the train dwells again.
    fn assign_next_destination(&mut self, train: TrainID, now: Time) {
        let Some(root) = self.state.train(train).map(|t| t.plan_root()) else {
            return;
        };
        let Some(state) = self.strategies.get_mut(&train) else {
            return;
        };
        state.due = None;
        let Some(strategy) = self.layout.strategies.get(&state.strategy) else {
            return;
        };
        let (destination, source) = match &strategy.policy {
            Policy::Schedule { destinations, .. } => {
                if destinations.is_empty() {
                    return;
                }
                let index = (state.cursor as usize) % destinations.len();
                state.cursor += 1;
                let id = destinations[index];
                let Some(destination) = self.layout.destinations.get(&id) else {
                    return;
                };
                (destination.clone(), Some(id))
            }
            Policy::Random { .. } => {
                let blocks: Vec<_> = self
                    .layout
                    .blocks
                    .keys()
                    .copied()
                    .filter(|&b| b != root.block)
                    .collect();
                if blocks.is_empty() {
                    return;
                }
                let pick = (splitmix64(&mut state.cursor) % blocks.len() as u64) as usize;
                (Destination::block(blocks[pick]), None)
            }
        };
        if let Some(plan) = self.build_plan(root, destination, source) {
            self.plans.insert(train, plan);
            self.check_arrival(train, now);
        }
    }
}
