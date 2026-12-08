//! Resolving: a pure function from the layout and a command to the command's
//! changes, or the reason it is rejected. Cascades keep the layout valid
//! after each command.

use crate::layout::block::BlockData;
use crate::layout::destination::Destination;
use crate::layout::marker::MarkerData;
use crate::layout::strategy::Strategy;
use crate::layout::switch::SwitchData;
use crate::layout::{
    DestinationError, Entry, Layout, LayoutChange, SectionError, Set, StrategyError, TrainError,
};
use crate::primitives::{BlockID, DestinationID, StrategyID, SwitchID, TrackConnectionID, TrackID};

use super::command::{LayoutCommand, Rejection};

/// Resolves `command` against `layout` without changing it. Undo and redo
/// are the editor's business and are rejected here.
pub fn resolve(layout: &Layout, command: &LayoutCommand) -> Result<Vec<LayoutChange>, Rejection> {
    let mut resolver = Resolver {
        layout: layout.clone(),
        changes: Vec::new(),
    };
    resolver.command(command)?;
    Ok(resolver.changes)
}

/// A scratch layout that the changes resolved so far are applied to, so that
/// later steps see the earlier ones.
struct Resolver {
    layout: Layout,
    changes: Vec<LayoutChange>,
}

impl Resolver {
    fn push(&mut self, change: LayoutChange) {
        self.layout
            .apply(&change)
            .expect("a resolved change fits the layout it was resolved against");
        self.changes.push(change);
    }

    fn command(&mut self, command: &LayoutCommand) -> Result<(), Rejection> {
        match command {
            LayoutCommand::AddTracks(tracks) => self.add_tracks(tracks),
            LayoutCommand::RemoveTracks(tracks) => {
                for track in tracks {
                    self.remove_track(*track)?;
                }
                Ok(())
            }
            LayoutCommand::AddConnection(conn) => self.add_connection(*conn),
            LayoutCommand::RemoveConnection(conn) => self.remove_connection(*conn),
            LayoutCommand::SetMarker { track, marker } => {
                if !self.layout.tracks.contains(track) {
                    return Err(Rejection::UnknownTrack(*track));
                }
                if marker.is_none() {
                    for block in self.blocks_with_endpoint(*track) {
                        self.remove_block(block);
                    }
                }
                self.set(*track, marker.clone());
                Ok(())
            }
            LayoutCommand::AddBlock(data) => {
                let data = data.clone().normalized();
                let id = self.layout.check_section(&data.section)?;
                if self.layout.blocks.contains_key(&id) {
                    return Err(Rejection::DuplicateBlock(id));
                }
                self.layout.check_block_section(&data.section, None)?;
                for endpoint in [id.track_a, id.track_b] {
                    if !self.layout.markers.contains_key(&endpoint) {
                        self.set(endpoint, Some(MarkerData::default()));
                    }
                }
                self.set(id, Some(data));
                Ok(())
            }
            LayoutCommand::SetBlock { block, data } => {
                if !self.layout.blocks.contains_key(block) {
                    return Err(Rejection::UnknownBlock(*block));
                }
                let data = data.clone().normalized();
                let id = self
                    .layout
                    .check_block_section(&data.section, Some(*block))?;
                if id != *block {
                    return Err(Rejection::SectionChangesEndpoints {
                        block: *block,
                        first: data.section[0],
                        last: data.section[data.section.len() - 1],
                    });
                }
                self.set(*block, Some(data));
                Ok(())
            }
            LayoutCommand::RemoveBlock(block) => {
                if !self.layout.blocks.contains_key(block) {
                    return Err(Rejection::UnknownBlock(*block));
                }
                self.remove_block(*block);
                Ok(())
            }
            LayoutCommand::SetTrain { train, data } => {
                if let Some(data) = data {
                    self.layout.check_train(*train, data)?;
                }
                self.set(*train, data.clone());
                Ok(())
            }
            LayoutCommand::SetDestination { destination, data } => {
                match data {
                    Some(data) => {
                        self.layout.check_destination(data)?;
                        self.set(*destination, Some(data.clone()));
                    }
                    None => {
                        if !self.layout.destinations.contains_key(destination) {
                            return Err(Rejection::UnknownDestination(*destination));
                        }
                        self.remove_destination(*destination);
                    }
                }
                Ok(())
            }
            LayoutCommand::SetStrategy { strategy, data } => {
                match data {
                    Some(data) => {
                        self.layout.check_strategy(data)?;
                        self.set(*strategy, Some(data.clone()));
                    }
                    None => {
                        if !self.layout.strategies.contains_key(strategy) {
                            return Err(Rejection::UnknownStrategy(*strategy));
                        }
                        self.remove_strategy(*strategy);
                    }
                }
                Ok(())
            }
            LayoutCommand::Batch(commands) => {
                for command in commands {
                    if matches!(command, LayoutCommand::Undo | LayoutCommand::Redo) {
                        return Err(Rejection::HistoryInBatch);
                    }
                    self.command(command)?;
                }
                Ok(())
            }
            LayoutCommand::Undo => Err(Rejection::NothingToUndo),
            LayoutCommand::Redo => Err(Rejection::NothingToRedo),
        }
    }

    fn add_tracks(&mut self, tracks: &[TrackID]) -> Result<(), Rejection> {
        // Validate the whole run before emitting anything, so a rejected run
        // leaves no half-added tracks in the scratch layout.
        let mut connections = Vec::new();
        for pair in tracks.windows(2) {
            let conn = pair[0]
                .get_connection_to(pair[1])
                .ok_or(Rejection::NotAdjacent {
                    from: pair[0],
                    to: pair[1],
                })?;
            connections.push(conn);
        }
        for track in tracks {
            if !self.layout.tracks.contains(track) {
                self.push(LayoutChange::AddTrack(*track));
            }
        }
        // A run lays what it can: a connection that would make a switch
        // inside a block's section is left out, and the rest of the run
        // stands.
        for conn in connections {
            if self.switch_in_block(conn).is_none() {
                self.connect(conn);
            }
        }
        Ok(())
    }

    /// The switch a connection the layout does not have would make between
    /// two tracks of a block's section, with that block: a track end the
    /// connection would give a second branch, where a block's section
    /// crosses the first.
    fn switch_in_block(&self, conn: TrackConnectionID) -> Option<(SwitchID, BlockID)> {
        if self.layout.connections.contains(&conn) {
            return None;
        }
        [conn.track_a, conn.track_b].into_iter().find_map(|end| {
            let branches = self.layout.branches(SwitchID(end));
            let crossed = branches
                .into_iter()
                .find_map(|branch| self.layout.blocks_crossing(branch).first().copied());
            crossed.map(|block| (SwitchID(end), block))
        })
    }

    /// Adds a connection the layout does not have. A track end that has
    /// several connections with it becomes a switch.
    fn connect(&mut self, conn: TrackConnectionID) {
        if self.layout.connections.contains(&conn) {
            return;
        }
        self.push(LayoutChange::AddConnection(conn));
        for end in [conn.track_a, conn.track_b] {
            if self.layout.branches(SwitchID(end)).len() > 1 {
                self.set(SwitchID(end), Some(SwitchData::default()));
            }
        }
    }

    /// Removes a connection. A switch left with a single connection goes
    /// first.
    fn disconnect(&mut self, conn: TrackConnectionID) {
        for end in [conn.track_a, conn.track_b] {
            if self.layout.branches(SwitchID(end)).len() <= 2 {
                self.set::<SwitchData>(SwitchID(end), None);
            }
        }
        self.push(LayoutChange::RemoveConnection(conn));
    }

    fn remove_track(&mut self, track: TrackID) -> Result<(), Rejection> {
        if !self.layout.tracks.contains(&track) {
            return Err(Rejection::UnknownTrack(track));
        }
        for block in self.blocks_through(track) {
            self.remove_block(block);
        }
        if self.layout.markers.contains_key(&track) {
            self.set::<MarkerData>(track, None);
        }
        let connections: Vec<TrackConnectionID> = self
            .layout
            .connections
            .iter()
            .filter(|conn| conn.other(track).is_some())
            .copied()
            .collect();
        for conn in connections {
            self.disconnect(conn);
        }
        self.push(LayoutChange::RemoveTrack(track));
        Ok(())
    }

    fn add_connection(&mut self, conn: TrackConnectionID) -> Result<(), Rejection> {
        // Whichever way round the command names its two track ends.
        let conn = TrackConnectionID::new(conn.track_a, conn.track_b);
        for directed in [conn.track_a, conn.track_b] {
            if !self.layout.tracks.contains(&directed.track) {
                return Err(Rejection::UnknownTrack(directed.track));
            }
        }
        if let Some((switch, block)) = self.switch_in_block(conn) {
            return Err(Rejection::SwitchInBlock { switch, block });
        }
        self.connect(conn);
        Ok(())
    }

    fn remove_connection(&mut self, conn: TrackConnectionID) -> Result<(), Rejection> {
        let conn = TrackConnectionID::new(conn.track_a, conn.track_b);
        if !self.layout.connections.contains(&conn) {
            return Err(Rejection::UnknownConnection(conn));
        }
        for block in self.layout.blocks_crossing(conn) {
            self.remove_block(block);
        }
        self.disconnect(conn);
        Ok(())
    }

    /// Removes a block and takes it out of every destination that names it;
    /// a destination left with no block goes, and with it its schedule
    /// entries. A train whose home it is loses its home.
    fn remove_block(&mut self, block: BlockID) {
        if let Some(train) = self.layout.home_of(block) {
            let mut data = self.layout.trains[&train].clone();
            data.home = None;
            self.set(train, Some(data));
        }
        let naming: Vec<(DestinationID, Destination)> = self
            .layout
            .destinations
            .iter()
            .filter(|(_, d)| d.names_block(block))
            .map(|(id, d)| (*id, d.without_block(block)))
            .collect();
        for (id, remaining) in naming {
            if remaining.blocks.is_empty() {
                self.remove_destination(id);
            } else {
                self.set(id, Some(remaining));
            }
        }
        self.set::<BlockData>(block, None);
    }

    /// Removes a destination and drops it from every schedule.
    fn remove_destination(&mut self, destination: DestinationID) {
        let naming: Vec<(StrategyID, Strategy)> = self
            .layout
            .strategies
            .iter()
            .filter(|(_, s)| s.names_destination(destination))
            .map(|(id, s)| (*id, s.without_destination(destination)))
            .collect();
        for (id, remaining) in naming {
            self.set(id, Some(remaining));
        }
        self.set::<Destination>(destination, None);
    }

    /// Removes a strategy and unassigns it from every train.
    fn remove_strategy(&mut self, strategy: StrategyID) {
        let assigned: Vec<_> = self
            .layout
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
            self.set(train, Some(data));
        }
        self.set::<Strategy>(strategy, None);
    }

    /// Sets an entry of the collection `E` lives in, or removes it with
    /// `None`. Emits a change only if the entry differs.
    fn set<E: Entry>(&mut self, id: E::Id, to: Option<E>) {
        let from = E::map(&self.layout).get(&id).cloned();
        if from != to {
            self.push(E::change(Set { id, from, to }));
        }
    }

    fn blocks_through(&self, track: TrackID) -> Vec<BlockID> {
        self.layout
            .blocks
            .iter()
            .filter(|(_, data)| data.section.iter().any(|d| d.track == track))
            .map(|(id, _)| *id)
            .collect()
    }

    fn blocks_with_endpoint(&self, track: TrackID) -> Vec<BlockID> {
        self.layout
            .blocks
            .keys()
            .filter(|id| id.track_a == track || id.track_b == track)
            .copied()
            .collect()
    }
}

impl From<SectionError> for Rejection {
    fn from(error: SectionError) -> Self {
        match error {
            SectionError::UnknownTrack(track) => Rejection::UnknownTrack(track),
            SectionError::NotAChain => Rejection::InvalidSection,
            SectionError::TooShort => Rejection::SectionTooShort,
            SectionError::CrossesSwitch(switch) => Rejection::SwitchInSection(switch),
            SectionError::Overlaps(block) => Rejection::BlockOverlap(block),
        }
    }
}

impl From<DestinationError> for Rejection {
    fn from(error: DestinationError) -> Self {
        match error {
            DestinationError::Empty => Rejection::EmptyDestination,
            DestinationError::UnknownBlock(block) => Rejection::UnknownBlock(block),
        }
    }
}

impl From<TrainError> for Rejection {
    fn from(error: TrainError) -> Self {
        match error {
            TrainError::UnknownStrategy(id) => Rejection::UnknownStrategy(id),
            TrainError::UnknownBlock(block) => Rejection::UnknownBlock(block),
            TrainError::HomeTaken { block, by } => Rejection::HomeTaken { block, by },
        }
    }
}

impl From<StrategyError> for Rejection {
    fn from(error: StrategyError) -> Self {
        match error {
            StrategyError::UnknownDestination(id) => Rejection::UnknownDestination(id),
        }
    }
}
