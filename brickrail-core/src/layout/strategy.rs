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

/// What a strategy does. Either policy names the layout destinations it
/// assigns and dwells between them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Policy {
    /// A fixed, repeating sequence of destinations, each assigned after
    /// dwelling at the previous one.
    Schedule {
        destinations: Vec<DestinationID>,
        dwell: Duration,
    },
    /// One of a set of destinations at random, never one the train stands
    /// at, each assigned after dwelling at the previous one. With no set of its own, `None`, it draws from every block of the
    /// layout, each to be reached any way. Deterministic for a given seed.
    Random {
        destinations: Option<Vec<DestinationID>>,
        dwell: Duration,
        seed: u64,
    },
}

impl Strategy {
    pub fn dwell(&self) -> Duration {
        match &self.policy {
            Policy::Schedule { dwell, .. } | Policy::Random { dwell, .. } => *dwell,
        }
    }

    /// The destinations the policy names, in its order: none for a random
    /// policy with no set of its own.
    pub fn destinations(&self) -> &[DestinationID] {
        match &self.policy {
            Policy::Schedule { destinations, .. } => destinations,
            Policy::Random { destinations, .. } => destinations.as_deref().unwrap_or_default(),
        }
    }

    /// Whether the policy names `destination`.
    pub fn names_destination(&self, destination: DestinationID) -> bool {
        self.destinations().contains(&destination)
    }

    /// The strategy with every entry for `destination` dropped. A random
    /// policy's set stays a set of its own, even when it is left empty.
    pub fn without_destination(&self, destination: DestinationID) -> Self {
        let keep = |destinations: &Vec<DestinationID>| {
            destinations
                .iter()
                .copied()
                .filter(|&d| d != destination)
                .collect()
        };
        let policy = match &self.policy {
            Policy::Schedule {
                destinations,
                dwell,
            } => Policy::Schedule {
                destinations: keep(destinations),
                dwell: *dwell,
            },
            Policy::Random {
                destinations,
                dwell,
                seed,
            } => Policy::Random {
                destinations: destinations.as_ref().map(keep),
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
