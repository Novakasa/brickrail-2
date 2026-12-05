//! Destinations: the targets trains are sent to, defined once in the layout
//! and named so that strategies can refer to them. See "Destinations" in
//! `docs/design/train-simulation.md`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::primitives::{BlockDirection, BlockID, Facing, LogicalBlockID};

/// A target a train wants to reach: any one of a set of logical blocks. A
/// block appears once per travel direction and facing that satisfies the
/// destination, so a block reachable any way appears four times.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destination {
    pub name: String,
    pub blocks: BTreeSet<LogicalBlockID>,
}

impl Destination {
    /// A block in any direction and facing.
    pub fn block(block: BlockID) -> Self {
        Destination::blocks([block])
    }

    /// Any of several blocks, each in any direction and facing.
    pub fn blocks(blocks: impl IntoIterator<Item = BlockID>) -> Self {
        Destination {
            name: String::new(),
            blocks: blocks
                .into_iter()
                .flat_map(|block| {
                    [BlockDirection::Aligned, BlockDirection::Against]
                        .into_iter()
                        .flat_map(move |direction| {
                            [Facing::Forward, Facing::Backward]
                                .into_iter()
                                .map(move |facing| LogicalBlockID {
                                    block,
                                    direction,
                                    facing,
                                })
                        })
                })
                .collect(),
        }
    }

    /// One block in one direction and facing.
    pub fn logical_block(block: LogicalBlockID) -> Self {
        Destination {
            name: String::new(),
            blocks: BTreeSet::from([block]),
        }
    }

    pub fn matches(&self, block: LogicalBlockID) -> bool {
        self.blocks.contains(&block)
    }

    /// Whether any of the destination's logical blocks is `block`.
    pub fn names_block(&self, block: BlockID) -> bool {
        self.blocks.iter().any(|b| b.block == block)
    }

    /// The destination with every logical block of `block` removed.
    pub fn without_block(&self, block: BlockID) -> Self {
        Destination {
            name: self.name.clone(),
            blocks: self
                .blocks
                .iter()
                .filter(|b| b.block != block)
                .copied()
                .collect(),
        }
    }
}
