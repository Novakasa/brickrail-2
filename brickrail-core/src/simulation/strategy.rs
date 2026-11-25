//! Strategies: pluggable policies that assign destinations to trains over
//! time and nothing else. See "Strategies" in
//! `docs/design/train-simulation.md`.

use serde::{Deserialize, Serialize};

use super::planner::Destination;
use super::{Output, Simulation};
use crate::primitives::TrainID;
use crate::time::{Duration, Time};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Strategy {
    /// A fixed, repeating sequence of destinations, each assigned after
    /// dwelling at the previous one.
    Schedule {
        destinations: Vec<Destination>,
        dwell: Duration,
    },
    /// Arbitrary destinations, each assigned after dwelling at the previous
    /// one. Deterministic for a given seed.
    Random { dwell: Duration, seed: u64 },
}

/// A strategy's runtime state for one train.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategyState {
    pub strategy: Strategy,
    /// Index of the next schedule entry, or the random generator's state.
    cursor: u64,
    /// When the next destination is due, if the train is dwelling.
    pub due: Option<Time>,
}

impl StrategyState {
    pub fn new(strategy: Strategy) -> Self {
        let cursor = match &strategy {
            Strategy::Schedule { .. } => 0,
            Strategy::Random { seed, .. } => *seed,
        };
        StrategyState {
            strategy,
            cursor,
            due: None,
        }
    }

    fn dwell(&self) -> Duration {
        match &self.strategy {
            Strategy::Schedule { dwell, .. } | Strategy::Random { dwell, .. } => *dwell,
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
    /// Called when a train has reached its destination and stands still:
    /// starts the dwell if the train runs a strategy.
    pub(super) fn strategy_arrived(&mut self, train: TrainID, now: Time) {
        if let Some(state) = self.strategies.get_mut(&train) {
            state.due = Some(now + state.dwell());
        }
    }

    /// Assigns destinations to every train whose dwell has elapsed, and to
    /// every train with a strategy but neither a plan nor a dwell. Then runs
    /// the planner.
    pub(super) fn strategies_step(&mut self, now: Time, out: &mut Output) {
        let trains: Vec<TrainID> = self.strategies.keys().copied().collect();
        for train in trains {
            let state = &self.strategies[&train];
            let standing_without_plan = !self.plans.contains_key(&train)
                && self.state.train(train).is_some_and(|t| t.is_standing());
            let dwell_over = state.due.is_some_and(|due| due <= now);
            if dwell_over || (state.due.is_none() && standing_without_plan) {
                self.assign_next_destination(train);
            }
        }
        self.advance_all(now, out);
    }

    /// The earliest moment a strategy needs waking.
    pub(super) fn next_due(&self) -> Option<Time> {
        self.strategies.values().filter_map(|s| s.due).min()
    }

    fn assign_next_destination(&mut self, train: TrainID) {
        let Some(root) = self.state.train(train).and_then(|t| t.plan_root()) else {
            return;
        };
        let Some(state) = self.strategies.get_mut(&train) else {
            return;
        };
        state.due = None;
        let destination = match &state.strategy {
            Strategy::Schedule { destinations, .. } => {
                if destinations.is_empty() {
                    return;
                }
                let index = (state.cursor as usize) % destinations.len();
                state.cursor += 1;
                destinations[index].clone()
            }
            Strategy::Random { .. } => {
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
                Destination::block(blocks[pick])
            }
        };
        if let Some(plan) = self.build_plan(root, destination) {
            self.plans.insert(train, plan);
        }
    }
}
