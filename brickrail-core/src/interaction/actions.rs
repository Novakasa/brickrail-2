//! The actions: each one thing the user can do, a function of the selection
//! context that gives the action's step, or nothing where it does not apply.
//! What an action is called, the key that runs it and where its control sits
//! are the UI's. See "Actions" in `docs/design/interaction.md`.

use serde::{Deserialize, Serialize};

use crate::editing::LayoutCommand;
use crate::interaction::request::{Pick, Place, Request};
use crate::interaction::step::{Effect, Step, Store, Then};
use crate::interaction::world::{Given, Refusal, World, fresh};
use crate::interaction::{Relation, Selection, SelectionContext, Subject, SubjectKind};
use crate::layout::Layout;
use crate::layout::block::{BlockData, DirectedBlockConfig};
use crate::layout::destination::Destination;
use crate::layout::marker::MarkerData;
use crate::layout::strategy::{Strategy, StrategyPolicy};
use crate::layout::train::TrainData;
use crate::primitives::{
    BlockDirection, BlockID, DestinationID, DirectedBlockID, MarkerColor, StrategyID, SwitchID,
    TrackID, TrainID,
};
use crate::simulation::{ControlCommand, StrategyStatus};
use crate::time::Duration;

/// Defines the actions and the list of them from one enumeration, so that
/// the list has every action.
macro_rules! actions {
    ($($(#[$doc:meta])* $name:ident,)*) => {
        /// Every action there is.
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub enum Action {
            $($(#[$doc])* $name,)*
        }

        impl Action {
            /// Every action, in the order they are offered in.
            pub const ALL: &'static [Action] = &[$(Action::$name,)*];
        }
    };
}

actions! {
    ModeEdit,
    ModeControl,
    StrategiesStart,
    StrategiesPause,
    TrainsStop,
    Undo,
    Redo,
    LayoutSave,
    LayoutRevert,
    /// The tracks the selection covers, or those of the blocks it covers
    /// where it covers no track, are carried to another place.
    TrackMove,
    /// A block that is no train's home takes one: a train that has no home
    /// yet, or else a new one.
    TrainPlace,
    /// A block becomes somewhere to send trains: a new destination that
    /// names it alone, reached any way round.
    DestinationWrap,
    /// A train set elsewhere on the table, in edit mode.
    TrainRelocate,
    TrainSend,
    /// A train's plan is dropped. The legs already committed are still
    /// driven to their end.
    TrainHalt,
    TrainStrategyStart,
    TrainStrategyPause,
    /// A train moved by hand: the simulation is told where it stands now.
    TrainPut,
    /// A switch goes on to its next branch.
    SwitchThrow,
    /// A strategy becomes the one every train without its own follows.
    StrategyDefaultSet,
    StrategyDefaultUnset,
    DeleteTracks,
    DeleteBlocks,
    DeleteMarkers,
    DeletePortals,
    DeleteTrain,
    DeleteDestination,
    DeleteStrategy,
    BlockAdd,
    /// The one track the selection covers takes a marker, if it has none.
    MarkerAdd,
    /// An open end leads on to another, wherever that lies.
    PortalAdd,
    TrainAdd,
    DestinationAdd,
    StrategyAdd,
}

/// The mode an action belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Edit,
    Control,
}

impl Action {
    /// Whether it gives a step in every context. Such an action keeps its
    /// place in the mode it does not belong to, disabled.
    pub fn standing(self) -> bool {
        matches!(
            self,
            Action::ModeEdit
                | Action::ModeControl
                | Action::StrategiesStart
                | Action::StrategiesPause
                | Action::TrainsStop
                | Action::Undo
                | Action::Redo
                | Action::LayoutSave
                | Action::LayoutRevert
        )
    }

    /// The mode it belongs to: edit for what changes the track or sets a
    /// train on it, control for what asks something of the simulation. One
    /// with neither is offered in both.
    fn mode(self) -> Option<Mode> {
        match self {
            Action::LayoutRevert
            | Action::TrackMove
            | Action::TrainRelocate
            | Action::BlockAdd
            | Action::MarkerAdd
            | Action::PortalAdd => Some(Mode::Edit),
            Action::StrategiesStart
            | Action::StrategiesPause
            | Action::TrainsStop
            | Action::TrainSend
            | Action::TrainHalt
            | Action::TrainStrategyStart
            | Action::TrainStrategyPause
            | Action::TrainPut
            | Action::SwitchThrow => Some(Mode::Control),
            Action::ModeEdit
            | Action::ModeControl
            | Action::Undo
            | Action::Redo
            | Action::LayoutSave
            | Action::TrainPlace
            | Action::DestinationWrap
            | Action::StrategyDefaultSet
            | Action::StrategyDefaultUnset
            | Action::DeleteTracks
            | Action::DeleteBlocks
            | Action::DeleteMarkers
            | Action::DeletePortals
            | Action::DeleteTrain
            | Action::DeleteDestination
            | Action::DeleteStrategy
            | Action::TrainAdd
            | Action::DestinationAdd
            | Action::StrategyAdd => None,
        }
    }
}

/// Why an action that applies cannot be had just now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Reason {
    /// It belongs to edit mode, and control runs.
    ControlRuns,
    /// It belongs to control mode.
    ControlOnly,
    /// No train follows a strategy.
    NoStrategies,
    AllStrategiesRun,
    NoStrategyRuns,
    /// No train has a plan or a running strategy.
    NothingToStop,
    NothingToUndo,
    NothingToRedo,
    /// The layout is as its saved copy.
    NothingToRevert,
    TrainDrives,
    /// A train holds the switch's track.
    SwitchHeld,
    Refused(Refusal),
}

/// An action as a context offers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Offer {
    pub action: Action,
    /// Whether a control for it shows as pressed.
    pub pressed: bool,
    /// Why it is offered disabled, or `None`.
    pub reason: Option<Reason>,
    /// How many subjects it takes away, where the selection is a set of
    /// tracks: it may cover several kinds, each taken away on its own.
    pub count: Option<usize>,
}

/// What actions are decided from: the world, and the selection with what it
/// means in the layout.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub given: &'a Given<'a>,
    pub selection: Option<&'a Selection>,
    pub context: Option<&'a SelectionContext>,
}

fn batch(mut commands: Vec<LayoutCommand>) -> LayoutCommand {
    if commands.len() == 1 {
        commands.remove(0)
    } else {
        LayoutCommand::Batch(commands)
    }
}

fn select(subject: Subject) -> Option<Then> {
    Some(Then::Select(Selection::Subject(subject)))
}

/// A train as control state has it, and how its strategy stands.
struct Controlled {
    id: TrainID,
    driving: bool,
    planned: bool,
    has_strategy: bool,
    running: bool,
}

impl Context<'_> {
    fn layout(&self) -> &Layout {
        self.given.world.layout
    }

    fn covered(&self) -> &[Subject] {
        self.context.map_or(&[], |context| &context.covered)
    }

    fn tracks(&self) -> Vec<TrackID> {
        let track = |subject: &Subject| match subject {
            Subject::Track(track) => Some(*track),
            _ => None,
        };
        self.covered().iter().filter_map(track).collect()
    }

    fn blocks(&self) -> Vec<BlockID> {
        let block = |subject: &Subject| match subject {
            Subject::Block(block) => Some(*block),
            _ => None,
        };
        self.covered().iter().filter_map(block).collect()
    }

    fn of_kind(&self, kind: SubjectKind) -> Vec<Subject> {
        let of = |subject: &&Subject| subject.kind() == kind;
        self.covered().iter().filter(of).copied().collect()
    }

    /// The one subject the selection covers.
    fn only(&self) -> Option<Subject> {
        match self.covered() {
            [only] => Some(*only),
            _ => None,
        }
    }

    /// The one train the selection covers, with its definition.
    fn train(&self) -> Option<(TrainID, &TrainData)> {
        let Some(Subject::Train(id)) = self.only() else {
            return None;
        };
        Some((id, self.layout().trains.get(&id)?))
    }

    fn strategy(&self) -> Option<StrategyID> {
        match self.only() {
            Some(Subject::Strategy(id)) => Some(id),
            _ => None,
        }
    }

    fn destination(&self) -> Option<DestinationID> {
        match self.only() {
            Some(Subject::Destination(id)) => Some(id),
            _ => None,
        }
    }

    fn switch(&self) -> Option<SwitchID> {
        match self.only() {
            Some(Subject::Switch(id)) if self.layout().switches.contains_key(&id) => Some(id),
            _ => None,
        }
    }

    fn controlled_train(&self, id: TrainID) -> Option<Controlled> {
        let World { layout, state, .. } = self.given.world;
        let train = state.train_states.get(&id)?;
        let follows = |data: &TrainData| layout.followed_strategy(data).is_some();
        let status = state.strategy_states.get(&id).map(|run| run.status);
        Some(Controlled {
            id,
            driving: !train.is_standing(),
            planned: state.plans.contains_key(&id),
            has_strategy: layout.trains.get(&id).is_some_and(follows),
            running: status == Some(StrategyStatus::Running),
        })
    }

    /// The one train the selection covers, as control state has it while
    /// control runs.
    fn controlled(&self) -> Option<Controlled> {
        let (id, _) = self.train().filter(|_| self.given.world.control)?;
        self.controlled_train(id)
    }

    /// The trains on the track that follow a strategy, while control runs.
    fn following(&self) -> Vec<Controlled> {
        let trains = self.given.world.state.train_states.keys();
        trains
            .filter(|_| self.given.world.control)
            .filter_map(|&id| self.controlled_train(id))
            .filter(|train| train.has_strategy)
            .collect()
    }

    /// Why the action cannot be had though it applies, where it says so for
    /// itself.
    fn own_reason(&self, action: Action) -> Option<Reason> {
        let history = self.given.history;
        let unless = |fine: bool, reason: Reason| (!fine).then_some(reason);
        match action {
            Action::StrategiesStart => {
                let following = self.following();
                if following.is_empty() {
                    return Some(Reason::NoStrategies);
                }
                unless(
                    following.iter().any(|train| !train.running),
                    Reason::AllStrategiesRun,
                )
            }
            Action::StrategiesPause => {
                let following = self.following();
                if following.is_empty() {
                    return Some(Reason::NoStrategies);
                }
                unless(
                    following.iter().any(|train| train.running),
                    Reason::NoStrategyRuns,
                )
            }
            Action::TrainsStop => {
                let trains = self.given.world.state.train_states.keys();
                let busy = trains
                    .filter_map(|&id| self.controlled_train(id))
                    .any(|train| train.planned || (train.has_strategy && train.running));
                unless(self.given.world.control && busy, Reason::NothingToStop)
            }
            Action::Undo => unless(history.can_undo, Reason::NothingToUndo),
            Action::Redo => unless(history.can_redo, Reason::NothingToRedo),
            Action::LayoutRevert => unless(history.has_unsaved_changes, Reason::NothingToRevert),
            Action::TrainPut => {
                let drives = self.controlled().is_some_and(|train| train.driving);
                drives.then_some(Reason::TrainDrives)
            }
            Action::SwitchThrow => {
                let held = |switch: SwitchID| {
                    self.given
                        .world
                        .state
                        .track_locks
                        .contains_key(&switch.0.track)
                };
                self.switch()
                    .is_some_and(held)
                    .then_some(Reason::SwitchHeld)
            }
            _ => None,
        }
    }

    /// The command that removes what the selection covers of a kind.
    fn remove(&self, action: Action) -> Option<LayoutCommand> {
        let some = |commands: Vec<LayoutCommand>| (!commands.is_empty()).then(|| batch(commands));
        match action {
            Action::DeleteTracks => {
                let tracks = self.tracks();
                (!tracks.is_empty()).then_some(LayoutCommand::RemoveTracks(tracks))
            }
            Action::DeleteBlocks => {
                let blocks = self.blocks().into_iter();
                some(blocks.map(LayoutCommand::RemoveBlock).collect())
            }
            Action::DeleteMarkers => some(
                self.of_kind(SubjectKind::Marker)
                    .into_iter()
                    .filter_map(|subject| match subject {
                        Subject::Marker(track) => Some(LayoutCommand::SetMarker {
                            track,
                            marker: None,
                        }),
                        _ => None,
                    })
                    .collect(),
            ),
            Action::DeletePortals => some(
                self.of_kind(SubjectKind::Connection)
                    .into_iter()
                    .filter_map(|subject| match subject {
                        Subject::Connection(portal) => {
                            Some(LayoutCommand::RemoveConnection(portal))
                        }
                        _ => None,
                    })
                    .collect(),
            ),
            Action::DeleteTrain => {
                let (train, _) = self.train()?;
                Some(LayoutCommand::SetTrain { train, data: None })
            }
            Action::DeleteDestination => Some(LayoutCommand::SetDestination {
                destination: self.destination()?,
                data: None,
            }),
            Action::DeleteStrategy => Some(LayoutCommand::SetStrategy {
                strategy: self.strategy()?,
                data: None,
            }),
            _ => None,
        }
    }

    /// What the action gives in this context, or `None` where it does not
    /// apply.
    pub fn step(&self, action: Action) -> Option<Step> {
        let given = self.given;
        let world = &given.world;
        let layout = self.layout();
        let control = |command: ControlCommand| Some(Step::Do(Effect::Control(command)));
        let ask = |pick: Pick| Some(Step::Ask(Request::Pick(pick)));
        match action {
            Action::ModeEdit => Some(Step::Do(Effect::Mode { control: false })),
            Action::ModeControl => Some(Step::Do(Effect::Mode { control: true })),
            Action::StrategiesStart => control(ControlCommand::StartStrategies),
            Action::StrategiesPause => control(ControlCommand::PauseStrategies),
            Action::TrainsStop => control(ControlCommand::StopTrains),
            Action::Undo => Some(Step::command(LayoutCommand::Undo, None)),
            Action::Redo => Some(Step::command(LayoutCommand::Redo, None)),
            Action::LayoutSave => Some(Step::Do(Effect::Store(Store::Save))),
            Action::LayoutRevert => Some(Step::Do(Effect::Store(Store::Revert))),
            Action::TrackMove => {
                let own = self.tracks();
                let whole = own.is_empty();
                let tracks: Vec<TrackID> = if whole {
                    let section = |block: BlockID| layout.blocks.get(&block);
                    let blocks = self.blocks().into_iter().filter_map(section);
                    blocks
                        .flat_map(|data| data.section.iter().map(|at| at.track))
                        .collect()
                } else {
                    own
                };
                (!tracks.is_empty()).then_some(Step::Ask(Request::Place(Place::MoveTracks {
                    tracks,
                    whole,
                })))
            }
            Action::TrainPlace => {
                let [block] = self.blocks()[..] else {
                    return None;
                };
                let homed = |context: &SelectionContext| {
                    let home_of = |related: &crate::interaction::Related| {
                        related.relation == Relation::HomeOf
                    };
                    context.related.iter().any(home_of)
                };
                if self.context.is_some_and(homed) {
                    return None;
                }
                let homeless = layout.trains.iter().find(|(_, data)| data.home.is_none());
                let (train, data) = homeless.map_or_else(
                    || {
                        let id = TrainID(fresh(layout.trains.keys().map(|id| &id.0)));
                        let name = given.new_name(SubjectKind::Train);
                        (
                            id,
                            TrainData {
                                name,
                                ..TrainData::default()
                            },
                        )
                    },
                    |(&id, data)| (id, data.clone()),
                );
                let home = Some(DirectedBlockID {
                    block,
                    direction: BlockDirection::Aligned,
                });
                Some(Step::command(
                    LayoutCommand::SetTrain {
                        train,
                        data: Some(TrainData { home, ..data }),
                    },
                    select(Subject::Train(train)),
                ))
            }
            Action::DestinationWrap => {
                let (Some(Selection::Subject(_)), [block]) = (self.selection, &self.blocks()[..])
                else {
                    return None;
                };
                let destination = DestinationID(fresh(layout.destinations.keys().map(|id| &id.0)));
                Some(Step::command(
                    LayoutCommand::SetDestination {
                        destination,
                        data: Some(given.destination_of_block(*block, None)),
                    },
                    select(Subject::Destination(destination)),
                ))
            }
            Action::TrainRelocate => {
                let (train, _) = self.train()?;
                let placed = world.state.train_states.contains_key(&train);
                placed.then_some(()).and(ask(Pick::Relocate { train }))
            }
            Action::TrainSend => ask(Pick::Send {
                train: self.controlled()?.id,
            }),
            Action::TrainHalt => {
                let train = self.controlled().filter(|train| train.planned)?;
                control(ControlCommand::ClearDestination { train: train.id })
            }
            Action::TrainStrategyStart => {
                let fits = |train: &Controlled| train.has_strategy && !train.running;
                let train = self.controlled().filter(fits)?.id;
                control(ControlCommand::StartStrategy { train })
            }
            Action::TrainStrategyPause => {
                let fits = |train: &Controlled| train.has_strategy && train.running;
                let train = self.controlled().filter(fits)?.id;
                control(ControlCommand::PauseStrategy { train })
            }
            Action::TrainPut => ask(Pick::Put {
                train: self.controlled()?.id,
            }),
            Action::SwitchThrow => {
                let switch = self.switch().filter(|_| world.control)?;
                let branches = layout.branches(switch);
                let now =
                    Layout::switch_position(switch, &branches, &world.state.switch_positions)?;
                let at = branches.iter().position(|&branch| branch == now)?;
                control(ControlCommand::SetSwitch {
                    switch,
                    position: branches[(at + 1) % branches.len()],
                })
            }
            Action::StrategyDefaultSet | Action::StrategyDefaultUnset => {
                let strategy = self.strategy()?;
                let is = layout.default_strategy == Some(strategy);
                (is == (action == Action::StrategyDefaultUnset)).then(|| {
                    Step::command(
                        LayoutCommand::SetDefaultStrategy((!is).then_some(strategy)),
                        None,
                    )
                })
            }
            Action::DeleteTracks
            | Action::DeleteBlocks
            | Action::DeleteMarkers
            | Action::DeletePortals
            | Action::DeleteTrain
            | Action::DeleteDestination
            | Action::DeleteStrategy => Some(Step::command(self.remove(action)?, None)),
            Action::BlockAdd => {
                let section = self.context?.section.clone()?;
                let data = BlockData {
                    name: given.new_name(SubjectKind::Block),
                    section,
                    aligned: DirectedBlockConfig::default(),
                    against: DirectedBlockConfig::default(),
                    ..BlockData::default()
                };
                // The tracks are a block now: it is what stays selected.
                Some(Step::command(
                    LayoutCommand::AddBlock(data),
                    Some(Then::Created(SubjectKind::Block)),
                ))
            }
            Action::MarkerAdd => {
                let [track] = self.tracks()[..] else {
                    return None;
                };
                if layout.markers.contains_key(&track) {
                    return None;
                }
                // A marker of no colour is the wildcard.
                let marker = Some(MarkerData {
                    color: MarkerColor::None,
                });
                Some(Step::command(
                    LayoutCommand::SetMarker { track, marker },
                    Some(Then::Created(SubjectKind::Marker)),
                ))
            }
            Action::PortalAdd => match self.only() {
                Some(Subject::OpenEnd(from)) => ask(Pick::Portal { from }),
                _ => None,
            },
            Action::TrainAdd => {
                // A train that is not on the layout yet: its home puts it
                // there.
                let train = TrainID(fresh(layout.trains.keys().map(|id| &id.0)));
                let name = given.new_name(SubjectKind::Train);
                let data = Some(TrainData {
                    name,
                    ..TrainData::default()
                });
                Some(Step::command(
                    LayoutCommand::SetTrain { train, data },
                    select(Subject::Train(train)),
                ))
            }
            Action::DestinationAdd => {
                // It names no block yet: its blocks are added to it.
                let destination = DestinationID(fresh(layout.destinations.keys().map(|id| &id.0)));
                let data = Destination {
                    name: given.new_name(SubjectKind::Destination),
                    ..Destination::default()
                };
                Some(Step::command(
                    LayoutCommand::SetDestination {
                        destination,
                        data: Some(data),
                    },
                    select(Subject::Destination(destination)),
                ))
            }
            Action::StrategyAdd => {
                let strategy = StrategyID(fresh(layout.strategies.keys().map(|id| &id.0)));
                let data = Strategy {
                    name: given.new_name(SubjectKind::Strategy),
                    policy: StrategyPolicy::Schedule {
                        destinations: Vec::new(),
                        dwell: Duration::from_secs(5),
                    },
                };
                Some(Step::command(
                    LayoutCommand::SetStrategy {
                        strategy,
                        data: Some(data),
                    },
                    select(Subject::Strategy(strategy)),
                ))
            }
        }
    }

    /// The action as this context offers it, with its step, or `None` where
    /// it is not offered.
    pub fn offer(&self, action: Action) -> Option<(Offer, Step)> {
        let control = self.given.world.control;
        let foreign = action
            .mode()
            .is_some_and(|mode| (mode == Mode::Control) != control);
        if foreign && !action.standing() {
            return None;
        }
        let step = self.step(action)?;
        let reason = if foreign {
            Some(if control {
                Reason::ControlRuns
            } else {
                Reason::ControlOnly
            })
        } else {
            // Undo and redo are the history's, which a mirror lacks: they
            // are not asked of the layout.
            let asked = step
                .layout_command()
                .filter(|command| !matches!(command, LayoutCommand::Undo | LayoutCommand::Redo));
            self.own_reason(action).or_else(|| {
                asked
                    .and_then(|command| self.given.world.refusal(command))
                    .map(Reason::Refused)
            })
        };
        let pressed = match action {
            Action::ModeEdit => !control,
            Action::ModeControl => control,
            _ => false,
        };
        let set = matches!(self.selection, Some(Selection::Tracks(_)));
        let count = match action {
            Action::DeleteTracks if set => Some(self.tracks().len()),
            Action::DeleteBlocks if set => Some(self.blocks().len()),
            Action::DeleteMarkers if set => Some(self.of_kind(SubjectKind::Marker).len()),
            _ => None,
        };
        let offer = Offer {
            action,
            pressed,
            reason,
            count,
        };
        Some((offer, step))
    }

    /// The actions this context offers.
    pub fn offers(&self) -> Vec<Offer> {
        let all = Action::ALL.iter().copied();
        all.filter_map(|action| Some(self.offer(action)?.0))
            .collect()
    }
}
