use serde::{Deserialize, Serialize};

use crate::primitives::StrategyID;

/// A train's definition in the layout: its name and the strategy assigned
/// to it, if any. Where it stands and what it drives are simulation state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrainData {
    pub name: String,
    pub strategy: Option<StrategyID>,
}
