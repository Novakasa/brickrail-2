//! Resolving: a pure function from the layout and a command to the command's
//! changes, or the reason it is rejected. Cascades keep the layout valid
//! after each command.

use crate::layout::destination::Destination;
use crate::layout::marker::MarkerData;
use crate::layout::strategy::Strategy;
use crate::layout::train::TrainData;
use crate::layout::{DestinationError, Layout, LayoutChange, SectionError, StrategyError};
use crate::primitives::{BlockID, DestinationID, StrategyID, TrackConnectionID, TrackID, TrainID};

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
                self.set_marker(*track, marker.clone());
                Ok(())
            }
            LayoutCommand::AddBlock(data) => {
                let id = self.layout.check_section(&data.section)?;
                if self.layout.blocks.contains_key(&id) {
                    return Err(Rejection::DuplicateBlock(id));
                }
                for endpoint in [id.track_a, id.track_b] {
                    if !self.layout.markers.contains_key(&endpoint) {
                        self.set_marker(endpoint, Some(MarkerData::default()));
                    }
                }
                self.push(LayoutChange::SetBlock {
                    block: id,
                    from: None,
                    to: Some(data.clone()),
                });
                Ok(())
            }
            LayoutCommand::SetBlock { block, data } => {
                let Some(from) = self.layout.blocks.get(block).cloned() else {
                    return Err(Rejection::UnknownBlock(*block));
                };
                let id = self.layout.check_section(&data.section)?;
                if id != *block {
                    return Err(Rejection::SectionChangesEndpoints {
                        block: *block,
                        first: data.section[0],
                        last: data.section[data.section.len() - 1],
                    });
                }
                if from != *data {
                    self.push(LayoutChange::SetBlock {
                        block: *block,
                        from: Some(from),
                        to: Some(data.clone()),
                    });
                }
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
                if let Some(strategy) = data.as_ref().and_then(|d| d.strategy)
                    && !self.layout.strategies.contains_key(&strategy)
                {
                    return Err(Rejection::UnknownStrategy(strategy));
                }
                self.set_train(*train, data.clone());
                Ok(())
            }
            LayoutCommand::SetDestination { destination, data } => {
                match data {
                    Some(data) => {
                        self.layout.check_destination(data)?;
                        self.set_destination(*destination, Some(data.clone()));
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
                        self.set_strategy(*strategy, Some(data.clone()));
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
        for conn in connections {
            if !self.layout.connections.contains(&conn) {
                self.push(LayoutChange::AddConnection(conn));
            }
        }
        Ok(())
    }

    fn remove_track(&mut self, track: TrackID) -> Result<(), Rejection> {
        if !self.layout.tracks.contains(&track) {
            return Err(Rejection::UnknownTrack(track));
        }
        for block in self.blocks_through(track) {
            self.remove_block(block);
        }
        if self.layout.markers.contains_key(&track) {
            self.set_marker(track, None);
        }
        let connections: Vec<TrackConnectionID> = self
            .layout
            .connections
            .iter()
            .filter(|conn| conn.other(track).is_some())
            .copied()
            .collect();
        for conn in connections {
            self.push(LayoutChange::RemoveConnection(conn));
        }
        self.push(LayoutChange::RemoveTrack(track));
        Ok(())
    }

    fn add_connection(&mut self, conn: TrackConnectionID) -> Result<(), Rejection> {
        for directed in [conn.track_a, conn.track_b] {
            if !self.layout.tracks.contains(&directed.track) {
                return Err(Rejection::UnknownTrack(directed.track));
            }
        }
        if !self.layout.connections.contains(&conn) {
            self.push(LayoutChange::AddConnection(conn));
        }
        Ok(())
    }

    fn remove_connection(&mut self, conn: TrackConnectionID) -> Result<(), Rejection> {
        if !self.layout.connections.contains(&conn) {
            return Err(Rejection::UnknownConnection(conn));
        }
        let crossing: Vec<BlockID> = self
            .layout
            .blocks
            .iter()
            .filter(|(_, data)| {
                data.section
                    .windows(2)
                    .any(|pair| TrackConnectionID::new(pair[0], pair[1].opposite()) == conn)
            })
            .map(|(id, _)| *id)
            .collect();
        for block in crossing {
            self.remove_block(block);
        }
        self.push(LayoutChange::RemoveConnection(conn));
        Ok(())
    }

    /// Removes a block and takes it out of every destination that names it;
    /// a destination left with no block goes, and with it its schedule
    /// entries.
    fn remove_block(&mut self, block: BlockID) {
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
                self.set_destination(id, Some(remaining));
            }
        }
        let from = self.layout.blocks.get(&block).cloned();
        self.push(LayoutChange::SetBlock {
            block,
            from,
            to: None,
        });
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
            self.set_strategy(id, Some(remaining));
        }
        self.set_destination(destination, None);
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
            self.set_train(train, Some(data));
        }
        self.set_strategy(strategy, None);
    }

    fn set_train(&mut self, train: TrainID, to: Option<TrainData>) {
        let from = self.layout.trains.get(&train).cloned();
        if from != to {
            self.push(LayoutChange::SetTrain { train, from, to });
        }
    }

    fn set_destination(&mut self, destination: DestinationID, to: Option<Destination>) {
        let from = self.layout.destinations.get(&destination).cloned();
        if from != to {
            self.push(LayoutChange::SetDestination {
                destination,
                from,
                to,
            });
        }
    }

    fn set_strategy(&mut self, strategy: StrategyID, to: Option<Strategy>) {
        let from = self.layout.strategies.get(&strategy).cloned();
        if from != to {
            self.push(LayoutChange::SetStrategy { strategy, from, to });
        }
    }

    fn set_marker(&mut self, track: TrackID, to: Option<MarkerData>) {
        let from = self.layout.markers.get(&track).cloned();
        if from != to {
            self.push(LayoutChange::SetMarker { track, from, to });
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

impl From<StrategyError> for Rejection {
    fn from(error: StrategyError) -> Self {
        match error {
            StrategyError::UnknownDestination(id) => Rejection::UnknownDestination(id),
        }
    }
}
