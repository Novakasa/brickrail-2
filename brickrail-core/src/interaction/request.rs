//! What the interaction is given to decide from, what it gives to be carried
//! out, and the requests: plain values that name what is asked and so what an
//! answer does. See "Actions" in `docs/design/interaction.md`.

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::editing::{self, LayoutCommand};
use crate::geometry::{Compass, track_centre};
use crate::interaction::{Handle, HandleKind, Selection, Subject, SubjectKind};
use crate::layout::destination::Destination;
use crate::layout::strategy::{Policy, Strategy};
use crate::layout::train::TrainData;
use crate::layout::{Layout, LayoutChange};
use crate::primitives::{
    BlockDirection, BlockID, DestinationID, DirectedBlockID, DirectedTrackID, Facing,
    LogicalBlockID, StrategyID, TrackConnectionID, TrackID, TrainID,
};
use crate::simulation::{ControlCommand, SimulationState};

/// What the host says of the editor's history, which a mirror lacks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub can_undo: bool,
    pub can_redo: bool,
    /// Whether the layout differs from its saved copy.
    pub dirty: bool,
}

/// The words that become the user's data: the name a new subject is given.
/// The UI has them, as it has every text.
pub trait Words {
    /// The `n`th numbered name of a named kind.
    fn new_name(&self, kind: SubjectKind, n: usize) -> String;
    /// The name of a destination that is a block reached with the heading
    /// that points `toward`.
    fn headed(&self, block: &str, toward: Compass) -> String;
    /// The `n`th of several that would have the same name.
    fn again(&self, name: &str, n: usize) -> String;
}

/// The layout and control state as the client has them: what the interaction
/// shows is derived from these and its own state.
#[derive(Clone, Copy)]
pub struct World<'a> {
    pub layout: &'a Layout,
    /// Control state: that of control mode, or the resting one of edit mode.
    pub state: &'a SimulationState,
    /// Whether control runs.
    pub control: bool,
}

/// What an input is decided from besides the interaction's own state: the
/// world, and what only deciding needs of the host and the UI.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub world: World<'a>,
    pub history: History,
    pub words: &'a dyn Words,
}

/// Why a layout command is not to be had as things stand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    Rejected(editing::Rejection),
    /// It changes the track itself, which no simulation takes while control
    /// runs.
    ControlRuns,
}

/// What a command resolves to as a layout stands, refused as the host would
/// refuse it: `control` says whether control runs.
pub fn resolve(
    layout: &Layout,
    control: bool,
    command: &LayoutCommand,
) -> Result<Vec<LayoutChange>, Refusal> {
    let changes = editing::resolve(layout, command).map_err(Refusal::Rejected)?;
    if control && changes.iter().any(LayoutChange::is_structural) {
        return Err(Refusal::ControlRuns);
    }
    Ok(changes)
}

impl World<'_> {
    pub fn resolve(&self, command: &LayoutCommand) -> Result<Vec<LayoutChange>, Refusal> {
        resolve(self.layout, self.control, command)
    }

    pub fn refusal(&self, command: &LayoutCommand) -> Option<Refusal> {
        self.resolve(command).err()
    }
}

impl Given<'_> {
    /// The name a new subject of a named kind is given: the numbered one
    /// with the first number none of the kind has yet.
    pub(crate) fn new_name(&self, kind: SubjectKind) -> String {
        let layout = self.world.layout;
        let taken: BTreeSet<&str> = match kind {
            SubjectKind::Block => layout.blocks.values().map(|one| &*one.name).collect(),
            SubjectKind::Train => layout.trains.values().map(|one| &*one.name).collect(),
            SubjectKind::Destination => {
                layout.destinations.values().map(|one| &*one.name).collect()
            }
            SubjectKind::Strategy => layout.strategies.values().map(|one| &*one.name).collect(),
            _ => return String::new(),
        };
        (1..)
            .map(|n| self.words.new_name(kind, n))
            .find(|name| !taken.contains(&**name))
            .expect("some number is free")
    }

    /// A new destination that names one block, reached with a heading or any
    /// way round. Its name says which block, and which heading where it has
    /// one: the user's to change from then on.
    pub(crate) fn destination_of_block(
        &self,
        block: BlockID,
        heading: Option<BlockDirection>,
    ) -> Destination {
        let of = self
            .world
            .layout
            .blocks
            .get(&block)
            .map(|data| data.name.clone())
            .unwrap_or_default();
        let toward = heading
            .zip(self.world.layout.headings(block))
            .map(|(heading, headings)| match heading {
                BlockDirection::Aligned => headings.aligned,
                BlockDirection::Against => headings.against,
            });
        let base = toward.map_or(of.clone(), |toward| self.words.headed(&of, toward));
        let taken: BTreeSet<&str> = self
            .world
            .layout
            .destinations
            .values()
            .map(|one| &*one.name)
            .collect();
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| self.words.again(&base, n)))
            .find(|name| !taken.contains(&**name))
            .expect("some number is free");
        Destination {
            name,
            blocks: BTreeMap::from([(block, heading)]),
        }
    }
}

/// An id one more than the greatest of `taken`.
pub(crate) fn fresh<'a>(taken: impl Iterator<Item = &'a u32>) -> u32 {
    taken.max().map_or(0, |greatest| greatest + 1)
}

/// What the host's layout store is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Store {
    Save,
    Revert,
}

/// Something for the UI to carry out: the interaction changes nothing but
/// itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    /// Send a layout command. Once it is applied the UI hands back what it
    /// created together with `then`, if there is one.
    Layout {
        command: LayoutCommand,
        then: Option<Then>,
    },
    Control(ControlCommand),
    /// Record that a train stands in a block, in edit mode.
    Relocate {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// Begin control mode, or end it.
    Mode {
        control: bool,
    },
    Store(Store),
}

/// What is selected once a layout command is applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Then {
    Select(Selection),
    /// The first subject of a kind the command created.
    Created(SubjectKind),
    /// What was moved, where it now is: the one block if a whole block was
    /// moved, and the tracks otherwise.
    Moved {
        whole: bool,
    },
}

impl Then {
    pub fn selection(&self, created: &[Subject]) -> Option<Selection> {
        match self {
            Then::Select(selection) => Some(selection.clone()),
            Then::Created(kind) => created
                .iter()
                .find(|subject| subject.kind() == *kind)
                .map(|&subject| Selection::Subject(subject)),
            Then::Moved { whole } => {
                let mut blocks = created
                    .iter()
                    .filter(|subject| subject.kind() == SubjectKind::Block);
                if let (true, Some(&block), None) = (*whole, blocks.next(), blocks.next()) {
                    return Some(Selection::Subject(block));
                }
                let tracks = created.iter().filter_map(|subject| match subject {
                    Subject::Track(track) => Some(*track),
                    _ => None,
                });
                Some(Selection::Tracks(tracks.collect()))
            }
        }
    }
}

/// What an action gives, or an answer to a request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    Do(Effect),
    Select(Option<Selection>),
    Ask(Request),
}

impl Step {
    pub(crate) fn command(command: LayoutCommand, then: Option<Then>) -> Step {
        Step::Do(Effect::Layout { command, then })
    }

    /// The layout command it sends, if it sends one.
    pub fn layout_command(&self) -> Option<&LayoutCommand> {
        match self {
            Step::Do(Effect::Layout { command, .. }) => Some(command),
            _ => None,
        }
    }
}

/// An action asking for one more choice on the canvas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The block a new destination begins with.
    NewDestination,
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
        Policy::Schedule { dwell, .. } => Policy::Schedule {
            destinations,
            dwell: *dwell,
        },
        Policy::Random { dwell, seed, .. } => Policy::Random {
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
            Pick::Send { .. }
            | Pick::NewDestination
            | Pick::DestinationBlock { .. }
            | Pick::StrategyStop { .. } => &[HandleKind::Block, HandleKind::Marker],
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
    pub fn next(&self, given: &Given, handle: Handle) -> Option<Step> {
        let world = &given.world;
        let layout = world.layout;
        match *self {
            Pick::Relocate { train } | Pick::Put { train } => {
                let block = put_at(layout, handle)?;
                // Where it stands already is nowhere to put it.
                if world.state.trains.get(&train)?.position() == block {
                    return None;
                }
                Some(Step::Do(if matches!(self, Pick::Put { .. }) {
                    Effect::Control(ControlCommand::RelocateTrain { train, block })
                } else {
                    Effect::Relocate { train, block }
                }))
            }
            Pick::Send { train } => {
                let destination = match handle {
                    Handle::Block(block) => Destination::block(block),
                    Handle::Marker(marker) => {
                        let (block, end) = end_of(layout, marker)?;
                        Destination::headed(DirectedBlockID {
                            block,
                            direction: heading_toward(end),
                        })
                    }
                    _ => return None,
                };
                // Where a standing train is already is nowhere to send it.
                let state = world.state.trains.get(&train)?;
                if state.is_standing() && destination.matches(state.position()) {
                    return None;
                }
                Some(Step::Do(Effect::Control(ControlCommand::SetDestination {
                    train,
                    destination,
                })))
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
                Some(Step::command(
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
                    Step::command(
                        LayoutCommand::AddConnection(TrackConnectionID::new(from, to)),
                        Some(Then::Created(SubjectKind::Connection)),
                    )
                })
            }
            Pick::NewDestination => {
                let (block, heading) = block_of(layout, handle)?;
                let destination = DestinationID(fresh(layout.destinations.keys().map(|id| &id.0)));
                Some(Step::command(
                    LayoutCommand::SetDestination {
                        destination,
                        data: Some(given.destination_of_block(block, heading)),
                    },
                    Some(Then::Select(Selection::Subject(Subject::Destination(
                        destination,
                    )))),
                ))
            }
            Pick::DestinationBlock { destination } => {
                let (block, heading) = block_of(layout, handle)?;
                let data = layout.destinations.get(&destination)?;
                if data.blocks.get(&block) == Some(&heading) {
                    return None;
                }
                let mut data = data.clone();
                data.blocks.insert(block, heading);
                Some(Step::command(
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
                let scheduled = matches!(data.policy, Policy::Schedule { .. });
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
                        .then(|| Step::command(with(known), None));
                }
                let made = DestinationID(fresh(layout.destinations.keys().map(|id| &id.0)));
                Some(Step::command(
                    LayoutCommand::Batch(vec![
                        LayoutCommand::SetDestination {
                            destination: made,
                            data: Some(given.destination_of_block(block, heading)),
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
    pub fn next(&self, dx: i32, dy: i32) -> Step {
        let Place::MoveTracks { tracks, whole } = self;
        Step::command(
            LayoutCommand::MoveTracks {
                tracks: tracks.clone(),
                dx,
                dy,
            },
            Some(Then::Moved { whole: *whole }),
        )
    }
}

/// What a tap on a train's home ring does: the train goes home, to stand as
/// it does there, facing forward. While control runs it drives there; in
/// edit mode what is recorded of where it stands is set there at once.
/// Nothing where the train stands there already.
pub(crate) fn go_home(world: &World, train: TrainID) -> Option<Effect> {
    let state = world.state.trains.get(&train)?;
    let home = world.layout.trains.get(&train)?.home?;
    let there = state.position() == home.forward();
    if !world.control {
        return (!there).then_some(Effect::Relocate {
            train,
            block: home.forward(),
        });
    }
    (!there || !state.is_standing()).then(|| {
        Effect::Control(ControlCommand::SetDestination {
            train,
            destination: Destination::headed(home),
        })
    })
}

/// What dragging a train asks for, by the handle it is dragged by. The home
/// ring asks where the train's home becomes. The symbol asks where the train
/// drives to while control runs, and where it stands in edit mode.
pub(crate) fn train_drag(world: &World, train: TrainID, by: TrainHandle) -> Option<Pick> {
    match by {
        TrainHandle::HomeRing => world
            .layout
            .trains
            .contains_key(&train)
            .then_some(Pick::Home { train }),
        TrainHandle::Symbol => {
            world
                .state
                .trains
                .contains_key(&train)
                .then_some(if world.control {
                    Pick::Send { train }
                } else {
                    Pick::Relocate { train }
                })
        }
    }
}
