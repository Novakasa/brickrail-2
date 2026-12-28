//! Strategies: pluggable policies that produce destinations over time,
//! defined in the layout independently of trains and assigned to them. See
//! "Strategies" in `docs/design/train-simulation.md`.

use serde::{Deserialize, Serialize};

use crate::primitives::DestinationID;
use crate::time::Duration;

/// A strategy as the user defines it. How it runs is simulation state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Strategy {
    pub name: String,
    pub policy: StrategyPolicy,
}

/// What a strategy does. Either policy names the layout destinations it
/// assigns and dwells between them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StrategyPolicy {
    /// A fixed, repeating sequence of destinations, each assigned after
    /// dwelling at the previous one.
    Schedule {
        destinations: Vec<DestinationID>,
        #[cfg_attr(feature = "ts", ts(type = "{ secs: number, nanos: number }"))]
        dwell: Duration,
    },
    /// One of a set of destinations at random, never one the train stands
    /// at, each assigned after dwelling at the previous one. Deterministic
    /// for a given seed.
    Random {
        destinations: Vec<DestinationID>,
        #[cfg_attr(feature = "ts", ts(type = "{ secs: number, nanos: number }"))]
        dwell: Duration,
        seed: u64,
    },
}

impl Strategy {
    pub fn dwell(&self) -> Duration {
        match &self.policy {
            StrategyPolicy::Schedule { dwell, .. } | StrategyPolicy::Random { dwell, .. } => *dwell,
        }
    }

    /// The destinations the policy names, in its order.
    pub fn destinations(&self) -> &[DestinationID] {
        match &self.policy {
            StrategyPolicy::Schedule { destinations, .. }
            | StrategyPolicy::Random { destinations, .. } => destinations,
        }
    }

    /// Whether the policy names `destination`.
    pub fn names_destination(&self, destination: DestinationID) -> bool {
        self.destinations().contains(&destination)
    }

    /// The strategy with every entry for `destination` dropped.
    pub fn without_destination(&self, destination: DestinationID) -> Self {
        let keep = |destinations: &Vec<DestinationID>| {
            destinations
                .iter()
                .copied()
                .filter(|&d| d != destination)
                .collect()
        };
        let policy = match &self.policy {
            StrategyPolicy::Schedule {
                destinations,
                dwell,
            } => StrategyPolicy::Schedule {
                destinations: keep(destinations),
                dwell: *dwell,
            },
            StrategyPolicy::Random {
                destinations,
                dwell,
                seed,
            } => StrategyPolicy::Random {
                destinations: keep(destinations),
                dwell: *dwell,
                seed: *seed,
            },
        };
        Strategy {
            name: self.name.clone(),
            policy,
        }
    }
}
