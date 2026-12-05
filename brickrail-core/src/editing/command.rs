use serde::{Deserialize, Serialize};

use crate::layout::block::BlockData;
use crate::layout::marker::MarkerData;
use crate::layout::train::TrainData;
use crate::primitives::{BlockID, DirectedTrackID, TrackConnectionID, TrackID, TrainID};

/// A user's intent to change the layout, as large as one gesture. Valid only
/// in edit mode. The editor resolves it into layout changes or rejects it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LayoutCommand {
    /// Add a run of tracks, each connected to the one before it. Tracks the
    /// layout already has are kept; only the missing tracks and connections
    /// are added.
    AddTracks(Vec<TrackID>),
    /// Remove tracks, together with their connections, markers, and every
    /// block whose section runs through them.
    RemoveTracks(Vec<TrackID>),
    /// Join two existing tracks end to end; a portal when they are not
    /// adjacent.
    AddConnection(TrackConnectionID),
    /// Remove a connection, together with every block whose section crosses
    /// it.
    RemoveConnection(TrackConnectionID),
    /// Set or remove the marker on a track. Removing a block's endpoint
    /// marker removes the block.
    SetMarker {
        track: TrackID,
        marker: Option<MarkerData>,
    },
    /// Add a block; its section must be a chain of connected tracks. Endpoint
    /// markers are set where none sit.
    AddBlock(BlockData),
    /// Replace a block's data. The section must keep the block's endpoints.
    SetBlock {
        block: BlockID,
        data: BlockData,
    },
    /// Remove a block. Its markers stay.
    RemoveBlock(BlockID),
    /// Add, change or remove a train definition.
    SetTrain {
        train: TrainID,
        data: Option<TrainData>,
    },
    /// Commands that apply as a whole or not at all, each seeing the changes
    /// of those before it.
    Batch(Vec<LayoutCommand>),
    Undo,
    Redo,
}

/// Why a command was rejected. A command is rejected only when its own intent
/// cannot be met, never because of what depends on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rejection {
    UnknownTrack(TrackID),
    UnknownConnection(TrackConnectionID),
    UnknownBlock(BlockID),
    /// Two consecutive tracks of a run do not connect.
    NotAdjacent {
        from: TrackID,
        to: TrackID,
    },
    /// A block section must be a non-empty chain of connected directed
    /// tracks.
    InvalidSection,
    /// A set block's section has to keep the block's endpoints.
    SectionChangesEndpoints {
        block: BlockID,
        first: DirectedTrackID,
        last: DirectedTrackID,
    },
    DuplicateBlock(BlockID),
    NothingToUndo,
    NothingToRedo,
    /// Undo and redo stand on their own, never inside a batch.
    HistoryInBatch,
}
