//! The soak run: a layout's placed trains under random strategies, run for
//! many ticks through the control harness, with the invariants checked
//! after every input.
//!
//! A strategy draws from a seed, so a soak run is named by its layout and
//! its seeds, and a failing one is rerun exactly.

use std::collections::BTreeMap;

use crate::layout::Layout;
use crate::layout::destination::Destination;
use crate::layout::strategy::{Strategy, StrategyPolicy};
use crate::primitives::*;
use crate::simulation::{ControlCommand, StateEvent};
use crate::time::Duration;

use super::{Harness, assign, destination, strategy};

/// The time that passes between two inputs of a soak run.
pub const TICK: Duration = Duration::from_millis(100);

/// What a soak run came to.
#[derive(Debug, PartialEq)]
pub struct SoakReport {
    /// Every state event of the run, in order.
    pub events: Vec<StateEvent>,
    /// How many destinations each placed train was given.
    pub destinations_given: BTreeMap<TrainID, usize>,
    /// How many legs each placed train drove.
    pub legs_driven: BTreeMap<TrainID, usize>,
}

impl SoakReport {
    pub fn total_destinations_given(&self) -> usize {
        self.destinations_given.values().sum()
    }

    pub fn total_legs_driven(&self) -> usize {
        self.legs_driven.values().sum()
    }
}

/// Gives the layout a destination for every block, and each placed train a
/// random strategy of its own that draws from all of them. The trains take
/// their seeds from `seeds` in id order.
pub fn with_random_strategies(mut layout: Layout, seeds: &[u64], dwell: Duration) -> Layout {
    let mut next_destination = layout.destinations.keys().map(|id| id.0 + 1).max();
    let blocks: Vec<BlockID> = layout.blocks.keys().copied().collect();
    let destinations: Vec<DestinationID> = blocks
        .into_iter()
        .map(|block| {
            let id = next_destination.unwrap_or(0);
            next_destination = Some(id + 1);
            destination(&mut layout, id, Destination::for_block(block))
        })
        .collect();
    let placed: Vec<TrainID> = layout
        .trains
        .iter()
        .filter(|(_, data)| data.home.is_some())
        .map(|(&train, _)| train)
        .collect();
    assert_eq!(placed.len(), seeds.len(), "a seed for each placed train");
    let mut next_strategy = layout.strategies.keys().map(|id| id.0 + 1).max();
    for (train, &seed) in placed.into_iter().zip(seeds) {
        let id = next_strategy.unwrap_or(0);
        next_strategy = Some(id + 1);
        let policy = StrategyPolicy::Random {
            destinations: destinations.clone(),
            dwell,
            seed,
        };
        let name = "soak".to_string();
        let id = strategy(&mut layout, id, Strategy { name, policy });
        assign(&mut layout, train, id);
    }
    layout
}

/// Begins control on `layout` with every train in its home block, starts
/// every strategy and lets `ticks` ticks pass. Checks the invariants after
/// every input.
pub fn soak_run(layout: Layout, ticks: usize) -> SoakReport {
    let mut harness = Harness::new(layout);
    harness.check_invariants();
    harness.command(ControlCommand::StartStrategies).unwrap();
    harness.check_invariants();
    for _ in 0..ticks {
        harness.advance_by(TICK);
        harness.check_invariants();
    }
    let mut destinations_given: BTreeMap<TrainID, usize> = BTreeMap::new();
    let mut legs_driven: BTreeMap<TrainID, usize> = BTreeMap::new();
    for &train in harness.simulation().state().train_states.keys() {
        destinations_given.insert(train, 0);
        legs_driven.insert(train, 0);
    }
    for event in &harness.events {
        match event {
            StateEvent::SetPlan {
                train,
                plan: Some(_),
            } => *destinations_given.entry(*train).or_default() += 1,
            StateEvent::CompleteLeg { train } => *legs_driven.entry(*train).or_default() += 1,
            _ => {}
        }
    }
    SoakReport {
        events: harness.events,
        destinations_given,
        legs_driven,
    }
}
