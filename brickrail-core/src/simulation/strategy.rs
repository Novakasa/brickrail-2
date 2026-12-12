//! Strategy runtime: whether the strategy a train follows is running, how far
//! it has got and when its next destination is due. The strategies
//! themselves are layout entities (`crate::layout::strategy`); their runtime
//! is state (`super::state::StrategyState`). See "Strategies" in
//! `docs/design/train-simulation.md`.

use super::event::StateEvent;
use super::state::StrategyState;
use super::{Output, Simulation};
use crate::layout::destination::Destination;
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

    /// Makes a train's strategy start afresh, keeping only whether it was
    /// running. Called when the train comes to follow another strategy or
    /// the one it follows is edited.
    pub(super) fn reset_strategy(&mut self, train: TrainID, out: &mut Output) {
        let state = match self.state.strategies.get(&train) {
            Some(run) if self.followed_strategy(train).is_some() => Some(StrategyState {
                running: run.running,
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
        if run.running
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
            if !run.running {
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
            .filter(|s| s.running)
            .filter_map(|s| s.due)
            .min()
    }

    /// Ends the dwell and assigns the strategy's next destination. A
    /// scheduled destination the train already stands at counts as reached,
    /// so the train dwells again; a random draw never picks one.
    fn assign_next_destination(&mut self, train: TrainID, now: Time, out: &mut Output) {
        let Some(root) = self.state.train(train).map(|t| t.plan_root()) else {
            return;
        };
        let mut run = self.strategy_state(train);
        run.due = None;
        let picked = self
            .followed_strategy(train)
            .and_then(|strategy| match &strategy.policy {
                Policy::Schedule { destinations, .. } => {
                    if destinations.is_empty() {
                        return None;
                    }
                    let id = destinations[(run.step as usize) % destinations.len()];
                    Some((self.layout.destinations.get(&id)?.clone(), Some(id)))
                }
                Policy::Random {
                    destinations, seed, ..
                } => {
                    let candidates = self.random_candidates(root, destinations.as_deref());
                    if candidates.is_empty() {
                        return None;
                    }
                    let pick = (splitmix64(*seed, run.step) % candidates.len() as u64) as usize;
                    Some(candidates[pick].clone())
                }
            });
        if picked.is_some() {
            run.step += 1;
        }
        self.set_strategy_state(train, Some(run), out);
        if let Some((destination, source)) = picked
            && let Some(plan) = self.build_plan(root, destination, source)
        {
            self.set_plan(train, Some(plan), out);
            self.check_arrival(train, now, out);
        }
    }

    /// What a random strategy may send a train to from `root`: of its own
    /// set of destinations, or of every block of the layout when it has
    /// none, those the train does not stand at. Where other trains are is
    /// no business of a strategy; a stop one of them holds is the planner's
    /// to wait on.
    fn random_candidates(
        &self,
        root: LogicalBlockID,
        destinations: Option<&[DestinationID]>,
    ) -> Vec<(Destination, Option<DestinationID>)> {
        match destinations {
            Some(destinations) => destinations
                .iter()
                .filter_map(|id| Some((self.layout.destinations.get(id)?, *id)))
                .filter(|(destination, _)| !destination.matches(root))
                .map(|(destination, id)| (destination.clone(), Some(id)))
                .collect(),
            None => self
                .layout
                .blocks
                .keys()
                .map(|&block| Destination::block(block))
                .filter(|destination| !destination.matches(root))
                .map(|destination| (destination, None))
                .collect(),
        }
    }
}
