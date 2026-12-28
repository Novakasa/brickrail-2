//! Destinations: the targets trains are sent to, defined once in the layout
//! and named so that strategies can refer to them. See "Destinations" in
//! `docs/design/train-simulation.md`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::primitives::{BlockDirection, BlockID, DirectedBlockID, Facing, LogicalBlockID};

/// A target a train wants to reach: any one of a set of blocks, each with a
/// heading or without. A block without a heading is reached any way round;
/// one with a heading by the train standing there with that heading, facing
/// forward.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Destination {
    pub name: String,
    /// Each block with its heading, the direction a train standing there
    /// would travel facing forward, or with `None` for any way round.
    pub blocks: BTreeMap<BlockID, Option<BlockDirection>>,
}

impl Destination {
    /// A block reached any way round.
    pub fn for_block(block: BlockID) -> Self {
        Destination::for_blocks([block])
    }

    /// Any of several blocks, each reached any way round.
    pub fn for_blocks(blocks: impl IntoIterator<Item = BlockID>) -> Self {
        Destination {
            name: String::new(),
            blocks: blocks.into_iter().map(|block| (block, None)).collect(),
        }
    }

    /// One block, reached with the heading of travelling `directed_block.direction`
    /// facing forward.
    pub fn for_headed_block(directed_block: DirectedBlockID) -> Self {
        Destination {
            name: String::new(),
            blocks: BTreeMap::from([(directed_block.block, Some(directed_block.direction))]),
        }
    }

    /// Whether a train standing in `block` has reached the destination.
    pub fn is_satisfied_in(&self, block: LogicalBlockID) -> bool {
        match self.blocks.get(&block.block) {
            None => false,
            Some(None) => true,
            Some(Some(heading)) => block.direction == *heading && block.facing == Facing::Forward,
        }
    }

    /// The logical blocks that satisfy the destination, block by block.
    pub fn logical_blocks(&self) -> impl Iterator<Item = LogicalBlockID> + '_ {
        const WAYS: [(BlockDirection, Facing); 4] = [
            (BlockDirection::Aligned, Facing::Forward),
            (BlockDirection::Aligned, Facing::Backward),
            (BlockDirection::Against, Facing::Forward),
            (BlockDirection::Against, Facing::Backward),
        ];
        self.blocks.keys().flat_map(move |&block| {
            WAYS.into_iter()
                .map(move |(direction, facing)| LogicalBlockID {
                    block,
                    direction,
                    facing,
                })
                .filter(|&logical| self.is_satisfied_in(logical))
        })
    }

    /// Whether the destination names `block`.
    pub fn names_block(&self, block: BlockID) -> bool {
        self.blocks.contains_key(&block)
    }

    /// The destination without `block`.
    pub fn without_block(&self, block: BlockID) -> Self {
        let mut blocks = self.blocks.clone();
        blocks.remove(&block);
        Destination {
            name: self.name.clone(),
            blocks,
        }
    }
}
