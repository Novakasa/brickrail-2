use serde::{Deserialize, Serialize};

use crate::layout::block::BlockData;
use crate::layout::destination::Destination;
use crate::layout::hub::{Binding, HubData, PulseMotorData};
use crate::layout::marker::MarkerData;
use crate::layout::strategy::Strategy;
use crate::layout::switch::SwitchData;
use crate::layout::train::TrainData;
use crate::primitives::{
    BlockID, DestinationID, DirectedBlockID, DirectedTrackID, HubID, PulseMotorID, StrategyID,
    SwitchID, TrackConnectionID, TrackDirection, TrackID, TrainID,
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
    /// section, or a portal a branch of a switch, is left out.
    AddTracks(Vec<TrackID>),
    /// Remove tracks, together with their connections, markers, prohibited
    /// directions, and every block whose section runs through them.
    RemoveTracks(Vec<TrackID>),
    /// Move tracks `dx` cells east and `dy` cells north: their removal and
    /// re-addition there. What lies wholly on them goes with them: the
    /// connections between them, their markers and prohibited directions,
    /// and every block whose whole
    /// section they hold, with its place in destinations and as a train's
    /// home. A portal keeps the track end that stays. Everything else that
    /// depended on them is removed as `RemoveTracks` removes it. A track that
    /// lands on one that stays is not laid: the track there stays as it is
    /// and takes the moved track's connections. Like a run, a move lays
    /// what it can: a connection that would make a switch inside a block's
    /// section, or a portal a branch of a switch, is left out, and so is a
    /// moved block that no longer fits.
    MoveTracks {
        tracks: Vec<TrackID>,
        dx: i32,
        dy: i32,
    },
    /// Join two existing tracks end to end; a portal when they are not
    /// adjacent. The two track ends may be given either way round. Rejected
    /// where it would make a switch inside a block's section, or a switch
    /// with a portal among its branches: a portal is the only connection at
    /// either of its track ends.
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
    /// Set which directions of travel along a track are prohibited: these
    /// and no other.
    SetProhibitedDirections {
        track: TrackID,
        directions: Vec<TrackDirection>,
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
    /// not passthrough-only for the home's heading. The bindings of its
    /// hardware must fit the layout's other bindings.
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
    /// Replace a switch's entry: the slots for the pulse motors that move
    /// it, each empty or holding a pulse motor that exists and that no
    /// other slot of the entry holds, and a mapping for any of its
    /// branches. Each mapping gives one state to each slot, and no two the
    /// same states; an entry without slots has no mappings.
    SetSwitch {
        switch: SwitchID,
        data: SwitchData,
    },
    /// Add, change or remove a hub. Removing it unbinds every part bound to
    /// it.
    SetHub {
        hub: HubID,
        data: Option<HubData>,
    },
    /// Add, change or remove a pulse motor. Its binding must fit the
    /// layout's other bindings. Removing it empties every slot of a switch
    /// entry that holds it; the mappings stay.
    SetPulseMotor {
        pulse_motor: PulseMotorID,
        data: Option<PulseMotorData>,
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub enum LayoutCommandRejection {
    UnknownTrack(TrackID),
    UnknownConnection(TrackConnectionID),
    UnknownBlock(BlockID),
    UnknownDestination(DestinationID),
    UnknownStrategy(StrategyID),
    UnknownSwitch(SwitchID),
    UnknownHub(HubID),
    UnknownPulseMotor(PulseMotorID),
    /// Two consecutive tracks of a run do not connect.
    TracksNotAdjacent {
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
    SectionOverlapsBlock(BlockID),
    /// A connection would make a switch between two tracks of the block's
    /// section.
    SwitchInBlock {
        switch: SwitchID,
        block: BlockID,
    },
    /// A connection would make the switch with a portal among its branches.
    PortalBranch(SwitchID),
    /// A set block's section has to keep the block's endpoints.
    SectionChangesEndpoints {
        block: BlockID,
        first: DirectedTrackID,
        last: DirectedTrackID,
    },
    DuplicateBlock(BlockID),
    /// The command would leave one of a named kind without a name.
    NameMissing,
    /// The command would leave two of one named kind with this name.
    NameTaken(String),
    /// A switch entry's mapping is for a connection that is no branch of the
    /// switch.
    NotABranch {
        switch: SwitchID,
        connection: TrackConnectionID,
    },
    /// A switch entry has two mappings for this branch.
    BranchMappedTwice {
        switch: SwitchID,
        branch: TrackConnectionID,
    },
    /// The mapping of this branch does not give one state to each slot of
    /// the switch entry.
    BranchMappingNotForEverySlot {
        switch: SwitchID,
        branch: TrackConnectionID,
    },
    /// A switch entry has a mapping for this branch and no slot.
    BranchMappedWithoutSlots {
        switch: SwitchID,
        branch: TrackConnectionID,
    },
    /// A switch entry holds this pulse motor in two of its slots.
    PulseMotorInTwoSlots {
        switch: SwitchID,
        pulse_motor: PulseMotorID,
    },
    /// A switch entry maps these two branches to the same pulse motor
    /// states.
    BranchesMappedAlike {
        switch: SwitchID,
        branches: [TrackConnectionID; 2],
    },
    /// The command would leave two parts bound to this port.
    PortTaken(Binding),
    /// The hub carries this train's sensor, and the command would leave a
    /// part that is not the train's bound to it.
    PilotHubOfTrain {
        hub: HubID,
        train: TrainID,
    },
    /// The block is another train's home.
    HomeBlockTaken {
        block: BlockID,
        taken_by: TrainID,
    },
    /// The block is passthrough-only for the home's heading.
    HomeBlockIsPassthroughOnly(DirectedBlockID),
    NothingToUndo,
    NothingToRedo,
    /// Undo and redo stand on their own, never inside a batch.
    UndoOrRedoInBatch,
}
