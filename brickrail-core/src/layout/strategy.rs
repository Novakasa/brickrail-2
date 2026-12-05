//! Strategies: pluggable policies that produce destinations over time,
//! defined in the layout independently of trains and assigned to them. See
//! "Strategies" in `docs/design/train-simulation.md`.

use serde::{Deserialize, Serialize};

use crate::primitives::DestinationID;
use crate::time::Duration;

/// A strategy as the user defines it. How it runs is simulation state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Strategy {
    pub name: String,
    pub policy: Policy,
}

/// What a strategy does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Policy {
    /// A fixed, repeating sequence of destinations, each assigned after
    /// dwelling at the previous one.
    Schedule {
        destinations: Vec<DestinationID>,
        dwell: Duration,
    },
    /// Arbitrary destinations, each assigned after dwelling at the previous
    /// one. Deterministic for a given seed.
    Random { dwell: Duration, seed: u64 },
}

impl Strategy {
    pub fn dwell(&self) -> Duration {
        match &self.policy {
            Policy::Schedule { dwell, .. } | Policy::Random { dwell, .. } => *dwell,
        }
    }

    /// Whether a schedule names `destination`.
    pub fn names_destination(&self, destination: DestinationID) -> bool {
        match &self.policy {
            Policy::Schedule { destinations, .. } => destinations.contains(&destination),
            Policy::Random { .. } => false,
        }
    }

    /// The strategy with every schedule entry for `destination` dropped.
    pub fn without_destination(&self, destination: DestinationID) -> Self {
        let policy = match &self.policy {
            Policy::Schedule {
                destinations,
                dwell,
            } => Policy::Schedule {
                destinations: destinations
                    .iter()
                    .copied()
                    .filter(|&d| d != destination)
                    .collect(),
                dwell: *dwell,
            },
            random @ Policy::Random { .. } => random.clone(),
        };
        Strategy {
            name: self.name.clone(),
            policy,
        }
    }
}
