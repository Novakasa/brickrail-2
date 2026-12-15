//! Strategy runtime: whether the strategy a train follows is running, how far
//! it has got and when its next destination is due. The strategies
//! themselves are layout entities (`crate::layout::strategy`); their runtime
//! is state (`super::state::StrategyState`). See "Strategies" in
//! `docs/design/train-simulation.md`.

use super::event::StateEvent;
use super::state::{Notice, StrategyState, StrategyStatus};
use super::{Output, Simulation};
use crate::layout::strategy::{Policy, Strategy};
use crate::primitives::{DestinationID, LogicalBlockID, TrainID};
use crate::time::Time;

/// The `step`-th output of splitmix64 seeded with `seed`: a small
/// deterministic generator, enough to pick blocks, whose state is the seed
/// and the step rather than a value carried along.
pub(crate) fn splitmix64(seed: u64, step: u64) -> u64 {
    let state = seed.wrapping_add(0x9E37_79B9_7F4A_7C15u64.wrapping_mul(step + 1));
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Simulation {
    /// The strategy a train follows: the one assigned to it in the layout,
    /// or else the layout's default.
    pub(super) fn followed_strategy(&self, train: TrainID) -> Option<&Strategy> {
        let data = self.layout.trains.get(&train)?;
        let id = self.layout.followed_strategy(data)?;
        self.layout.strategies.get(&id)
    }

    /// A train's strategy runtime: fresh when it has no entry.
    pub(super) fn strategy_state(&self, train: TrainID) -> StrategyState {
        self.state
            .strategies
            .get(&train)
            .cloned()
            .unwrap_or_default()
    }

    /// Sets a train's strategy runtime, emitting the change if it is one. A
    /// fresh runtime is held as no entry, so the default is never stored.
    pub(super) fn set_strategy_state(
        &mut self,
        train: TrainID,
        state: Option<StrategyState>,
        out: &mut Output,
    ) {
        let state = state.filter(|s| *s != StrategyState::default());
        if self.state.strategies.get(&train) != state.as_ref() {
            self.emit(out, StateEvent::SetStrategyState { train, state });
        }
    }

    /// Makes a train's strategy start afresh, keeping only its status: one
    /// that failed stays failed until the user starts it. Called when the train comes to follow another strategy or
    /// the one it follows is edited.
    pub(super) fn reset_strategy(&mut self, train: TrainID, out: &mut Output) {
        let state = match self.state.strategies.get(&train) {
            Some(run) if self.followed_strategy(train).is_some() => Some(StrategyState {
                status: run.status,
                ..StrategyState::default()
            }),
            _ => None,
        };
        self.set_strategy_state(train, state, out);
    }

    /// Called when a train has reached its destination and stands still:
    /// starts the dwell if the train's strategy is running.
    pub(super) fn strategy_arrived(&mut self, train: TrainID, now: Time, out: &mut Output) {
        let run = self.strategy_state(train);
        if run.status == StrategyStatus::Running
            && let Some(strategy) = self.followed_strategy(train)
        {
            let due = Some(now + strategy.dwell());
            self.set_strategy_state(train, Some(StrategyState { due, ..run }), out);
        }
    }

    /// Assigns destinations to every running strategy whose dwell has
    /// elapsed, and to every running strategy whose train stands with
    /// neither a plan nor a dwell. Then runs the planner.
    pub(super) fn strategies_step(&mut self, now: Time, out: &mut Output) {
        let trains: Vec<TrainID> = self.state.strategies.keys().copied().collect();
        for train in trains {
            let run = &self.state.strategies[&train];
            if run.status != StrategyStatus::Running {
                continue;
            }
            let standing_without_plan = !self.state.plans.contains_key(&train)
                && self.state.train(train).is_some_and(|t| t.is_standing());
            let dwell_over = run.due.is_some_and(|due| due <= now);
            if dwell_over || (run.due.is_none() && standing_without_plan) {
                self.assign_next_destination(train, now, out);
            }
        }
        self.advance_all(now, out);
    }

    /// The earliest moment a running strategy needs waking.
    pub(super) fn next_due(&self) -> Option<Time> {
        self.state
            .strategies
            .values()
            .filter(|s| s.status == StrategyStatus::Running)
            .filter_map(|s| s.due)
            .min()
    }

    /// Ends the dwell and assigns the strategy's next destination: the first
    /// of its picks the train can reach from where it stands. Every pick
    /// passed over on the way raises a notice. With no pick the train can
    /// reach, the strategy fails where it was and raises a notice of that
    /// alone. A scheduled destination the train already stands at counts as
    /// reached, so the train dwells again; a random draw never picks one.
    fn assign_next_destination(&mut self, train: TrainID, now: Time, out: &mut Output) {
        let Some(root) = self.state.train(train).map(|t| t.plan_root()) else {
            return;
        };
        let Some(strategy) = self.followed_strategy(train) else {
            return;
        };
        let mut run = self.strategy_state(train);
        run.due = None;
        // What is left to pick from, and how to pick from it at a step.
        let (mut left, seed) = match &strategy.policy {
            Policy::Schedule { destinations, .. } => (destinations.clone(), None),
            Policy::Random {
                destinations, seed, ..
            } => (self.random_candidates(root, destinations), Some(*seed)),
        };
        let picks = left.len();
        let mut step = run.step;
        let mut passed_over = Vec::new();
        let mut found = None;
        for _ in 0..picks {
            let id = match seed {
                // A schedule goes round its sequence, so a full round tries
                // every entry once.
                None => left[(step as usize) % left.len()],
                // A draw that fails is not drawn again.
                Some(seed) => left.remove((splitmix64(seed, step) % left.len() as u64) as usize),
            };
            step += 1;
            let plan = self
                .layout
                .destinations
                .get(&id)
                .and_then(|destination| self.build_plan(root, destination.clone(), Some(id)));
            match plan {
                Some(plan) => {
                    found = Some(plan);
                    break;
                }
                None => passed_over.push(id),
            }
        }
        match found {
            Some(plan) => {
                run.step = step;
                self.set_strategy_state(train, Some(run), out);
                for destination in passed_over {
                    self.raise_notice(Notice::Unreachable { train, destination }, out);
                }
                self.set_plan(train, Some(plan), out);
                self.check_arrival(train, now, out);
            }
            None => {
                run.status = StrategyStatus::Failed;
                self.set_strategy_state(train, Some(run), out);
                self.raise_notice(Notice::StrategyFailed { train }, out);
            }
        }
    }

    /// What a random strategy may send a train to from `root`: those of
    /// its destinations the train does not stand at. Where other trains are
    /// is no business of a strategy; a stop one of them holds is the
    /// planner's to wait on.
    fn random_candidates(
        &self,
        root: LogicalBlockID,
        destinations: &[DestinationID],
    ) -> Vec<DestinationID> {
        destinations
            .iter()
            .filter(|id| {
                self.layout
                    .destinations
                    .get(id)
                    .is_some_and(|destination| !self.layout.satisfies(destination, root))
            })
            .copied()
            .collect()
    }
}
