//! Resolving: a pure function from the layout and a command to the command's
//! changes, or the reason it is rejected. Cascades keep the layout valid
//! after each command.

use crate::layout::block::BlockData;
use crate::layout::destination::Destination;
use crate::layout::hub::{HubData, PulseMotorData};
use crate::layout::marker::MarkerData;
use crate::layout::strategy::Strategy;
use crate::layout::switch::SwitchData;
use crate::layout::train::TrainData;
use crate::layout::{
    BindingError, DestinationError, Layout, LayoutChange, LayoutEntry, NameError, SectionError,
    SetEntry, StrategyError, SwitchError, TrainError,
};
use std::collections::{BTreeMap, BTreeSet};

use crate::primitives::{
    BlockID, CellID, DestinationID, DirectedBlockID, DirectedTrackID, HubID, PulseMotorID,
    StrategyID, SwitchID, TrackConnectionID, TrackDirection, TrackID,
};

use super::command::{LayoutCommand, LayoutCommandRejection};

/// Resolves `command` against `layout` without changing it. Undo and redo
/// are the editor's business and are rejected here.
pub fn resolve_command(
    layout: &Layout,
    command: &LayoutCommand,
) -> Result<Vec<LayoutChange>, LayoutCommandRejection> {
    let mut command_resolver = CommandResolver {
        scratch_layout: layout.clone(),
        resolved_changes: Vec::new(),
    };
    command_resolver.resolve_command_and_check_names_and_bindings(command)?;
    Ok(command_resolver.resolved_changes)
}

/// A scratch layout that the changes resolved so far are applied to, so that
/// later steps see the earlier ones.
struct CommandResolver {
    scratch_layout: Layout,
    resolved_changes: Vec<LayoutChange>,
}

impl CommandResolver {
    fn apply_and_record_change(&mut self, change: LayoutChange) {
        self.scratch_layout
            .apply_change(&change)
            .expect("a resolved change fits the layout it was resolved against");
        self.resolved_changes.push(change);
    }

    /// Resolves one command. The rules for names and for bindings are rules
    /// for the layout a command leaves, whatever the command and whatever it
    /// cascaded to: they are checked here, for the whole layout at once,
    /// after each command of a batch as after a command on its own.
    fn resolve_command_and_check_names_and_bindings(
        &mut self,
        command: &LayoutCommand,
    ) -> Result<(), LayoutCommandRejection> {
        self.resolve_command(command)?;
        if matches!(command, LayoutCommand::Batch(_)) {
            return Ok(());
        }
        self.scratch_layout
            .check_names()
            .map_err(|error| match error {
                NameError::NameMissing => LayoutCommandRejection::NameMissing,
                NameError::NameTaken(name) => LayoutCommandRejection::NameTaken(name),
            })?;
        self.scratch_layout
            .check_bindings()
            .map_err(|error| match error {
                BindingError::UnknownHub(hub) => LayoutCommandRejection::UnknownHub(hub),
                BindingError::PortTaken(binding) => LayoutCommandRejection::PortTaken(binding),
                BindingError::PilotHubOfTrain { hub, train } => {
                    LayoutCommandRejection::PilotHubOfTrain { hub, train }
                }
            })
    }

    fn resolve_command(&mut self, command: &LayoutCommand) -> Result<(), LayoutCommandRejection> {
        match command {
            LayoutCommand::AddTracks(tracks) => self.add_tracks(tracks),
            LayoutCommand::RemoveTracks(tracks) => {
                for track in tracks {
                    self.remove_track(*track)?;
                }
                Ok(())
            }
            LayoutCommand::MoveTracks { tracks, dx, dy } => self.move_tracks(tracks, *dx, *dy),
            LayoutCommand::AddConnection(connection) => self.add_connection(*connection),
            LayoutCommand::RemoveConnection(connection) => self.remove_connection(*connection),
            LayoutCommand::SetMarker { track, marker } => {
                if !self.scratch_layout.tracks.contains(track) {
                    return Err(LayoutCommandRejection::UnknownTrack(*track));
                }
                if marker.is_none() {
                    for block in self.blocks_with_endpoint(*track) {
                        self.remove_block(block);
                    }
                }
                self.set_entry(*track, marker.clone());
                Ok(())
            }
            LayoutCommand::SetProhibitedDirections { track, directions } => {
                if !self.scratch_layout.tracks.contains(track) {
                    return Err(LayoutCommandRejection::UnknownTrack(*track));
                }
                self.set_prohibited_directions(*track, directions);
                Ok(())
            }
            LayoutCommand::AddBlock(data) => {
                let data = data.clone().with_section_in_id_order();
                let id = self.scratch_layout.check_section(&data.section)?;
                if self.scratch_layout.blocks.contains_key(&id) {
                    return Err(LayoutCommandRejection::DuplicateBlock(id));
                }
                self.scratch_layout
                    .check_block_section(&data.section, None)?;
                for endpoint in [id.track_a, id.track_b] {
                    if !self.scratch_layout.markers.contains_key(&endpoint) {
                        self.set_entry(endpoint, Some(MarkerData::default()));
                    }
                }
                self.set_entry(id, Some(data));
                Ok(())
            }
            LayoutCommand::SetBlock { block, data } => {
                if !self.scratch_layout.blocks.contains_key(block) {
                    return Err(LayoutCommandRejection::UnknownBlock(*block));
                }
                let data = data.clone().with_section_in_id_order();
                let id = self
                    .scratch_layout
                    .check_block_section(&data.section, Some(*block))?;
                if id != *block {
                    return Err(LayoutCommandRejection::SectionChangesEndpoints {
                        block: *block,
                        first: data.section[0],
                        last: data.section[data.section.len() - 1],
                    });
                }
                // A home is in no block that is passthrough-only for its
                // heading.
                if let Some(train) = self.scratch_layout.train_with_home_in(*block) {
                    let mut train_data = self.scratch_layout.trains[&train].clone();
                    if train_data
                        .home
                        .is_some_and(|home| data.passthrough_only.contains(&home.direction))
                    {
                        train_data.home = None;
                        self.set_entry(train, Some(train_data));
                    }
                }
                self.set_entry(*block, Some(data));
                Ok(())
            }
            LayoutCommand::RemoveBlock(block) => {
                if !self.scratch_layout.blocks.contains_key(block) {
                    return Err(LayoutCommandRejection::UnknownBlock(*block));
                }
                self.remove_block(*block);
                Ok(())
            }
            LayoutCommand::SetTrain { train, data } => {
                if let Some(data) = data {
                    self.scratch_layout.check_train(*train, data)?;
                }
                self.set_entry(*train, data.clone());
                Ok(())
            }
            LayoutCommand::SetDestination { destination, data } => {
                match data {
                    Some(data) => {
                        self.scratch_layout.check_destination(data)?;
                        self.set_entry(*destination, Some(data.clone()));
                    }
                    None => {
                        if !self.scratch_layout.destinations.contains_key(destination) {
                            return Err(LayoutCommandRejection::UnknownDestination(*destination));
                        }
                        self.remove_destination(*destination);
                    }
                }
                Ok(())
            }
            LayoutCommand::SetStrategy { strategy, data } => {
                match data {
                    Some(data) => {
                        self.scratch_layout.check_strategy(data)?;
                        self.set_entry(*strategy, Some(data.clone()));
                    }
                    None => {
                        if !self.scratch_layout.strategies.contains_key(strategy) {
                            return Err(LayoutCommandRejection::UnknownStrategy(*strategy));
                        }
                        self.remove_strategy(*strategy);
                    }
                }
                Ok(())
            }
            LayoutCommand::SetDefaultStrategy(strategy) => {
                if let Some(strategy) = strategy
                    && !self.scratch_layout.strategies.contains_key(strategy)
                {
                    return Err(LayoutCommandRejection::UnknownStrategy(*strategy));
                }
                self.set_default_strategy(*strategy);
                Ok(())
            }
            LayoutCommand::SetSwitch { switch, data } => {
                if !self.scratch_layout.switches.contains_key(switch) {
                    return Err(LayoutCommandRejection::UnknownSwitch(*switch));
                }
                let data = data.clone().with_mappings_in_branch_order();
                self.scratch_layout
                    .check_switch(*switch, &data)
                    .map_err(|error| switch_rejection(*switch, error))?;
                self.set_entry(*switch, Some(data));
                Ok(())
            }
            LayoutCommand::SetHub { hub, data } => {
                match data {
                    Some(data) => self.set_entry(*hub, Some(data.clone())),
                    None => {
                        if !self.scratch_layout.hubs.contains_key(hub) {
                            return Err(LayoutCommandRejection::UnknownHub(*hub));
                        }
                        self.remove_hub(*hub);
                    }
                }
                Ok(())
            }
            LayoutCommand::SetPulseMotor { pulse_motor, data } => {
                match data {
                    Some(data) => self.set_entry(*pulse_motor, Some(data.clone())),
                    None => {
                        if !self.scratch_layout.pulse_motors.contains_key(pulse_motor) {
                            return Err(LayoutCommandRejection::UnknownPulseMotor(*pulse_motor));
                        }
                        self.remove_pulse_motor(*pulse_motor);
                    }
                }
                Ok(())
            }
            LayoutCommand::Batch(commands) => {
                for command in commands {
                    if matches!(command, LayoutCommand::Undo | LayoutCommand::Redo) {
                        return Err(LayoutCommandRejection::UndoOrRedoInBatch);
                    }
                    self.resolve_command_and_check_names_and_bindings(command)?;
                }
                Ok(())
            }
            LayoutCommand::Undo => Err(LayoutCommandRejection::NothingToUndo),
            LayoutCommand::Redo => Err(LayoutCommandRejection::NothingToRedo),
        }
    }

    fn add_tracks(&mut self, tracks: &[TrackID]) -> Result<(), LayoutCommandRejection> {
        // Validate the whole run before emitting anything, so a rejected run
        // leaves no half-added tracks in the scratch layout.
        let mut connections = Vec::new();
        for pair in tracks.windows(2) {
            let connection = pair[0].get_connection_to(pair[1]).ok_or(
                LayoutCommandRejection::TracksNotAdjacent {
                    from: pair[0],
                    to: pair[1],
                },
            )?;
            connections.push(connection);
        }
        for track in tracks {
            if !self.scratch_layout.tracks.contains(track) {
                self.apply_and_record_change(LayoutChange::AddTrack(*track));
            }
        }
        // A run lays what it can: a connection that would make a switch
        // inside a block's section, or a portal a branch of a switch, is
        // left out, and the rest of the run stands.
        for connection in connections {
            if self.rejection_of_connection(connection).is_none() {
                self.add_connection_and_switches(connection);
            }
        }
        Ok(())
    }

    /// Why a connection the layout does not have may not join it, if it may
    /// not.
    fn rejection_of_connection(
        &self,
        connection: TrackConnectionID,
    ) -> Option<LayoutCommandRejection> {
        if let Some((switch, block)) = self.switch_connection_would_make_in_block(connection) {
            return Some(LayoutCommandRejection::SwitchInBlock { switch, block });
        }
        self.switch_connection_would_make_with_portal_branch(connection)
            .map(LayoutCommandRejection::PortalBranch)
    }

    /// The switch a connection the layout does not have would make with a
    /// portal among its branches: a track end that has a connection
    /// already, where that one or the new one is a portal.
    fn switch_connection_would_make_with_portal_branch(
        &self,
        connection: TrackConnectionID,
    ) -> Option<SwitchID> {
        if self.scratch_layout.connections.contains(&connection) {
            return None;
        }
        [connection.track_a, connection.track_b]
            .into_iter()
            .map(SwitchID)
            .find(|&switch| {
                let branches = self.scratch_layout.branches(switch);
                !branches.is_empty()
                    && (connection.is_portal() || branches.iter().any(|branch| branch.is_portal()))
            })
    }

    /// The switch a connection the layout does not have would make between
    /// two tracks of a block's section, with that block: a track end the
    /// connection would give a second branch, where a block's section
    /// crosses the first.
    fn switch_connection_would_make_in_block(
        &self,
        connection: TrackConnectionID,
    ) -> Option<(SwitchID, BlockID)> {
        if self.scratch_layout.connections.contains(&connection) {
            return None;
        }
        [connection.track_a, connection.track_b]
            .into_iter()
            .find_map(|end| {
                let branches = self.scratch_layout.branches(SwitchID(end));
                let crossed = branches.into_iter().find_map(|branch| {
                    self.scratch_layout
                        .blocks_crossing_connection(branch)
                        .first()
                        .copied()
                });
                crossed.map(|block| (SwitchID(end), block))
            })
    }

    /// Adds a connection the layout does not have. A track end that has
    /// several connections with it becomes a switch; one that was a switch
    /// already keeps its entry, which has no mapping for the new branch.
    fn add_connection_and_switches(&mut self, connection: TrackConnectionID) {
        if self.scratch_layout.connections.contains(&connection) {
            return;
        }
        self.apply_and_record_change(LayoutChange::AddConnection(connection));
        for end in [connection.track_a, connection.track_b] {
            let is_switch = self.scratch_layout.branches(SwitchID(end)).len() > 1;
            if is_switch && !self.scratch_layout.switches.contains_key(&SwitchID(end)) {
                self.set_entry(SwitchID(end), Some(SwitchData::default()));
            }
        }
    }

    /// Removes a connection. A switch left with a single connection goes
    /// first, and one that stays a switch loses its mapping for the branch.
    fn remove_connection_and_switches(&mut self, connection: TrackConnectionID) {
        for end in [connection.track_a, connection.track_b] {
            let switch = SwitchID(end);
            let Some(data) = self.scratch_layout.switches.get(&switch) else {
                continue;
            };
            let remaining = (self.scratch_layout.branches(switch).len() > 2)
                .then(|| data.clone().without_branch(connection));
            self.set_entry(switch, remaining);
        }
        self.apply_and_record_change(LayoutChange::RemoveConnection(connection));
    }

    fn remove_track(&mut self, track: TrackID) -> Result<(), LayoutCommandRejection> {
        if !self.scratch_layout.tracks.contains(&track) {
            return Err(LayoutCommandRejection::UnknownTrack(track));
        }
        for block in self.blocks_through_track(track) {
            self.remove_block(block);
        }
        if self.scratch_layout.markers.contains_key(&track) {
            self.set_entry::<MarkerData>(track, None);
        }
        self.set_prohibited_directions(track, &[]);
        let connections: Vec<TrackConnectionID> = self
            .scratch_layout
            .connections
            .iter()
            .filter(|connection| connection.other(track).is_some())
            .copied()
            .collect();
        for connection in connections {
            self.remove_connection_and_switches(connection);
        }
        self.apply_and_record_change(LayoutChange::RemoveTrack(track));
        Ok(())
    }

    /// Moves tracks by removing them and adding them again `dx` and `dy`
    /// cells on, and puts back there what lay wholly on them.
    fn move_tracks(
        &mut self,
        tracks: &[TrackID],
        dx: i32,
        dy: i32,
    ) -> Result<(), LayoutCommandRejection> {
        let moved: BTreeSet<TrackID> = tracks.iter().copied().collect();
        if let Some(unknown) = moved
            .iter()
            .find(|t| !self.scratch_layout.tracks.contains(t))
        {
            return Err(LayoutCommandRejection::UnknownTrack(*unknown));
        }
        if (dx, dy) == (0, 0) {
            return Ok(());
        }
        // Where a track is after the move: a moved one shifted, any other
        // where it was.
        let place = |track: TrackID| {
            if !moved.contains(&track) {
                return track;
            }
            let cell = CellID::new(track.cell.x + dx, track.cell.y + dy, track.cell.l);
            TrackID::new(cell, track.orientation)
        };
        let place_end =
            |end: DirectedTrackID| DirectedTrackID::new(place(end.track), end.direction);
        // What goes with the tracks, as it is before they are removed. A
        // connection goes if both its tracks do, or if it is a portal, whose
        // other end need not lie beside it.
        let before = self.scratch_layout.clone();
        let in_move = |end: DirectedTrackID| moved.contains(&end.track);
        let connections: Vec<TrackConnectionID> = before
            .connections
            .iter()
            .filter(
                |connection| match (in_move(connection.track_a), in_move(connection.track_b)) {
                    (true, true) => true,
                    (false, false) => false,
                    _ => connection.is_portal(),
                },
            )
            .map(|connection| {
                TrackConnectionID::new(place_end(connection.track_a), place_end(connection.track_b))
            })
            .collect();
        let blocks: Vec<(BlockID, BlockData)> = before
            .blocks
            .iter()
            .filter(|(_, data)| data.section.iter().all(|&end| in_move(end)))
            .map(|(&id, data)| (id, data.clone()))
            .collect();

        for &track in &moved {
            self.remove_track(track)?;
        }
        // A track that lands on one that stays is not laid: the track there
        // stays as it is, with its marker, its prohibited directions, its
        // switches and its block, and
        // takes the moved track's connections. Like a run, a move lays what
        // it can: it leaves out a connection that would make a switch inside
        // a block's section or a portal a branch of a switch, and a block
        // that no longer fits where it lands.
        let mut met: BTreeSet<TrackID> = BTreeSet::new();
        for &track in &moved {
            if self.scratch_layout.tracks.contains(&place(track)) {
                met.insert(place(track));
            } else {
                self.apply_and_record_change(LayoutChange::AddTrack(place(track)));
            }
        }
        for connection in connections {
            if self.rejection_of_connection(connection).is_none() {
                self.add_connection_and_switches(connection);
            }
        }
        for (&switch, data) in &before.switches {
            let to = SwitchID(place_end(switch.0));
            let laid = in_move(switch.0) && !met.contains(&to.0.track);
            if laid && self.scratch_layout.switches.contains_key(&to) {
                // The entry goes with its switch, each mapping with its
                // branch; a branch that was not laid again has none.
                let branches = self.scratch_layout.branches(to);
                let mut data = data.clone();
                for mapping in &mut data.branch_mappings {
                    let branch = mapping.branch;
                    mapping.branch = TrackConnectionID::new(
                        place_end(branch.track_a),
                        place_end(branch.track_b),
                    );
                }
                data.branch_mappings
                    .retain(|mapping| branches.contains(&mapping.branch));
                self.set_entry(to, Some(data.with_mappings_in_branch_order()));
            }
        }
        for (&track, data) in &before.markers {
            if moved.contains(&track) && !self.scratch_layout.markers.contains_key(&place(track)) {
                self.set_entry(place(track), Some(data.clone()));
            }
        }
        for &directed_track in &before.prohibited_directions {
            let laid = in_move(directed_track) && !met.contains(&place(directed_track.track));
            if laid {
                self.apply_and_record_change(LayoutChange::ProhibitDirection(place_end(
                    directed_track,
                )));
            }
        }
        let mut renamed: BTreeMap<BlockID, BlockID> = BTreeMap::new();
        for (old, mut data) in blocks {
            data.section = data.section.iter().map(|&end| place_end(end)).collect();
            let data = data.with_section_in_id_order();
            if let Ok(id) = self.scratch_layout.check_block_section(&data.section, None) {
                self.set_entry(id, Some(data));
                renamed.insert(old, id);
            }
        }

        // Removing the blocks took them out of destinations and train
        // homes, and emptied destinations out of strategies: each gets back
        // what the layout has again.
        for (&id, destination) in &before.destinations {
            if !renamed.keys().any(|&block| destination.names_block(block)) {
                continue;
            }
            let blocks = destination
                .blocks
                .iter()
                .map(|(block, &heading)| (*renamed.get(block).unwrap_or(block), heading))
                .filter(|(block, _)| self.scratch_layout.blocks.contains_key(block))
                .collect();
            self.set_entry(
                id,
                Some(Destination {
                    name: destination.name.clone(),
                    blocks,
                }),
            );
        }
        for (&id, strategy) in &before.strategies {
            let gone: Vec<DestinationID> = strategy
                .destinations()
                .iter()
                .copied()
                .filter(|destination| {
                    before.destinations.contains_key(destination)
                        && !self.scratch_layout.destinations.contains_key(destination)
                })
                .collect();
            let kept = gone
                .into_iter()
                .fold(strategy.clone(), |kept, d| kept.without_destination(d));
            self.set_entry(id, Some(kept));
        }
        for (&id, train) in &before.trains {
            let home = train.home.and_then(|home| {
                let block = *renamed.get(&home.block)?;
                Some(DirectedBlockID { block, ..home })
            });
            if home.is_some() {
                let mut data = self.scratch_layout.trains[&id].clone();
                data.home = home;
                self.set_entry(id, Some(data));
            }
        }
        Ok(())
    }

    fn add_connection(
        &mut self,
        connection: TrackConnectionID,
    ) -> Result<(), LayoutCommandRejection> {
        // Whichever way round the command names its two track ends.
        let connection = TrackConnectionID::new(connection.track_a, connection.track_b);
        for directed in [connection.track_a, connection.track_b] {
            if !self.scratch_layout.tracks.contains(&directed.track) {
                return Err(LayoutCommandRejection::UnknownTrack(directed.track));
            }
        }
        if let Some(rejection) = self.rejection_of_connection(connection) {
            return Err(rejection);
        }
        self.add_connection_and_switches(connection);
        Ok(())
    }

    fn remove_connection(
        &mut self,
        connection: TrackConnectionID,
    ) -> Result<(), LayoutCommandRejection> {
        let connection = TrackConnectionID::new(connection.track_a, connection.track_b);
        if !self.scratch_layout.connections.contains(&connection) {
            return Err(LayoutCommandRejection::UnknownConnection(connection));
        }
        for block in self.scratch_layout.blocks_crossing_connection(connection) {
            self.remove_block(block);
        }
        self.remove_connection_and_switches(connection);
        Ok(())
    }

    /// Removes a block and takes it out of every destination that names it:
    /// one left with no block stays, naming none. A train whose home it is
    /// loses its home.
    fn remove_block(&mut self, block: BlockID) {
        if let Some(train) = self.scratch_layout.train_with_home_in(block) {
            let mut data = self.scratch_layout.trains[&train].clone();
            data.home = None;
            self.set_entry(train, Some(data));
        }
        let naming: Vec<(DestinationID, Destination)> = self
            .scratch_layout
            .destinations
            .iter()
            .filter(|(_, d)| d.names_block(block))
            .map(|(id, d)| (*id, d.without_block(block)))
            .collect();
        for (id, remaining) in naming {
            self.set_entry(id, Some(remaining));
        }
        self.set_entry::<BlockData>(block, None);
    }

    /// Removes a destination and drops it from every schedule.
    fn remove_destination(&mut self, destination: DestinationID) {
        let naming: Vec<(StrategyID, Strategy)> = self
            .scratch_layout
            .strategies
            .iter()
            .filter(|(_, s)| s.names_destination(destination))
            .map(|(id, s)| (*id, s.without_destination(destination)))
            .collect();
        for (id, remaining) in naming {
            self.set_entry(id, Some(remaining));
        }
        self.set_entry::<Destination>(destination, None);
    }

    /// Sets the default strategy. Emits a change only if it differs.
    fn set_default_strategy(&mut self, to: Option<StrategyID>) {
        let from = self.scratch_layout.default_strategy;
        if from != to {
            self.apply_and_record_change(LayoutChange::SetDefaultStrategy { from, to });
        }
    }

    /// Removes a strategy and unassigns it from every train and as the
    /// default.
    fn remove_strategy(&mut self, strategy: StrategyID) {
        let assigned: Vec<_> = self
            .scratch_layout
            .trains
            .iter()
            .filter(|(_, t)| t.strategy == Some(strategy))
            .map(|(id, t)| {
                let mut data = t.clone();
                data.strategy = None;
                (*id, data)
            })
            .collect();
        for (train, data) in assigned {
            self.set_entry(train, Some(data));
        }
        if self.scratch_layout.default_strategy == Some(strategy) {
            self.set_default_strategy(None);
        }
        self.set_entry::<Strategy>(strategy, None);
    }

    /// Removes a hub and unbinds every part bound to it.
    fn remove_hub(&mut self, hub: HubID) {
        let bound_trains: Vec<(_, TrainData)> = self
            .scratch_layout
            .trains
            .iter()
            .filter(|(_, data)| data.hardware.bindings().any(|binding| binding.hub == hub))
            .map(|(id, data)| {
                let mut data = data.clone();
                let hardware = &mut data.hardware;
                let part_bindings = hardware
                    .motors
                    .iter_mut()
                    .map(|motor| &mut motor.binding)
                    .chain([&mut hardware.sensor_binding]);
                for part_binding in part_bindings {
                    part_binding.take_if(|binding| binding.hub == hub);
                }
                (*id, data)
            })
            .collect();
        for (train, data) in bound_trains {
            self.set_entry(train, Some(data));
        }
        let bound_pulse_motors: Vec<(_, PulseMotorData)> = self
            .scratch_layout
            .pulse_motors
            .iter()
            .filter(|(_, data)| data.binding.is_some_and(|binding| binding.hub == hub))
            .map(|(id, data)| {
                let unbound = PulseMotorData {
                    binding: None,
                    ..data.clone()
                };
                (*id, unbound)
            })
            .collect();
        for (pulse_motor, data) in bound_pulse_motors {
            self.set_entry(pulse_motor, Some(data));
        }
        self.set_entry::<HubData>(hub, None);
    }

    /// Removes a pulse motor and empties every slot of a switch entry that
    /// holds it.
    fn remove_pulse_motor(&mut self, pulse_motor: PulseMotorID) {
        let listing: Vec<(SwitchID, SwitchData)> = self
            .scratch_layout
            .switches
            .iter()
            .filter(|(_, data)| data.pulse_motors().any(|held| held == pulse_motor))
            .map(|(id, data)| (*id, data.clone().without_pulse_motor(pulse_motor)))
            .collect();
        for (switch, remaining) in listing {
            self.set_entry(switch, Some(remaining));
        }
        self.set_entry::<PulseMotorData>(pulse_motor, None);
    }

    /// Makes `directions` the prohibited directions of a track. Emits a
    /// change for each direction that differs.
    fn set_prohibited_directions(&mut self, track: TrackID, directions: &[TrackDirection]) {
        for direction in [TrackDirection::First, TrackDirection::Last] {
            let directed_track = DirectedTrackID::new(track, direction);
            let is_prohibited = self
                .scratch_layout
                .prohibited_directions
                .contains(&directed_track);
            match (is_prohibited, directions.contains(&direction)) {
                (false, true) => {
                    self.apply_and_record_change(LayoutChange::ProhibitDirection(directed_track));
                }
                (true, false) => {
                    self.apply_and_record_change(LayoutChange::AllowDirection(directed_track));
                }
                _ => {}
            }
        }
    }

    /// Sets an entry of the collection `E` lives in, or removes it with
    /// `None`. Emits a change only if the entry differs.
    fn set_entry<E: LayoutEntry>(&mut self, id: E::Id, to: Option<E>) {
        let from = E::collection(&self.scratch_layout).get(&id).cloned();
        if from != to {
            self.apply_and_record_change(E::change_for(SetEntry { id, from, to }));
        }
    }

    fn blocks_through_track(&self, track: TrackID) -> Vec<BlockID> {
        self.scratch_layout
            .blocks
            .iter()
            .filter(|(_, data)| data.section.iter().any(|d| d.track == track))
            .map(|(id, _)| *id)
            .collect()
    }

    fn blocks_with_endpoint(&self, track: TrackID) -> Vec<BlockID> {
        self.scratch_layout
            .blocks
            .keys()
            .filter(|id| id.track_a == track || id.track_b == track)
            .copied()
            .collect()
    }
}

fn switch_rejection(switch: SwitchID, error: SwitchError) -> LayoutCommandRejection {
    match error {
        SwitchError::UnknownPulseMotor(pulse_motor) => {
            LayoutCommandRejection::UnknownPulseMotor(pulse_motor)
        }
        SwitchError::PulseMotorInTwoSlots(pulse_motor) => {
            LayoutCommandRejection::PulseMotorInTwoSlots {
                switch,
                pulse_motor,
            }
        }
        SwitchError::NotABranch(connection) => {
            LayoutCommandRejection::NotABranch { switch, connection }
        }
        // The resolver orders the mappings before it checks them, so only
        // two for one branch can be out of order.
        SwitchError::BranchMappedTwice(branch) | SwitchError::BranchMappingsOutOfOrder(branch) => {
            LayoutCommandRejection::BranchMappedTwice { switch, branch }
        }
        SwitchError::BranchMappingNotForEverySlot(branch) => {
            LayoutCommandRejection::BranchMappingNotForEverySlot { switch, branch }
        }
        SwitchError::BranchMappedWithoutSlots(branch) => {
            LayoutCommandRejection::BranchMappedWithoutSlots { switch, branch }
        }
        SwitchError::BranchesMappedAlike(one, other) => {
            LayoutCommandRejection::BranchesMappedAlike {
                switch,
                branches: [one, other],
            }
        }
    }
}

impl From<SectionError> for LayoutCommandRejection {
    fn from(error: SectionError) -> Self {
        match error {
            SectionError::UnknownTrack(track) => LayoutCommandRejection::UnknownTrack(track),
            SectionError::NotAChain => LayoutCommandRejection::InvalidSection,
            SectionError::TooShort => LayoutCommandRejection::SectionTooShort,
            SectionError::CrossesSwitch(switch) => LayoutCommandRejection::SwitchInSection(switch),
            SectionError::Overlaps(block) => LayoutCommandRejection::SectionOverlapsBlock(block),
        }
    }
}

impl From<DestinationError> for LayoutCommandRejection {
    fn from(error: DestinationError) -> Self {
        match error {
            DestinationError::UnknownBlock(block) => LayoutCommandRejection::UnknownBlock(block),
        }
    }
}

impl From<TrainError> for LayoutCommandRejection {
    fn from(error: TrainError) -> Self {
        match error {
            TrainError::UnknownStrategy(id) => LayoutCommandRejection::UnknownStrategy(id),
            TrainError::UnknownBlock(block) => LayoutCommandRejection::UnknownBlock(block),
            TrainError::HomeBlockTaken { block, taken_by } => {
                LayoutCommandRejection::HomeBlockTaken { block, taken_by }
            }
            TrainError::HomeBlockIsPassthroughOnly(home) => {
                LayoutCommandRejection::HomeBlockIsPassthroughOnly(home)
            }
        }
    }
}

impl From<StrategyError> for LayoutCommandRejection {
    fn from(error: StrategyError) -> Self {
        match error {
            StrategyError::UnknownDestination(id) => LayoutCommandRejection::UnknownDestination(id),
        }
    }
}
