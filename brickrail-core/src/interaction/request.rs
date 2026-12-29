//! The requests: plain values that name what is asked and so what an answer
//! does. See "Actions" in `docs/design/interaction.md`.

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::editing::LayoutCommand;
use crate::geometry::track_centre;
use crate::interaction::step::{InteractionEffect, InteractionStep, SelectionAfterCommand};
use crate::interaction::world::{ClientWorld, InteractionEnvironment, fresh};
use crate::interaction::{Handle, HandleKind, SubjectKind};
use crate::layout::Layout;
use crate::layout::destination::Destination;
use crate::layout::strategy::{Strategy, StrategyPolicy};
use crate::layout::train::TrainData;
use crate::primitives::{
    BlockDirection, BlockID, DestinationID, DirectedBlockID, DirectedTrackID, Facing,
    LogicalBlockID, StrategyID, TrackConnectionID, TrackID, TrainID,
};
use crate::session::SessionMode;
use crate::simulation::ControlCommand;

/// An action asking for one more choice on the canvas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Request {
    Pick(Pick),
    Place(Place),
}

/// The two handles of a train.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrainHandle {
    Symbol,
    HomeRing,
}

/// A request for a handle: what is asked, which says what a chosen handle
/// gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Pick {
    /// Where a train stands, in edit mode: a change to what is recorded of
    /// the table, not to the layout.
    Relocate { train: TrainID },
    /// Where a train moved by hand stands, while control runs.
    Put { train: TrainID },
    /// Where a train drives to: a block, reached any way round, or one of a
    /// block's endpoint markers, for it to stand facing forward with its
    /// sensor past that marker.
    Send { train: TrainID },
    /// Where a train's home becomes: one of a block's endpoint markers.
    Home { train: TrainID },
    /// The open end another leads on to.
    Portal { from: DirectedTrackID },
    /// A block a destination is to name as well.
    DestinationBlock { destination: DestinationID },
    /// A block a strategy is to send trains to: it stands for the
    /// destination that names just it, which is made first where the layout
    /// has none.
    StrategyStop { strategy: StrategyID },
}

/// An end of a block: marker A is on the first track of its section and
/// marker B on the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    A,
    B,
}

/// The heading toward an end of a block: the way a train travels that stands
/// facing forward with its sensor past the endpoint marker there.
pub(crate) fn heading_toward(end: End) -> BlockDirection {
    match end {
        End::A => BlockDirection::Against,
        End::B => BlockDirection::Aligned,
    }
}

/// The block a marker is an endpoint marker of, and which end it is at.
pub(crate) fn end_of(layout: &Layout, marker: TrackID) -> Option<(BlockID, End)> {
    layout.blocks.iter().find_map(|(&id, data)| {
        let at = |end: Option<&DirectedTrackID>| end.is_some_and(|end| end.track == marker);
        if at(data.section.first()) {
            Some((id, End::A))
        } else if at(data.section.last()) {
            Some((id, End::B))
        } else {
            None
        }
    })
}

/// Where a train is put by the handle it is relocated to: at one of a
/// block's endpoint markers, facing forward with its sensor past that
/// marker. A block alone does not say which way round.
pub(crate) fn put_at(layout: &Layout, handle: Handle) -> Option<LogicalBlockID> {
    let Handle::Marker(marker) = handle else {
        return None;
    };
    let (block, end) = end_of(layout, marker)?;
    Some(LogicalBlockID {
        block,
        direction: heading_toward(end),
        facing: Facing::Forward,
    })
}

/// A block a train is to stand in, as a handle stands for it: the block's
/// handle for the block any way round, an endpoint marker for the block with
/// the heading toward that end.
fn block_of(layout: &Layout, handle: Handle) -> Option<(BlockID, Option<BlockDirection>)> {
    match handle {
        Handle::Block(block) => Some((block, None)),
        Handle::Marker(marker) => {
            let (block, end) = end_of(layout, marker)?;
            Some((block, Some(heading_toward(end))))
        }
        _ => None,
    }
}

/// A strategy sending trains to other destinations.
fn with_destinations(strategy: &Strategy, destinations: Vec<DestinationID>) -> Strategy {
    let policy = match &strategy.policy {
        StrategyPolicy::Schedule { dwell, .. } => StrategyPolicy::Schedule {
            destinations,
            dwell: *dwell,
        },
        StrategyPolicy::Random { dwell, seed, .. } => StrategyPolicy::Random {
            destinations,
            dwell: *dwell,
            seed: *seed,
        },
    };
    Strategy {
        name: strategy.name.clone(),
        policy,
    }
}

impl Pick {
    /// The kinds of canvas handle it takes.
    pub fn kinds(&self) -> &'static [HandleKind] {
        match self {
            Pick::Relocate { .. } | Pick::Put { .. } | Pick::Home { .. } => &[HandleKind::Marker],
            Pick::Portal { .. } => &[HandleKind::OpenEnd],
            Pick::Send { .. } | Pick::DestinationBlock { .. } | Pick::StrategyStop { .. } => {
                &[HandleKind::Block, HandleKind::Marker]
            }
        }
    }

    /// The train the choice moves, and the handle it is moved by: its home
    /// ring for its home, its symbol for the train itself.
    pub fn carries(&self) -> Option<(TrainID, TrainHandle)> {
        match *self {
            Pick::Relocate { train } | Pick::Put { train } | Pick::Send { train } => {
                Some((train, TrainHandle::Symbol))
            }
            Pick::Home { train } => Some((train, TrainHandle::HomeRing)),
            _ => None,
        }
    }

    /// What choosing a handle gives, or `None` for a handle that is no
    /// answer.
    pub fn next(
        &self,
        environment: &InteractionEnvironment,
        handle: Handle,
    ) -> Option<InteractionStep> {
        let world = &environment.world;
        let layout = world.layout;
        match *self {
            Pick::Relocate { train } | Pick::Put { train } => {
                let block = put_at(layout, handle)?;
                // Where it stands already is nowhere to put it.
                if world
                    .control_state
                    .train_states
                    .get(&train)?
                    .position_block()
                    == block
                {
                    return None;
                }
                Some(InteractionStep::Do(if matches!(self, Pick::Put { .. }) {
                    InteractionEffect::SendControlCommand(ControlCommand::RelocateTrain {
                        train,
                        block,
                    })
                } else {
                    InteractionEffect::RelocateTrain { train, block }
                }))
            }
            Pick::Send { train } => {
                let destination = match handle {
                    Handle::Block(block) => Destination::for_block(block),
                    Handle::Marker(marker) => {
                        let (block, end) = end_of(layout, marker)?;
                        Destination::for_headed_block(DirectedBlockID {
                            block,
                            direction: heading_toward(end),
                        })
                    }
                    _ => return None,
                };
                // Where a standing train is already is nowhere to send it.
                let state = world.control_state.train_states.get(&train)?;
                if state.is_standing() && destination.is_satisfied_in(state.position_block()) {
                    return None;
                }
                Some(InteractionStep::Do(InteractionEffect::SendControlCommand(
                    ControlCommand::SetDestination { train, destination },
                )))
            }
            Pick::Home { train } => {
                let Handle::Marker(marker) = handle else {
                    return None;
                };
                let (block, end) = end_of(layout, marker)?;
                let home = DirectedBlockID {
                    block,
                    direction: heading_toward(end),
                };
                let data = layout.trains.get(&train)?;
                // The home it has is nowhere to move it.
                if data.home == Some(home) {
                    return None;
                }
                let data = TrainData {
                    home: Some(home),
                    ..data.clone()
                };
                Some(InteractionStep::command(
                    LayoutCommand::SetTrain {
                        train,
                        data: Some(data),
                    },
                    None,
                ))
            }
            Pick::Portal { from } => {
                let Handle::OpenEnd(to) = handle else {
                    return None;
                };
                (to.track != from.track).then(|| {
                    InteractionStep::command(
                        LayoutCommand::AddConnection(TrackConnectionID::new(from, to)),
                        Some(SelectionAfterCommand::FirstCreatedOfKind(
                            SubjectKind::Connection,
                        )),
                    )
                })
            }
            Pick::DestinationBlock { destination } => {
                let (block, heading) = block_of(layout, handle)?;
                let data = layout.destinations.get(&destination)?;
                if data.blocks.get(&block) == Some(&heading) {
                    return None;
                }
                let mut data = data.clone();
                data.blocks.insert(block, heading);
                Some(InteractionStep::command(
                    LayoutCommand::SetDestination {
                        destination,
                        data: Some(data),
                    },
                    None,
                ))
            }
            Pick::StrategyStop { strategy } => {
                let (block, heading) = block_of(layout, handle)?;
                let data = layout.strategies.get(&strategy)?;
                let stops = data.destinations();
                // A schedule may stop at a destination again; a set holds
                // it once.
                let scheduled = matches!(data.policy, StrategyPolicy::Schedule { .. });
                let with = |stop: DestinationID| LayoutCommand::SetStrategy {
                    strategy,
                    data: Some(with_destinations(
                        data,
                        stops.iter().copied().chain([stop]).collect(),
                    )),
                };
                let known = layout.destinations.iter().find(|(_, one)| {
                    one.blocks.len() == 1 && one.blocks.get(&block) == Some(&heading)
                });
                if let Some((&known, _)) = known {
                    return (scheduled || !stops.contains(&known))
                        .then(|| InteractionStep::command(with(known), None));
                }
                let made = DestinationID(fresh(layout.destinations.keys().map(|id| &id.0)));
                Some(InteractionStep::command(
                    LayoutCommand::Batch(vec![
                        LayoutCommand::SetDestination {
                            destination: made,
                            data: Some(environment.destination_of_block(block, heading)),
                        },
                        with(made),
                    ]),
                    None,
                ))
            }
        }
    }
}

/// A request for a place: how many cells east and north of where it is the
/// pointer carries what is moved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Place {
    /// Tracks carried to another place. `whole` says that they are those of
    /// whole blocks the selection covered, and no track of it.
    MoveTracks { tracks: Vec<TrackID>, whole: bool },
}

impl Place {
    /// Where what is moved can be held: the pointer takes it by the nearest
    /// of these, so it comes to the pointer from however far off.
    pub fn holds(&self) -> Vec<Vec2> {
        let Place::MoveTracks { tracks, .. } = self;
        tracks.iter().map(|&track| track_centre(track)).collect()
    }

    /// What dropping it so many cells on gives.
    pub fn next(&self, dx: i32, dy: i32) -> InteractionStep {
        let Place::MoveTracks { tracks, whole } = self;
        InteractionStep::command(
            LayoutCommand::MoveTracks {
                tracks: tracks.clone(),
                dx,
                dy,
            },
            Some(SelectionAfterCommand::MovedTracks { whole: *whole }),
        )
    }
}

/// What a tap on a train's home ring does: the train goes home, to stand as
/// it does there, facing forward. While control runs it drives there; in
/// edit mode what is recorded of where it stands is set there at once.
/// Nothing where the train stands there already.
pub(crate) fn go_home(world: &ClientWorld, train: TrainID) -> Option<InteractionEffect> {
    let state = world.control_state.train_states.get(&train)?;
    let home = world.layout.trains.get(&train)?.home?;
    let there = state.position_block() == home.forward();
    if world.mode == SessionMode::Connecting {
        return None;
    }
    if !world.control_runs() {
        return (!there).then_some(InteractionEffect::RelocateTrain {
            train,
            block: home.forward(),
        });
    }
    (!there || !state.is_standing()).then(|| {
        InteractionEffect::SendControlCommand(ControlCommand::SetDestination {
            train,
            destination: Destination::for_headed_block(home),
        })
    })
}

/// What dragging a train asks for, by the handle it is dragged by. The home
/// ring asks where the train's home becomes. The symbol asks where the train
/// drives to while control runs, and where it stands in edit mode.
pub(crate) fn train_drag(world: &ClientWorld, train: TrainID, by: TrainHandle) -> Option<Pick> {
    match by {
        TrainHandle::HomeRing => world
            .layout
            .trains
            .contains_key(&train)
            .then_some(Pick::Home { train }),
        TrainHandle::Symbol => world
            .control_state
            .train_states
            .contains_key(&train)
            .then_some(())
            .and(match world.mode {
                SessionMode::Control { .. } => Some(Pick::Send { train }),
                SessionMode::Edit => Some(Pick::Relocate { train }),
                SessionMode::Connecting => None,
            }),
    }
}
