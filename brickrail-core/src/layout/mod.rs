//! The layout model: tracks, connections, markers, blocks and train
//! definitions, and the graphs derived from them. See `docs/design/layout.md`.

pub mod block;
pub mod change;
pub mod connection;
pub mod logical_graph;
pub mod marker;
pub mod train;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::primitives::{
    BlockDirection, BlockID, DirectedTrackID, Facing, LogicalBlockID, LogicalTrackID,
    TrackConnectionID, TrackID, TrainID,
};
pub use change::{ApplyError, LayoutChange};

use block::BlockData;
use connection::ConnectionGraph;
use logical_graph::{LogicalGraph, build_logical_graph};
use marker::MarkerData;
use train::TrainData;

/// The description of a physical layout: tracks, connections, markers,
/// blocks and train definitions. The simulation runs on a static layout.
///
/// All collections are ordered so that every derived structure and every
/// iteration over the layout is deterministic.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Layout {
    pub tracks: BTreeSet<TrackID>,
    pub connections: BTreeSet<TrackConnectionID>,
    pub markers: BTreeMap<TrackID, MarkerData>,
    pub blocks: BTreeMap<BlockID, BlockData>,
    pub trains: BTreeMap<TrainID, TrainData>,
}

/// Why a layout edit was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    UnknownTrack(TrackID),
    /// A block section must be a non-empty chain of connected directed tracks.
    InvalidSection,
    DuplicateBlock(BlockID),
    DuplicateTrain(TrainID),
}

/// Why a list of directed tracks is not a block section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionError {
    UnknownTrack(TrackID),
    /// A block section must be a non-empty chain of connected directed tracks.
    NotAChain,
}

impl From<SectionError> for LayoutError {
    fn from(error: SectionError) -> Self {
        match error {
            SectionError::UnknownTrack(track) => LayoutError::UnknownTrack(track),
            SectionError::NotAChain => LayoutError::InvalidSection,
        }
    }
}

/// An invariant a layout breaks. See [`Layout::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvalidLayout {
    ConnectionWithoutTrack(TrackConnectionID, TrackID),
    MarkerWithoutTrack(TrackID),
    /// The section is empty or not a chain of existing, connected tracks.
    BlockSection(BlockID),
    /// The section's endpoints do not name the block it is stored under.
    BlockSectionNamesAnotherBlock(BlockID),
    BlockEndpointWithoutMarker(BlockID, TrackID),
}

impl Layout {
    pub fn add_track(&mut self, track: TrackID) {
        self.tracks.insert(track);
    }

    /// Adds a connection; both tracks must exist.
    pub fn add_connection(&mut self, conn: TrackConnectionID) -> Result<(), LayoutError> {
        for directed in [conn.track_a, conn.track_b] {
            if !self.tracks.contains(&directed.track) {
                return Err(LayoutError::UnknownTrack(directed.track));
            }
        }
        self.connections.insert(conn);
        Ok(())
    }

    /// Adds a track and connects it to the given neighbour; both must sit
    /// in adjacent cells and face the shared edge.
    pub fn add_track_connected(&mut self, track: TrackID, to: TrackID) -> Result<(), LayoutError> {
        let conn = track
            .get_connection_to(to)
            .ok_or(LayoutError::InvalidSection)?;
        self.add_track(track);
        self.add_connection(conn)
    }

    /// Places a marker on an existing track.
    pub fn add_marker(&mut self, track: TrackID, data: MarkerData) -> Result<(), LayoutError> {
        if !self.tracks.contains(&track) {
            return Err(LayoutError::UnknownTrack(track));
        }
        self.markers.insert(track, data);
        Ok(())
    }

    /// Checks that `section` is a non-empty chain of existing tracks joined
    /// by existing connections, and names the block it would form.
    pub fn check_section(&self, section: &[DirectedTrackID]) -> Result<BlockID, SectionError> {
        let (Some(first), Some(last)) = (section.first(), section.last()) else {
            return Err(SectionError::NotAChain);
        };
        for directed in section {
            if !self.tracks.contains(&directed.track) {
                return Err(SectionError::UnknownTrack(directed.track));
            }
        }
        for pair in section.windows(2) {
            let conn = TrackConnectionID::new(pair[0], pair[1].opposite());
            if !self.connections.contains(&conn) {
                return Err(SectionError::NotAChain);
            }
        }
        Ok(BlockID::new(first.track, last.track))
    }

    /// Adds a block. Its section must be a chain of existing tracks joined by
    /// existing connections. The block's endpoint markers are spawned with it
    /// on the first and last track of the section, unless markers already sit
    /// there.
    pub fn add_block(&mut self, data: BlockData) -> Result<BlockID, LayoutError> {
        let id = self.check_section(&data.section)?;
        if self.blocks.contains_key(&id) {
            return Err(LayoutError::DuplicateBlock(id));
        }
        for endpoint in [id.track_a, id.track_b] {
            self.markers.entry(endpoint).or_default();
        }
        self.blocks.insert(id, data);
        Ok(id)
    }

    /// Checks the invariants every layout the editor emits satisfies:
    /// connections and markers sit on existing tracks, every block's section
    /// is a chain of connected tracks that names the block, and every block
    /// endpoint carries a marker.
    pub fn validate(&self) -> Result<(), InvalidLayout> {
        for conn in &self.connections {
            for directed in [conn.track_a, conn.track_b] {
                if !self.tracks.contains(&directed.track) {
                    return Err(InvalidLayout::ConnectionWithoutTrack(*conn, directed.track));
                }
            }
        }
        for track in self.markers.keys() {
            if !self.tracks.contains(track) {
                return Err(InvalidLayout::MarkerWithoutTrack(*track));
            }
        }
        for (id, data) in &self.blocks {
            match self.check_section(&data.section) {
                Ok(named) if named == *id => {}
                Ok(_) => return Err(InvalidLayout::BlockSectionNamesAnotherBlock(*id)),
                Err(_) => return Err(InvalidLayout::BlockSection(*id)),
            }
            for endpoint in [id.track_a, id.track_b] {
                if !self.markers.contains_key(&endpoint) {
                    return Err(InvalidLayout::BlockEndpointWithoutMarker(*id, endpoint));
                }
            }
        }
        Ok(())
    }

    pub fn add_train(&mut self, id: TrainID, data: TrainData) -> Result<(), LayoutError> {
        if self.trains.contains_key(&id) {
            return Err(LayoutError::DuplicateTrain(id));
        }
        self.trains.insert(id, data);
        Ok(())
    }

    /// The undirected connection graph over tracks.
    pub fn connection_graph(&self) -> ConnectionGraph {
        let mut graph = ConnectionGraph::default();
        for track in &self.tracks {
            graph.graph.add_node(*track);
        }
        for conn in &self.connections {
            graph.add(*conn);
        }
        graph
    }

    /// The directed graph of logical tracks that pathfinding and leg
    /// construction operate on.
    pub fn logical_graph(&self) -> LogicalGraph {
        build_logical_graph(self.connections.iter(), self.blocks.values())
    }

    /// Every logical block: each block in both travel directions and both
    /// facings.
    pub fn logical_blocks(&self) -> impl Iterator<Item = LogicalBlockID> + '_ {
        self.blocks.keys().flat_map(|&block| {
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
    }

    /// Map from logical track to logical block for every canonical enter
    /// marker.
    pub fn enter_marker_map(&self) -> BTreeMap<LogicalTrackID, LogicalBlockID> {
        self.logical_blocks()
            .map(|logical_block| {
                let data = &self.blocks[&logical_block.block];
                let track = data.enter_logical_track(logical_block.direction, logical_block.facing);
                (track, logical_block)
            })
            .collect()
    }

    /// The canonical enter marker of a logical block.
    pub fn enter_logical_track(&self, logical_block: LogicalBlockID) -> Option<LogicalTrackID> {
        self.blocks
            .get(&logical_block.block)
            .map(|data| data.enter_logical_track(logical_block.direction, logical_block.facing))
    }
}
