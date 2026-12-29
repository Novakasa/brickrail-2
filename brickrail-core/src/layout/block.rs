use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::primitives::{BlockDirection, DirectedTrackID, Facing, LogicalTrackID, TrainSpeed};

/// Per-travel-direction configuration for a block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DirectedBlockConfig {
    /// Read leniently: a passthrough speed once could be unset, stored as
    /// `null`, and a train then passed at cruise speed. See
    /// [`crate::stored`].
    #[serde(deserialize_with = "speed_or_cruise")]
    pub passthrough_speed: TrainSpeed,
}

impl Default for DirectedBlockConfig {
    fn default() -> Self {
        DirectedBlockConfig {
            passthrough_speed: TrainSpeed::Cruise,
        }
    }
}

fn speed_or_cruise<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<TrainSpeed, D::Error> {
    Ok(Option::<TrainSpeed>::deserialize(deserializer)?.unwrap_or(TrainSpeed::Cruise))
}

/// Layout data for a block.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BlockData {
    /// Read leniently: a block once could go without a name, stored as
    /// `null`. See [`crate::stored`].
    #[serde(deserialize_with = "name_or_none")]
    pub name: String,
    pub section: Vec<DirectedTrackID>,
    /// Config for travel aligned with the section direction.
    pub aligned: DirectedBlockConfig,
    /// Config for travel against the section direction.
    pub against: DirectedBlockConfig,
    /// The headings the block is passthrough-only for: a train with one of
    /// them never waits in the block, and enters it only with its way out
    /// already committed. A heading is named by the direction a train with
    /// it would travel facing forward.
    #[serde(default)]
    pub passthrough_only: BTreeSet<BlockDirection>,
    /// No train reverses in the block.
    #[serde(default)]
    pub non_reversible: bool,
}

fn name_or_none<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

impl BlockData {
    /// The same block with its section in the order its id has its
    /// endpoints, from the lesser endpoint track to the greater: a section
    /// given the other way round is reversed, and the two directions'
    /// configurations change places with it, as do the headings, so that
    /// each still belongs to the same way of travelling or standing.
    pub fn with_section_in_id_order(self) -> Self {
        match (self.section.first(), self.section.last()) {
            (Some(first), Some(last)) if first.track > last.track => BlockData {
                section: self.directed_section(BlockDirection::Against),
                aligned: self.against,
                against: self.aligned,
                passthrough_only: self
                    .passthrough_only
                    .iter()
                    .map(BlockDirection::opposite)
                    .collect(),
                non_reversible: self.non_reversible,
                name: self.name,
            },
            _ => self,
        }
    }

    /// The configuration for travel in `direction`.
    pub fn config_for_direction(&self, direction: BlockDirection) -> &DirectedBlockConfig {
        match direction {
            BlockDirection::Aligned => &self.aligned,
            BlockDirection::Against => &self.against,
        }
    }

    /// Section in travel order for a given direction.
    /// Aligned returns the stored section as-is; Against reverses and flips directions.
    pub fn directed_section(&self, direction: BlockDirection) -> Vec<DirectedTrackID> {
        match direction {
            BlockDirection::Aligned => self.section.clone(),
            BlockDirection::Against => self.section.iter().rev().map(|d| d.opposite()).collect(),
        }
    }

    /// The canonical enter marker track for a given direction and facing:
    /// the track where the train's sensor crosses when the body has fully entered.
    pub fn enter_marker_track(&self, direction: BlockDirection, facing: Facing) -> LogicalTrackID {
        match (direction, facing) {
            (BlockDirection::Aligned, Facing::Forward) => {
                LogicalTrackID::new(*self.section.last().unwrap(), Facing::Forward)
            }
            (BlockDirection::Aligned, Facing::Backward) => {
                LogicalTrackID::new(*self.section.first().unwrap(), Facing::Backward)
            }
            (BlockDirection::Against, Facing::Forward) => {
                LogicalTrackID::new(self.section.first().unwrap().opposite(), Facing::Forward)
            }
            (BlockDirection::Against, Facing::Backward) => {
                LogicalTrackID::new(self.section.last().unwrap().opposite(), Facing::Backward)
            }
        }
    }
}
