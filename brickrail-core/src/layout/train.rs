use serde::{Deserialize, Serialize};

use crate::primitives::{DirectedBlockID, StrategyID};

/// A train's definition in the layout: its name, the strategy assigned to
/// it, if any, and its home block, if any. A train is placed exactly while
/// it has a home block. Where it stands and what it drives are simulation
/// state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrainData {
    pub name: String,
    pub strategy: Option<StrategyID>,
    /// The block the train stands in, and the travel direction it has
    /// there, when nothing else is known about where it is; it stands there
    /// facing forward. No two trains have their home in the same block.
    #[serde(default)]
    pub home: Option<DirectedBlockID>,
}
