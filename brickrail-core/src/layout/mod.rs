//! The layout model: tracks, connections, markers, blocks, train definitions
//! and the hardware bound to them, and the graphs derived from them. See
//! `docs/design/layout.md`.

pub mod block;
pub mod change;
pub mod connection;
pub mod destination;
pub mod fouling;
pub mod hub;
pub mod logical_graph;
pub mod marker;
pub mod strategy;
pub mod switch;
pub mod train;

use std::collections::{BTreeMap, BTreeSet};

use crate::primitives::Port;

use serde::{Deserialize, Serialize};

use crate::primitives::{
    BlockDirection, BlockID, DestinationID, DirectedBlockID, DirectedTrackID, Facing, HubID,
    LogicalBlockID, LogicalTrackID, PulseMotorID, PulseState, StrategyID, SwitchID,
    TrackConnectionID, TrackID, TrainID,
};
pub use change::{LayoutChange, LayoutChangeError, LayoutEntry, SetEntry};

use block::BlockData;
use connection::ConnectionGraph;
use destination::Destination;
use hub::{Binding, HubData, PulseMotorData};
use logical_graph::{LogicalGraph, build_logical_graph};
use marker::MarkerData;
use strategy::Strategy;
use switch::{PulseMotorStates, SwitchData};
use train::TrainData;

/// Everything the user authors: the model of the physical track, tracks,
/// connections, switches, markers and blocks, the trains, destinations and
/// strategies that run on it, and the hardware that moves it.
///
/// All collections are ordered so that every derived structure and every
/// iteration over the layout is deterministic.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "unknown"))]
pub struct Layout {
    pub tracks: BTreeSet<TrackID>,
    pub connections: BTreeSet<TrackConnectionID>,
    /// One entry for every track end with several connections.
    pub switches: BTreeMap<SwitchID, SwitchData>,
    pub markers: BTreeMap<TrackID, MarkerData>,
    /// The directed tracks no train travels along.
    #[serde(default)]
    pub prohibited_directions: BTreeSet<DirectedTrackID>,
    pub blocks: BTreeMap<BlockID, BlockData>,
    pub trains: BTreeMap<TrainID, TrainData>,
    pub destinations: BTreeMap<DestinationID, Destination>,
    pub strategies: BTreeMap<StrategyID, Strategy>,
    /// The strategy every train without an assignment of its own follows.
    #[serde(default)]
    pub default_strategy: Option<StrategyID>,
    #[serde(default)]
    pub hubs: BTreeMap<HubID, HubData>,
    #[serde(default)]
    pub pulse_motors: BTreeMap<PulseMotorID, PulseMotorData>,
}

/// Why a layout edit was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    UnknownTrack(TrackID),
    UnknownBlock(BlockID),
    UnknownDestination(DestinationID),
    UnknownStrategy(StrategyID),
    /// A block section must be a non-empty chain of connected directed tracks.
    InvalidSection,
    /// A block section ends on two different tracks, one for each of its
    /// endpoint markers.
    SectionTooShort,
    /// A connection inside a block section is a branch of the switch.
    SwitchInSection(SwitchID),
    /// The section shares a track with the block.
    SectionOverlapsBlock(BlockID),
    /// The block is another train's home.
    HomeBlockTaken {
        block: BlockID,
        taken_by: TrainID,
    },
    /// The block is passthrough-only for the home's heading.
    HomeBlockIsPassthroughOnly(DirectedBlockID),
    DuplicateBlock(BlockID),
    DuplicateTrain(TrainID),
    DuplicateDestination(DestinationID),
    DuplicateStrategy(StrategyID),
}

/// Why a list of directed tracks is not a block section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionError {
    UnknownTrack(TrackID),
    /// A block section must be a non-empty chain of connected directed tracks.
    NotAChain,
    /// The section starts and ends on the same track, as a single track
    /// does: a block has two endpoint markers, each on a track of its own.
    TooShort,
    /// A connection inside the section is a branch of the switch.
    CrossesSwitch(SwitchID),
    /// The section shares a track with the block.
    Overlaps(BlockID),
}

impl From<SectionError> for LayoutError {
    fn from(error: SectionError) -> Self {
        match error {
            SectionError::UnknownTrack(track) => LayoutError::UnknownTrack(track),
            SectionError::NotAChain => LayoutError::InvalidSection,
            SectionError::TooShort => LayoutError::SectionTooShort,
            SectionError::CrossesSwitch(switch) => LayoutError::SwitchInSection(switch),
            SectionError::Overlaps(block) => LayoutError::SectionOverlapsBlock(block),
        }
    }
}

/// Why a destination does not fit a layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DestinationError {
    UnknownBlock(BlockID),
}

impl From<DestinationError> for LayoutError {
    fn from(error: DestinationError) -> Self {
        match error {
            DestinationError::UnknownBlock(block) => LayoutError::UnknownBlock(block),
        }
    }
}

/// Why a strategy does not fit a layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StrategyError {
    UnknownDestination(DestinationID),
}

impl From<StrategyError> for LayoutError {
    fn from(error: StrategyError) -> Self {
        match error {
            StrategyError::UnknownDestination(id) => LayoutError::UnknownDestination(id),
        }
    }
}

/// Why a train definition does not fit a layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrainError {
    UnknownStrategy(StrategyID),
    UnknownBlock(BlockID),
    /// The block is another train's home.
    HomeBlockTaken {
        block: BlockID,
        taken_by: TrainID,
    },
    /// The block is passthrough-only for the home's heading.
    HomeBlockIsPassthroughOnly(DirectedBlockID),
}

impl From<TrainError> for LayoutError {
    fn from(error: TrainError) -> Self {
        match error {
            TrainError::UnknownStrategy(id) => LayoutError::UnknownStrategy(id),
            TrainError::UnknownBlock(block) => LayoutError::UnknownBlock(block),
            TrainError::HomeBlockTaken { block, taken_by } => {
                LayoutError::HomeBlockTaken { block, taken_by }
            }
            TrainError::HomeBlockIsPassthroughOnly(home) => {
                LayoutError::HomeBlockIsPassthroughOnly(home)
            }
        }
    }
}

/// Why a switch entry does not fit a layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SwitchError {
    UnknownPulseMotor(PulseMotorID),
    /// This pulse motor is in two slots of the entry.
    PulseMotorInTwoSlots(PulseMotorID),
    /// A mapping is for a connection that is no branch of the switch.
    NotABranch(TrackConnectionID),
    /// Two mappings are for this branch.
    BranchMappedTwice(TrackConnectionID),
    /// The mapping of this branch comes after one of a greater branch.
    BranchMappingsOutOfOrder(TrackConnectionID),
    /// The mapping of this branch does not give one state to each slot of
    /// the entry.
    BranchMappingNotForEverySlot(TrackConnectionID),
    /// This branch has a mapping though the entry has no slot, so nothing
    /// could set the switch to it.
    BranchMappedWithoutSlots(TrackConnectionID),
    /// These two branches are mapped to the same pulse motor states, so the
    /// states would not tell which of them the switch is set to.
    BranchesMappedAlike(TrackConnectionID, TrackConnectionID),
}

/// How the bindings of a layout break the rules for them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindingError {
    UnknownHub(HubID),
    /// Two parts are bound to this port.
    PortTaken(Binding),
    /// The hub carries this train's sensor, and a part that is not the
    /// train's is bound to it.
    PilotHubOfTrain {
        hub: HubID,
        train: TrainID,
    },
}

/// A kind of thing the layout holds that the user names: a block, a train, a
/// destination, a strategy, a hub, a pulse motor. Every one of a named kind has a name, and no two
/// of one kind share theirs.
pub trait Named {
    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
}

macro_rules! named {
    ($($kind:ty),*) => {$(
        impl Named for $kind {
            fn name(&self) -> &str {
                &self.name
            }
            fn set_name(&mut self, name: String) {
                self.name = name;
            }
        }
    )*};
}
named!(
    BlockData,
    TrainData,
    Destination,
    Strategy,
    HubData,
    PulseMotorData
);

/// How the names of a kind break the rule for names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameError {
    /// One of the kind has no name.
    NameMissing,
    /// Two of the kind have this name.
    NameTaken(String),
}

fn check_names<'a, T: Named + 'a>(all: impl Iterator<Item = &'a T>) -> Result<(), NameError> {
    let mut seen = BTreeSet::new();
    for one in all {
        if one.name().is_empty() {
            return Err(NameError::NameMissing);
        }
        if !seen.insert(one.name()) {
            return Err(NameError::NameTaken(one.name().to_string()));
        }
    }
    Ok(())
}

/// An invariant a layout breaks. See [`Layout::validate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvalidLayout {
    ConnectionWithoutTrack(TrackConnectionID, TrackID),
    /// A switch entry on a track end with fewer than two connections.
    SwitchWithoutBranches(SwitchID),
    /// A track end with several connections and no switch entry.
    BranchesWithoutSwitch(SwitchID),
    MarkerWithoutTrack(TrackID),
    ProhibitedDirectionWithoutTrack(DirectedTrackID),
    /// The section is empty or not a chain of existing, connected tracks.
    BlockSectionInvalid(BlockID),
    /// The section's endpoints do not name the block it is stored under.
    BlockSectionNamesAnotherBlock(BlockID),
    /// The section runs from the greater endpoint track to the lesser.
    BlockSectionReversed(BlockID),
    /// Two blocks share a track.
    BlocksOverlap(BlockID, BlockID),
    BlockEndpointWithoutMarker(BlockID, TrackID),
    DestinationWithoutBlock(DestinationID, BlockID),
    StrategyWithoutDestination(StrategyID, DestinationID),
    TrainWithoutStrategy(TrainID, StrategyID),
    /// The default strategy is not a strategy of the layout.
    DefaultStrategyUnknown(StrategyID),
    TrainWithoutHomeBlock(TrainID, BlockID),
    /// Two trains have their home in the same block.
    HomeBlockShared(TrainID, TrainID, BlockID),
    /// A train's home is in a block that is passthrough-only for its
    /// heading.
    HomeBlockIsPassthroughOnly(TrainID, BlockID),
    /// One of a named kind without a name, or two of one kind with the
    /// same.
    InvalidNames(NameError),
    InvalidSwitchEntry(SwitchID, SwitchError),
    InvalidBindings(BindingError),
}

impl Layout {
    pub fn add_track(&mut self, track: TrackID) {
        self.tracks.insert(track);
    }

    /// Adds a connection; both tracks must exist. A track end that now has
    /// several connections becomes a switch.
    pub fn add_connection(&mut self, connection: TrackConnectionID) -> Result<(), LayoutError> {
        for directed in [connection.track_a, connection.track_b] {
            if !self.tracks.contains(&directed.track) {
                return Err(LayoutError::UnknownTrack(directed.track));
            }
        }
        self.connections.insert(connection);
        for end in [connection.track_a, connection.track_b] {
            if self.branches(SwitchID(end)).len() > 1 {
                self.switches.entry(SwitchID(end)).or_default();
            }
        }
        Ok(())
    }

    /// The connections that leave the track end a switch is identified by,
    /// in a fixed order: the switch's branches when there are several.
    pub fn branches(&self, switch: SwitchID) -> Vec<TrackConnectionID> {
        self.connections
            .iter()
            .filter(|connection| connection.track_a == switch.0 || connection.track_b == switch.0)
            .copied()
            .collect()
    }

    /// The connections that leave each track end that has any.
    pub fn branches_by_track_end(&self) -> BTreeMap<SwitchID, Vec<TrackConnectionID>> {
        let mut by_end: BTreeMap<SwitchID, Vec<TrackConnectionID>> = BTreeMap::new();
        for connection in &self.connections {
            by_end
                .entry(SwitchID(connection.track_a))
                .or_default()
                .push(*connection);
            if connection.track_b != connection.track_a {
                by_end
                    .entry(SwitchID(connection.track_b))
                    .or_default()
                    .push(*connection);
            }
        }
        by_end
    }

    /// The branch a switch is set to with the pulse motors in
    /// `pulse_motor_states`: the one whose mapping equals the states of the
    /// pulse motors in the switch's slots. A switch has no position while a
    /// slot of it is empty or holds a pulse motor that is unknown, while no
    /// branch maps the states its pulse motors are in, and while it has no
    /// slot at all.
    pub fn switch_position(
        &self,
        switch: SwitchID,
        pulse_motor_states: &PulseMotorStates,
    ) -> Option<TrackConnectionID> {
        let entry = self.switches.get(&switch)?;
        if entry.pulse_motor_slots.is_empty() {
            return None;
        }
        let slot_states: Vec<PulseState> = entry
            .pulse_motor_slots
            .iter()
            .map(|slot| pulse_motor_states.get(&(*slot)?).copied())
            .collect::<Option<_>>()?;
        entry
            .branch_mappings
            .iter()
            .find(|mapping| mapping.slot_states == slot_states)
            .map(|mapping| mapping.branch)
    }

    /// The state each pulse motor of a switch is in while the switch is set
    /// to `branch`, or `None` where the branch cannot be set: it has no
    /// mapping, or a slot of the switch is empty.
    pub fn pulse_motor_states_for_branch(
        &self,
        switch: SwitchID,
        branch: TrackConnectionID,
    ) -> Option<Vec<(PulseMotorID, PulseState)>> {
        let entry = self.switches.get(&switch)?;
        let mapping = entry
            .branch_mappings
            .iter()
            .find(|mapping| mapping.branch == branch)?;
        let pulse_motors: Vec<PulseMotorID> = entry
            .pulse_motor_slots
            .iter()
            .copied()
            .collect::<Option<_>>()?;
        let slot_states = mapping.slot_states.iter().copied();
        Some(pulse_motors.into_iter().zip(slot_states).collect())
    }

    /// The pulse motor states a train needs to travel along `path`: for
    /// each switch it comes to from the branching side and whose branch
    /// there can be set, the state of each of the switch's pulse motors for
    /// that branch. A switch it comes to by a branch needs none: a switch is
    /// sprung, and a train passes it that way however it is set.
    pub fn pulse_motor_states_needed_along(
        &self,
        path: &[DirectedTrackID],
    ) -> Vec<(PulseMotorID, PulseState)> {
        path.windows(2)
            .filter_map(|pair| {
                // The track end the train leaves by is the one that branches.
                let switch = SwitchID(pair[0]);
                let branch = TrackConnectionID::new(pair[0], pair[1].opposite());
                self.pulse_motor_states_for_branch(switch, branch)
            })
            .flatten()
            .collect()
    }

    /// The branches of a switch that can be set, in the switch's order.
    pub fn settable_branches(&self, switch: SwitchID) -> Vec<TrackConnectionID> {
        let mut branches = self.branches(switch);
        branches.retain(|&branch| self.pulse_motor_states_for_branch(switch, branch).is_some());
        branches
    }

    /// Adds a track and connects it to the given neighbour; both must sit
    /// in adjacent cells and face the shared edge.
    pub fn add_track_connected(
        &mut self,
        track: TrackID,
        neighbour: TrackID,
    ) -> Result<(), LayoutError> {
        let connection = track
            .get_connection_to(neighbour)
            .ok_or(LayoutError::InvalidSection)?;
        self.add_track(track);
        self.add_connection(connection)
    }

    /// Places a marker on an existing track.
    pub fn add_marker(&mut self, track: TrackID, data: MarkerData) -> Result<(), LayoutError> {
        if !self.tracks.contains(&track) {
            return Err(LayoutError::UnknownTrack(track));
        }
        self.markers.insert(track, data);
        Ok(())
    }

    /// Checks that `section` is a chain of existing tracks joined by existing
    /// connections, none of them a branch of a switch, that ends on two
    /// different tracks, and names the block it would form.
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
            let connection = TrackConnectionID::new(pair[0], pair[1].opposite());
            if !self.connections.contains(&connection) {
                return Err(SectionError::NotAChain);
            }
            for end in [connection.track_a, connection.track_b] {
                if self.switches.contains_key(&SwitchID(end)) {
                    return Err(SectionError::CrossesSwitch(SwitchID(end)));
                }
            }
        }
        if first.track == last.track {
            return Err(SectionError::TooShort);
        }
        Ok(BlockID::new(first.track, last.track))
    }

    /// Checks that `section` can be the section of a block: that it passes
    /// `check_section` and shares no track with a block other than `except_block`,
    /// the block whose section it replaces, if it does. Names the block.
    pub fn check_block_section(
        &self,
        section: &[DirectedTrackID],
        except_block: Option<BlockID>,
    ) -> Result<BlockID, SectionError> {
        let id = self.check_section(section)?;
        let overlapped = self.blocks.iter().find(|(other, data)| {
            Some(**other) != except_block
                && data
                    .section
                    .iter()
                    .any(|theirs| section.iter().any(|ours| ours.track == theirs.track))
        });
        match overlapped {
            Some((other, _)) => Err(SectionError::Overlaps(*other)),
            None => Ok(id),
        }
    }

    /// The blocks whose section crosses a connection.
    pub fn blocks_crossing_connection(&self, connection: TrackConnectionID) -> Vec<BlockID> {
        self.blocks
            .iter()
            .filter(|(_, data)| {
                data.section
                    .windows(2)
                    .any(|pair| TrackConnectionID::new(pair[0], pair[1].opposite()) == connection)
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// Adds a block. Its section must be a chain of existing tracks joined by
    /// existing connections, cross no switch and share no track with another
    /// block. The block's endpoint markers are spawned with it
    /// on the first and last track of the section, unless markers already sit
    /// there. The section is stored from the lesser endpoint track to the
    /// greater, whichever way round it is given.
    pub fn add_block(&mut self, data: BlockData) -> Result<BlockID, LayoutError> {
        let data = data.with_section_in_id_order();
        let id = self.check_section(&data.section)?;
        if self.blocks.contains_key(&id) {
            return Err(LayoutError::DuplicateBlock(id));
        }
        self.check_block_section(&data.section, None)?;
        for endpoint in [id.track_a, id.track_b] {
            self.markers.entry(endpoint).or_default();
        }
        self.blocks.insert(id, data);
        Ok(id)
    }

    /// Checks the invariants every layout the editor emits satisfies:
    /// connections, markers and prohibited directions sit on existing tracks, the switches are the
    /// track ends with several connections, every block's section is a chain
    /// of connected tracks that crosses no switch, names the block and runs
    /// from the lesser of its endpoint tracks to the greater, no two
    /// blocks share a track, every block
    /// endpoint carries a marker, destinations, schedules, train assignments
    /// and home blocks name only what exists, and no two trains have their
    /// home in the same block, no home is in a block that is passthrough-only
    /// for its heading, the names of each kind are there and differ, every
    /// switch entry passes `check_switch` and the bindings `check_bindings`.
    pub fn validate(&self) -> Result<(), InvalidLayout> {
        for connection in &self.connections {
            for directed in [connection.track_a, connection.track_b] {
                if !self.tracks.contains(&directed.track) {
                    return Err(InvalidLayout::ConnectionWithoutTrack(
                        *connection,
                        directed.track,
                    ));
                }
            }
        }
        let branches = self.branches_by_track_end();
        for switch in self.switches.keys() {
            if branches.get(switch).is_none_or(|b| b.len() < 2) {
                return Err(InvalidLayout::SwitchWithoutBranches(*switch));
            }
        }
        for (end, branches) in &branches {
            if branches.len() > 1 && !self.switches.contains_key(end) {
                return Err(InvalidLayout::BranchesWithoutSwitch(*end));
            }
        }
        for track in self.markers.keys() {
            if !self.tracks.contains(track) {
                return Err(InvalidLayout::MarkerWithoutTrack(*track));
            }
        }
        for directed_track in &self.prohibited_directions {
            if !self.tracks.contains(&directed_track.track) {
                return Err(InvalidLayout::ProhibitedDirectionWithoutTrack(
                    *directed_track,
                ));
            }
        }
        for (id, data) in &self.blocks {
            match self.check_block_section(&data.section, Some(*id)) {
                Ok(named) if named != *id => {
                    return Err(InvalidLayout::BlockSectionNamesAnotherBlock(*id));
                }
                Ok(_) if data.section[0].track != id.track_a => {
                    return Err(InvalidLayout::BlockSectionReversed(*id));
                }
                Ok(_) => {}
                Err(SectionError::Overlaps(other)) => {
                    return Err(InvalidLayout::BlocksOverlap(*id, other));
                }
                Err(_) => return Err(InvalidLayout::BlockSectionInvalid(*id)),
            }
            for endpoint in [id.track_a, id.track_b] {
                if !self.markers.contains_key(&endpoint) {
                    return Err(InvalidLayout::BlockEndpointWithoutMarker(*id, endpoint));
                }
            }
        }
        for (id, destination) in &self.destinations {
            for block in destination.blocks.keys() {
                if !self.blocks.contains_key(block) {
                    return Err(InvalidLayout::DestinationWithoutBlock(*id, *block));
                }
            }
        }
        for (id, strategy) in &self.strategies {
            for destination in strategy.destinations() {
                if !self.destinations.contains_key(destination) {
                    return Err(InvalidLayout::StrategyWithoutDestination(*id, *destination));
                }
            }
        }
        if let Some(strategy) = self.default_strategy
            && !self.strategies.contains_key(&strategy)
        {
            return Err(InvalidLayout::DefaultStrategyUnknown(strategy));
        }
        for (id, train) in &self.trains {
            match self.check_train(*id, train) {
                Ok(()) => {}
                Err(TrainError::UnknownStrategy(strategy)) => {
                    return Err(InvalidLayout::TrainWithoutStrategy(*id, strategy));
                }
                Err(TrainError::UnknownBlock(block)) => {
                    return Err(InvalidLayout::TrainWithoutHomeBlock(*id, block));
                }
                Err(TrainError::HomeBlockTaken { block, taken_by }) => {
                    return Err(InvalidLayout::HomeBlockShared(*id, taken_by, block));
                }
                Err(TrainError::HomeBlockIsPassthroughOnly(home)) => {
                    return Err(InvalidLayout::HomeBlockIsPassthroughOnly(*id, home.block));
                }
            }
        }
        for (id, data) in &self.switches {
            self.check_switch(*id, data)
                .map_err(|error| InvalidLayout::InvalidSwitchEntry(*id, error))?;
        }
        self.check_bindings()
            .map_err(InvalidLayout::InvalidBindings)?;
        self.check_names().map_err(InvalidLayout::InvalidNames)
    }

    /// Checks that the slots of an entry for `switch` hold only pulse
    /// motors the layout has, none of them twice, and that its mappings are
    /// for branches of the switch, one for a branch at most and ordered by
    /// branch, each giving one state to each slot and no two of them the
    /// same states. An entry without slots has no mappings.
    pub fn check_switch(&self, switch: SwitchID, data: &SwitchData) -> Result<(), SwitchError> {
        let mut in_a_slot = BTreeSet::new();
        for pulse_motor in data.pulse_motors() {
            if !self.pulse_motors.contains_key(&pulse_motor) {
                return Err(SwitchError::UnknownPulseMotor(pulse_motor));
            }
            if !in_a_slot.insert(pulse_motor) {
                return Err(SwitchError::PulseMotorInTwoSlots(pulse_motor));
            }
        }
        let branches = self.branches(switch);
        for (index, mapping) in data.branch_mappings.iter().enumerate() {
            if !branches.contains(&mapping.branch) {
                return Err(SwitchError::NotABranch(mapping.branch));
            }
            if data.pulse_motor_slots.is_empty() {
                return Err(SwitchError::BranchMappedWithoutSlots(mapping.branch));
            }
            if mapping.slot_states.len() != data.pulse_motor_slots.len() {
                return Err(SwitchError::BranchMappingNotForEverySlot(mapping.branch));
            }
            for earlier in &data.branch_mappings[..index] {
                if earlier.branch == mapping.branch {
                    return Err(SwitchError::BranchMappedTwice(mapping.branch));
                }
                if earlier.branch > mapping.branch {
                    return Err(SwitchError::BranchMappingsOutOfOrder(mapping.branch));
                }
                if earlier.slot_states == mapping.slot_states {
                    return Err(SwitchError::BranchesMappedAlike(
                        earlier.branch,
                        mapping.branch,
                    ));
                }
            }
        }
        Ok(())
    }

    /// The first port of a hub that no part is bound to, or its first port
    /// where every one is taken.
    pub fn first_free_port(&self, hub: HubID) -> Port {
        let bindings = self.bindings_with_owning_train();
        let taken = |port: &Port| {
            let at_port = |(binding, _): &(Binding, _)| binding.hub == hub && binding.port == *port;
            bindings.iter().any(at_port)
        };
        let free = Port::ALL.into_iter().find(|port| !taken(port));
        free.unwrap_or(Port::A)
    }

    /// The binding of every bound part, with the train the part belongs to
    /// if it is a train's.
    fn bindings_with_owning_train(&self) -> Vec<(Binding, Option<TrainID>)> {
        let of_trains = self.trains.iter().flat_map(|(train, data)| {
            data.hardware
                .bindings()
                .map(|binding| (binding, Some(*train)))
        });
        let of_pulse_motors = self
            .pulse_motors
            .values()
            .filter_map(|data| Some((data.binding?, None)));
        of_trains.chain(of_pulse_motors).collect()
    }

    /// Checks the rules for bindings: each names a hub the layout has, no
    /// two name the same port, and the hub a train's sensor is bound to
    /// carries parts of that train only.
    pub fn check_bindings(&self) -> Result<(), BindingError> {
        let mut pilot_hubs: BTreeMap<HubID, TrainID> = BTreeMap::new();
        for (train, data) in &self.trains {
            if let Some(sensor_binding) = data.hardware.sensor_binding
                && let Some(other_train) = pilot_hubs.insert(sensor_binding.hub, *train)
            {
                return Err(BindingError::PilotHubOfTrain {
                    hub: sensor_binding.hub,
                    train: other_train,
                });
            }
        }
        let mut taken_ports = BTreeSet::new();
        for (binding, owning_train) in self.bindings_with_owning_train() {
            if !self.hubs.contains_key(&binding.hub) {
                return Err(BindingError::UnknownHub(binding.hub));
            }
            if !taken_ports.insert(binding) {
                return Err(BindingError::PortTaken(binding));
            }
            if let Some(pilot_train) = pilot_hubs.get(&binding.hub)
                && owning_train != Some(*pilot_train)
            {
                return Err(BindingError::PilotHubOfTrain {
                    hub: binding.hub,
                    train: *pilot_train,
                });
            }
        }
        Ok(())
    }

    /// Checks the rule for names: every block, train, destination, strategy,
    /// hub and pulse motor has one, and no two of one kind share theirs.
    pub fn check_names(&self) -> Result<(), NameError> {
        check_names(self.blocks.values())?;
        check_names(self.trains.values())?;
        check_names(self.destinations.values())?;
        check_names(self.strategies.values())?;
        check_names(self.hubs.values())?;
        check_names(self.pulse_motors.values())
    }

    /// Adds a train definition; see [`Layout::check_train`].
    pub fn add_train(&mut self, id: TrainID, data: TrainData) -> Result<(), LayoutError> {
        if self.trains.contains_key(&id) {
            return Err(LayoutError::DuplicateTrain(id));
        }
        self.check_train(id, &data)?;
        self.trains.insert(id, data);
        Ok(())
    }

    /// Checks that a definition for train `id` names an existing strategy and
    /// an existing home block that is no other train's home and not
    /// passthrough-only for the home's heading.
    pub fn check_train(&self, id: TrainID, data: &TrainData) -> Result<(), TrainError> {
        if let Some(strategy) = data.strategy
            && !self.strategies.contains_key(&strategy)
        {
            return Err(TrainError::UnknownStrategy(strategy));
        }
        if let Some(home) = data.home {
            if !self.blocks.contains_key(&home.block) {
                return Err(TrainError::UnknownBlock(home.block));
            }
            if let Some(taken_by) = self
                .train_with_home_in(home.block)
                .filter(|other_train| *other_train != id)
            {
                return Err(TrainError::HomeBlockTaken {
                    block: home.block,
                    taken_by,
                });
            }
            if self.is_passthrough_only(home.forward()) {
                return Err(TrainError::HomeBlockIsPassthroughOnly(home));
            }
        }
        Ok(())
    }

    /// Whether `block` is one a train never waits in: its block is
    /// passthrough-only for the heading a train has there.
    pub fn is_passthrough_only(&self, block: LogicalBlockID) -> bool {
        self.blocks
            .get(&block.block)
            .is_some_and(|data| data.passthrough_only.contains(&block.heading()))
    }

    /// Whether a train standing in `block` has reached `destination`: the
    /// destination names it that way round, and a train may wait there.
    pub fn destination_is_satisfied_in(
        &self,
        destination: &Destination,
        block: LogicalBlockID,
    ) -> bool {
        destination.is_satisfied_in(block) && !self.is_passthrough_only(block)
    }

    /// The strategy a train follows: the one assigned to it, or else the
    /// layout's default.
    pub fn followed_strategy(&self, train: &TrainData) -> Option<StrategyID> {
        train.strategy.or(self.default_strategy)
    }

    /// The train whose home is in `block`, if any.
    pub fn train_with_home_in(&self, block: BlockID) -> Option<TrainID> {
        self.trains
            .iter()
            .find(|(_, t)| t.home.is_some_and(|home| home.block == block))
            .map(|(id, _)| *id)
    }

    /// Adds a destination; it must name at least one existing block.
    pub fn add_destination(
        &mut self,
        id: DestinationID,
        destination: Destination,
    ) -> Result<(), LayoutError> {
        if self.destinations.contains_key(&id) {
            return Err(LayoutError::DuplicateDestination(id));
        }
        self.check_destination(&destination)?;
        self.destinations.insert(id, destination);
        Ok(())
    }

    /// Adds a strategy; the destinations it names must exist.
    pub fn add_strategy(&mut self, id: StrategyID, strategy: Strategy) -> Result<(), LayoutError> {
        if self.strategies.contains_key(&id) {
            return Err(LayoutError::DuplicateStrategy(id));
        }
        self.check_strategy(&strategy)?;
        self.strategies.insert(id, strategy);
        Ok(())
    }

    /// Checks that a destination names only existing blocks. It may name
    /// none: nothing satisfies it then.
    pub fn check_destination(&self, destination: &Destination) -> Result<(), DestinationError> {
        for block in destination.blocks.keys() {
            if !self.blocks.contains_key(block) {
                return Err(DestinationError::UnknownBlock(*block));
            }
        }
        Ok(())
    }

    /// Checks that a strategy names only existing destinations.
    pub fn check_strategy(&self, strategy: &Strategy) -> Result<(), StrategyError> {
        for destination in strategy.destinations() {
            if !self.destinations.contains_key(destination) {
                return Err(StrategyError::UnknownDestination(*destination));
            }
        }
        Ok(())
    }

    /// Whether a train may travel along every one of `directed_tracks`:
    /// none of them is a prohibited direction.
    pub fn allows_travel_along(&self, directed_tracks: &[DirectedTrackID]) -> bool {
        directed_tracks
            .iter()
            .all(|directed_track| !self.prohibited_directions.contains(directed_track))
    }

    /// The undirected connection graph over tracks.
    pub fn connection_graph(&self) -> ConnectionGraph {
        let mut graph = ConnectionGraph::default();
        for track in &self.tracks {
            graph.graph.add_node(*track);
        }
        for connection in &self.connections {
            graph.add_connection(*connection);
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
    pub fn logical_blocks_by_enter_marker_track(&self) -> BTreeMap<LogicalTrackID, LogicalBlockID> {
        self.logical_blocks()
            .map(|logical_block| {
                let data = &self.blocks[&logical_block.block];
                let track = data.enter_marker_track(logical_block.direction, logical_block.facing);
                (track, logical_block)
            })
            .collect()
    }

    /// The canonical enter marker of a logical block.
    pub fn enter_marker_track(&self, logical_block: LogicalBlockID) -> Option<LogicalTrackID> {
        self.blocks
            .get(&logical_block.block)
            .map(|data| data.enter_marker_track(logical_block.direction, logical_block.facing))
    }
}
