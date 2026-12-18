use serde::{Deserialize, Serialize};

use crate::layout::block::BlockData;
use crate::layout::destination::Destination;
use crate::layout::marker::MarkerData;
use crate::layout::strategy::Strategy;
use crate::layout::train::TrainData;
use crate::primitives::{
    BlockID, DestinationID, DirectedBlockID, DirectedTrackID, StrategyID, SwitchID,
    TrackConnectionID, TrackID, TrainID,
};

/// A user's intent to change the layout, as large as one gesture. The editor
/// resolves it into layout changes or rejects it. While control runs, the
/// host accepts it only when the simulation can take its changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum LayoutCommand {
    /// Add a run of tracks, each connected to the one before it. Tracks the
    /// layout already has are kept; only the missing tracks and connections
    /// are added, and a connection that would make a switch inside a block's
    /// section is left out.
    AddTracks(Vec<TrackID>),
    /// Remove tracks, together with their connections, markers, and every
    /// block whose section runs through them.
    RemoveTracks(Vec<TrackID>),
    /// Move tracks `dx` cells east and `dy` cells north: their removal and
    /// re-addition there. What lies wholly on them goes with them: the
    /// connections between them, their markers, and every block whose whole
    /// section they hold, with its place in destinations and as a train's
    /// home. A portal keeps the track end that stays. Everything else that
    /// depended on them is removed as `RemoveTracks` removes it. A track that
    /// lands on one that stays is not laid: the track there stays as it is
    /// and takes the moved track's connections. Like a run, a move lays
    /// what it can: a connection that would make a switch inside a block's
    /// section is left out, and so is a moved block that no longer fits.
    MoveTracks {
        tracks: Vec<TrackID>,
        dx: i32,
        dy: i32,
    },
    /// Join two existing tracks end to end; a portal when they are not
    /// adjacent. The two track ends may be given either way round. Rejected
    /// where it would make a switch inside a block's section.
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
    /// Add a block; its section must be a chain of at least two connected
    /// tracks that crosses no switch and shares no track with another block. Endpoint
    /// markers are set where none sit. The section is stored from the lesser
    /// endpoint track to the greater, whichever way round it is given, each
    /// direction's configuration staying with its way of travelling.
    AddBlock(BlockData),
    /// Replace a block's data. The section must keep the block's endpoints,
    /// and is stored as `AddBlock` stores it. A train whose home it is loses
    /// its home when the block becomes passthrough-only for the home's
    /// heading.
    SetBlock {
        block: BlockID,
        data: BlockData,
    },
    /// Remove a block. Its markers stay; a train whose home it is loses its
    /// home.
    RemoveBlock(BlockID),
    /// Add, change or remove a train definition. An assigned strategy must
    /// exist, and so must a home block, which is no other train's home and
    /// not passthrough-only for the home's heading.
    SetTrain {
        train: TrainID,
        data: Option<TrainData>,
    },
    /// Add, change or remove a destination. It must name at least one
    /// existing block. Removing it drops it from every strategy.
    SetDestination {
        destination: DestinationID,
        data: Option<Destination>,
    },
    /// Add, change or remove a strategy. The destinations it names must
    /// exist. Removing it unassigns it from every train and as the default.
    SetStrategy {
        strategy: StrategyID,
        data: Option<Strategy>,
    },
    /// Set the strategy every train without an assignment of its own
    /// follows, which must exist, or with `None` leave the layout without a
    /// default.
    SetDefaultStrategy(Option<StrategyID>),
    /// Commands that apply as a whole or not at all, each seeing the changes
    /// of those before it.
    Batch(Vec<LayoutCommand>),
    Undo,
    Redo,
}

/// Why a command was rejected. A command is rejected only when its own intent
/// cannot be met, never because of what depends on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "ts",
    derive(ts_rs::TS),
    ts(type = "unknown", rename = "EditRejection")
)]
pub enum Rejection {
    UnknownTrack(TrackID),
    UnknownConnection(TrackConnectionID),
    UnknownBlock(BlockID),
    UnknownDestination(DestinationID),
    UnknownStrategy(StrategyID),
    /// A destination must name at least one logical block.
    EmptyDestination,
    /// Two consecutive tracks of a run do not connect.
    NotAdjacent {
        from: TrackID,
        to: TrackID,
    },
    /// A block section must be a non-empty chain of connected directed
    /// tracks.
    InvalidSection,
    /// A block section ends on two different tracks, one for each of its
    /// endpoint markers.
    SectionTooShort,
    /// A connection inside a block section is a branch of the switch.
    SwitchInSection(SwitchID),
    /// The section shares a track with the block.
    BlockOverlap(BlockID),
    /// A connection would make a switch between two tracks of the block's
    /// section.
    SwitchInBlock {
        switch: SwitchID,
        block: BlockID,
    },
    /// A set block's section has to keep the block's endpoints.
    SectionChangesEndpoints {
        block: BlockID,
        first: DirectedTrackID,
        last: DirectedTrackID,
    },
    DuplicateBlock(BlockID),
    /// The command would leave a block, train, destination or strategy
    /// without a name.
    Unnamed,
    /// The command would leave two of one kind, blocks, trains, destinations
    /// or strategies, with this name.
    NameTaken(String),
    /// The block is another train's home.
    HomeTaken {
        block: BlockID,
        by: TrainID,
    },
    /// The block is passthrough-only for the home's heading.
    HomePassthroughOnly(DirectedBlockID),
    NothingToUndo,
    NothingToRedo,
    /// Undo and redo stand on their own, never inside a batch.
    HistoryInBatch,
}
