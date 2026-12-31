//! The actions: each one thing the user can do, a function of the selection
//! context that gives the action's step, or nothing where it does not apply.
//! What an action is called, the key that runs it and where its control sits
//! are the UI's. See "Actions" in `docs/design/interaction.md`.

use serde::{Deserialize, Serialize};

use crate::editing::LayoutCommand;
use crate::hardware::{HubCommand, HubState};
use crate::interaction::request::{Pick, Place, Request};
use crate::interaction::step::{
    InteractionEffect, InteractionStep, LayoutStoreRequest, SelectionAfterCommand,
};
use crate::interaction::world::{ClientWorld, InteractionEnvironment, LayoutCommandRefusal, fresh};
use crate::interaction::{Relation, Selection, SelectionContext, Subject, SubjectKind};
use crate::layout::Layout;
use crate::layout::block::{BlockData, DirectedBlockConfig};
use crate::layout::destination::Destination;
use crate::layout::hub::{HubData, PulseMotorData};
use crate::layout::marker::MarkerData;
use crate::layout::strategy::{Strategy, StrategyPolicy};
use crate::layout::switch::{BranchMapping, SwitchData};
use crate::layout::train::TrainData;
use crate::primitives::{
    BlockDirection, BlockID, DestinationID, DirectedBlockID, HubID, MarkerColor, PulseMotorID,
    PulseState, StrategyID, SwitchID, TrackID, TrainID, Turn,
};
use crate::session::{RunKind, SessionMode};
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
    /// Whether the layout is virtual only is set the other way.
    VirtualOnlyToggle,
    StrategiesStart,
    StrategiesPause,
    TrainsStop,
    EmergencyStop,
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
    /// The blocks the selection covers become somewhere to send trains: a
    /// new destination that names them, each reached any way round.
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
    /// A hub that is disconnected is prepared: brought to ready.
    HubPrepare,
    HubDisconnect,
    /// The hubs that advertise are discovered, for a selected hub to take
    /// its name from.
    HubsDiscover,
    /// A switch that has fewer pulse motor slots than its branches need
    /// takes empty ones for the rest, and each of its branches a mapping.
    SwitchPulseMotorSlotsCreate,
    /// A switch takes one more pulse motor slot, empty, beside those it
    /// has.
    SwitchPulseMotorSlotAdd,
    DeleteTracks,
    DeleteBlocks,
    DeleteMarkers,
    DeletePortals,
    DeleteTrain,
    DeleteDestination,
    DeleteStrategy,
    DeleteHub,
    DeletePulseMotor,
    BlockAdd,
    /// The one track the selection covers takes a marker, if it has none.
    MarkerAdd,
    /// An open end leads on to another, wherever that lies.
    PortalAdd,
    TrainAdd,
    DestinationAdd,
    StrategyAdd,
    HubAdd,
    PulseMotorAdd,
}

/// What an action is called. The UI has the words for each under its name.
/// Actions that every kind of subject has in its own way share one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ActionLabel {
    ModeEdit,
    ModeControl,
    RunVirtualOnly,
    StrategiesStart,
    StrategiesPause,
    TrainsStop,
    EmergencyStop,
    Undo,
    Redo,
    LayoutSave,
    LayoutRevert,
    Move,
    Delete,
    TrainPlace,
    DestinationWrap,
    TrainSend,
    TrainHalt,
    TrainStrategyStart,
    TrainStrategyPause,
    SwitchThrow,
    StrategyDefaultSet,
    StrategyDefaultUnset,
    HubPrepare,
    /// Preparing a hub that failed.
    HubRetry,
    HubDisconnect,
    HubsDiscover,
    SwitchPulseMotorSlotsCreate,
    SwitchPulseMotorSlotAdd,
    BlockAdd,
    MarkerAdd,
    PortalAdd,
    TrainAdd,
    DestinationAdd,
    StrategyAdd,
    HubAdd,
    PulseMotorAdd,
}

/// What an action is called that takes away so many of a kind. The UI has
/// the words for each under its name, with the number's place in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum CountedActionLabel {
    TrackDelete,
    BlockRemove,
    MarkerRemove,
}

/// What an action is called as it is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ActionWording {
    Named(ActionLabel),
    Counted(CountedActionLabel, usize),
}

/// The mode an action belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ActionMode {
    Edit,
    Control,
}

impl Action {
    /// What it is called where nothing is counted.
    fn label(self) -> ActionLabel {
        match self {
            Action::ModeEdit => ActionLabel::ModeEdit,
            Action::ModeControl => ActionLabel::ModeControl,
            Action::VirtualOnlyToggle => ActionLabel::RunVirtualOnly,
            Action::StrategiesStart => ActionLabel::StrategiesStart,
            Action::StrategiesPause => ActionLabel::StrategiesPause,
            Action::TrainsStop => ActionLabel::TrainsStop,
            Action::EmergencyStop => ActionLabel::EmergencyStop,
            Action::Undo => ActionLabel::Undo,
            Action::Redo => ActionLabel::Redo,
            Action::LayoutSave => ActionLabel::LayoutSave,
            Action::LayoutRevert => ActionLabel::LayoutRevert,
            Action::TrackMove | Action::TrainRelocate | Action::TrainPut => ActionLabel::Move,
            Action::TrainPlace => ActionLabel::TrainPlace,
            Action::DestinationWrap => ActionLabel::DestinationWrap,
            Action::TrainSend => ActionLabel::TrainSend,
            Action::TrainHalt => ActionLabel::TrainHalt,
            Action::TrainStrategyStart => ActionLabel::TrainStrategyStart,
            Action::TrainStrategyPause => ActionLabel::TrainStrategyPause,
            Action::SwitchThrow => ActionLabel::SwitchThrow,
            Action::StrategyDefaultSet => ActionLabel::StrategyDefaultSet,
            Action::StrategyDefaultUnset => ActionLabel::StrategyDefaultUnset,
            Action::DeleteTracks
            | Action::DeleteBlocks
            | Action::DeleteMarkers
            | Action::DeletePortals
            | Action::DeleteTrain
            | Action::DeleteDestination
            | Action::DeleteStrategy
            | Action::DeleteHub
            | Action::DeletePulseMotor => ActionLabel::Delete,
            Action::HubPrepare => ActionLabel::HubPrepare,
            Action::HubDisconnect => ActionLabel::HubDisconnect,
            Action::HubsDiscover => ActionLabel::HubsDiscover,
            Action::SwitchPulseMotorSlotsCreate => ActionLabel::SwitchPulseMotorSlotsCreate,
            Action::SwitchPulseMotorSlotAdd => ActionLabel::SwitchPulseMotorSlotAdd,
            Action::BlockAdd => ActionLabel::BlockAdd,
            Action::MarkerAdd => ActionLabel::MarkerAdd,
            Action::PortalAdd => ActionLabel::PortalAdd,
            Action::TrainAdd => ActionLabel::TrainAdd,
            Action::DestinationAdd => ActionLabel::DestinationAdd,
            Action::StrategyAdd => ActionLabel::StrategyAdd,
            Action::HubAdd => ActionLabel::HubAdd,
            Action::PulseMotorAdd => ActionLabel::PulseMotorAdd,
        }
    }

    /// Whether it gives a step in every context. Such an action keeps its
    /// place in the mode it does not belong to, disabled.
    pub fn standing(self) -> bool {
        matches!(
            self,
            Action::ModeEdit
                | Action::ModeControl
                | Action::VirtualOnlyToggle
                | Action::StrategiesStart
                | Action::StrategiesPause
                | Action::TrainsStop
                | Action::EmergencyStop
                | Action::Undo
                | Action::Redo
                | Action::LayoutSave
                | Action::LayoutRevert
        )
    }

    /// The mode it belongs to: edit for what changes the track or sets a
    /// train on it, control for what asks something of the simulation. One
    /// with neither is offered in both.
    fn mode(self) -> Option<ActionMode> {
        match self {
            Action::LayoutRevert
            | Action::TrackMove
            | Action::TrainRelocate
            | Action::BlockAdd
            | Action::MarkerAdd
            | Action::PortalAdd => Some(ActionMode::Edit),
            Action::StrategiesStart
            | Action::StrategiesPause
            | Action::TrainsStop
            | Action::EmergencyStop
            | Action::TrainSend
            | Action::TrainHalt
            | Action::TrainStrategyStart
            | Action::TrainStrategyPause
            | Action::TrainPut
            | Action::SwitchThrow => Some(ActionMode::Control),
            Action::ModeEdit
            | Action::ModeControl
            | Action::VirtualOnlyToggle
            | Action::HubPrepare
            | Action::HubDisconnect
            | Action::HubsDiscover
            | Action::SwitchPulseMotorSlotsCreate
            | Action::SwitchPulseMotorSlotAdd
            | Action::DeleteHub
            | Action::DeletePulseMotor
            | Action::HubAdd
            | Action::PulseMotorAdd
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

/// Why an action that applies cannot be had just now. The UI has the words
/// for each under its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ActionUnavailableReason {
    /// It belongs to edit mode, and control runs.
    ControlRuns,
    /// It belongs to edit mode, and the session is in connecting mode.
    Connecting,
    /// It belongs to control mode.
    ControlOnly,
    /// The host has no transport to reach hubs by.
    NoTransport,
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
    Refused(LayoutCommandRefusal),
}

/// An action as a context offers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ActionOffer {
    pub action: Action,
    pub label: ActionWording,
    /// Whether a control for it shows as pressed.
    pub pressed: bool,
    /// Whether what it asks for is under way and not yet there: control
    /// mode while a hub that connecting mode waits for is on its way to
    /// ready, and a discovery of hubs.
    pub under_way: bool,
    /// Why it is offered disabled, or `None`.
    pub reason: Option<ActionUnavailableReason>,
    /// Whether it is disabled for belonging to the other mode alone, and
    /// shows nothing there: a toolbar leaves such an action out, so that it
    /// shows a mode's own.
    pub other_mode_only: bool,
}

/// What actions are decided from: the world, and the selection with what it
/// means in the layout.
#[derive(Clone, Copy)]
pub struct ActionContext<'a> {
    pub environment: &'a InteractionEnvironment<'a>,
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

fn select(subject: Subject) -> Option<SelectionAfterCommand> {
    Some(SelectionAfterCommand::Select(Selection::Subject(subject)))
}

/// A train as control state has it, and how its strategy stands.
struct ControlledTrain {
    id: TrainID,
    driving: bool,
    planned: bool,
    has_strategy: bool,
    running: bool,
}

impl ActionContext<'_> {
    fn layout(&self) -> &Layout {
        self.environment.world.layout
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

    /// The one hub the selection covers.
    fn hub(&self) -> Option<HubID> {
        match self.only() {
            Some(Subject::Hub(id)) => Some(id),
            _ => None,
        }
    }

    fn pulse_motor(&self) -> Option<PulseMotorID> {
        match self.only() {
            Some(Subject::PulseMotor(id)) => Some(id),
            _ => None,
        }
    }

    fn switch(&self) -> Option<SwitchID> {
        match self.only() {
            Some(Subject::Switch(id)) if self.layout().switches.contains_key(&id) => Some(id),
            _ => None,
        }
    }

    /// The command that gives a switch the pulse motor slots its branches
    /// need, empty ones beside those it has, and maps its branches to their
    /// states, or `None` where it has that many already. One pulse motor
    /// tells two branches apart and two tell three: by the way they turn,
    /// the first branch has every motor at A, the last has every motor at
    /// B, and the one between has the first motor alone at B.
    fn pulse_motor_slots_for_switch(&self, switch: SwitchID) -> Option<LayoutCommand> {
        let layout = self.layout();
        let entry = layout.switches.get(&switch)?;
        let mut branches = layout.branches(switch);
        branches.sort_by_key(|branch| match branch.turn_from(switch.0.track) {
            Some(Turn::Left) => 0,
            Some(Turn::Straight) | None => 1,
            Some(Turn::Right) => 2,
        });
        let needed = match branches.len() {
            2 => 1,
            3 => 2,
            _ => return None,
        };
        if entry.pulse_motor_slots.len() >= needed {
            return None;
        }
        let mut pulse_motor_slots = entry.pulse_motor_slots.clone();
        pulse_motor_slots.resize(needed, None);
        let last = branches.len() - 1;
        let state_of = |branch_number: usize, slot_number: usize| {
            if branch_number == last || (branch_number > 0 && slot_number == 0) {
                PulseState::B
            } else {
                PulseState::A
            }
        };
        let branch_mappings = branches.iter().enumerate().map(|(branch_number, branch)| {
            let slot_numbers = 0..needed;
            BranchMapping {
                branch: *branch,
                slot_states: slot_numbers
                    .map(|slot_number| state_of(branch_number, slot_number))
                    .collect(),
            }
        });
        let data = SwitchData {
            branch_mappings: branch_mappings.collect(),
            pulse_motor_slots,
        }
        .with_mappings_in_branch_order();
        Some(LayoutCommand::SetSwitch { switch, data })
    }

    fn controlled_train(&self, id: TrainID) -> Option<ControlledTrain> {
        let ClientWorld {
            layout,
            control_state,
            ..
        } = self.environment.world;
        let train = control_state.train_states.get(&id)?;
        let follows = |data: &TrainData| layout.followed_strategy(data).is_some();
        let status = control_state.strategy_states.get(&id).map(|run| run.status);
        Some(ControlledTrain {
            id,
            driving: !train.is_standing(),
            planned: control_state.plans.contains_key(&id),
            has_strategy: layout.trains.get(&id).is_some_and(follows),
            running: status == Some(StrategyStatus::Running),
        })
    }

    /// The one train the selection covers, as control state has it while
    /// control runs.
    fn controlled(&self) -> Option<ControlledTrain> {
        let (id, _) = self
            .train()
            .filter(|_| self.environment.world.control_runs())?;
        self.controlled_train(id)
    }

    /// The trains on the track that follow a strategy, while control runs.
    fn following(&self) -> Vec<ControlledTrain> {
        let trains = self.environment.world.control_state.train_states.keys();
        trains
            .filter(|_| self.environment.world.control_runs())
            .filter_map(|&id| self.controlled_train(id))
            .filter(|train| train.has_strategy)
            .collect()
    }

    /// Why the action cannot be had though it applies, where it says so for
    /// itself.
    fn own_reason(&self, action: Action) -> Option<ActionUnavailableReason> {
        let history = self.environment.history;
        let world = &self.environment.world;
        let unless = |fine: bool, reason: ActionUnavailableReason| (!fine).then_some(reason);
        match action {
            Action::VirtualOnlyToggle => match world.mode {
                _ if !world.has_transport => Some(ActionUnavailableReason::NoTransport),
                SessionMode::Edit => None,
                SessionMode::Connecting => Some(ActionUnavailableReason::Connecting),
                SessionMode::Control { .. } => Some(ActionUnavailableReason::ControlRuns),
            },
            Action::HubPrepare | Action::HubDisconnect | Action::HubsDiscover => {
                unless(world.has_transport, ActionUnavailableReason::NoTransport)
            }
            Action::StrategiesStart => {
                let following = self.following();
                if following.is_empty() {
                    return Some(ActionUnavailableReason::NoStrategies);
                }
                unless(
                    following.iter().any(|train| !train.running),
                    ActionUnavailableReason::AllStrategiesRun,
                )
            }
            Action::StrategiesPause => {
                let following = self.following();
                if following.is_empty() {
                    return Some(ActionUnavailableReason::NoStrategies);
                }
                unless(
                    following.iter().any(|train| train.running),
                    ActionUnavailableReason::NoStrategyRuns,
                )
            }
            Action::TrainsStop => {
                let trains = self.environment.world.control_state.train_states.keys();
                let busy = trains
                    .filter_map(|&id| self.controlled_train(id))
                    .any(|train| train.planned || (train.has_strategy && train.running));
                unless(
                    self.environment.world.control_runs() && busy,
                    ActionUnavailableReason::NothingToStop,
                )
            }
            Action::Undo => unless(history.can_undo, ActionUnavailableReason::NothingToUndo),
            Action::Redo => unless(history.can_redo, ActionUnavailableReason::NothingToRedo),
            Action::LayoutRevert => unless(
                history.has_unsaved_changes,
                ActionUnavailableReason::NothingToRevert,
            ),
            Action::TrainPut => {
                let drives = self.controlled().is_some_and(|train| train.driving);
                drives.then_some(ActionUnavailableReason::TrainDrives)
            }
            Action::SwitchThrow => {
                let held = |switch: SwitchID| {
                    self.environment
                        .world
                        .control_state
                        .track_locks
                        .contains_key(&switch.0.track)
                };
                self.switch()
                    .is_some_and(held)
                    .then_some(ActionUnavailableReason::SwitchHeld)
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
            Action::DeleteHub => Some(LayoutCommand::SetHub {
                hub: self.hub()?,
                data: None,
            }),
            Action::DeletePulseMotor => Some(LayoutCommand::SetPulseMotor {
                pulse_motor: self.pulse_motor()?,
                data: None,
            }),
            _ => None,
        }
    }

    /// What the action gives in this context, or `None` where it does not
    /// apply.
    pub fn step(&self, action: Action) -> Option<InteractionStep> {
        let environment = self.environment;
        let world = &environment.world;
        let layout = self.layout();
        let control = |command: ControlCommand| {
            Some(InteractionStep::Do(InteractionEffect::SendControlCommand(
                command,
            )))
        };
        let ask = |pick: Pick| Some(InteractionStep::Ask(Request::Pick(pick)));
        match action {
            Action::ModeEdit => Some(InteractionStep::Do(InteractionEffect::EndControl)),
            Action::ModeControl => Some(InteractionStep::Do(InteractionEffect::BeginControl)),
            Action::EmergencyStop => Some(InteractionStep::Do(InteractionEffect::EmergencyStop)),
            Action::VirtualOnlyToggle => Some(InteractionStep::Do(
                InteractionEffect::SetLayoutVirtualOnly(!world.layout_is_virtual_only),
            )),
            Action::HubPrepare | Action::HubDisconnect => {
                let hub = self.hub().filter(|hub| layout.hubs.contains_key(hub))?;
                let disconnected =
                    world.hardware_state.hub_status(hub).state == HubState::Disconnected;
                let command = match action {
                    Action::HubPrepare if disconnected => HubCommand::Connect { hub },
                    Action::HubDisconnect if !disconnected => HubCommand::Disconnect { hub },
                    _ => return None,
                };
                Some(InteractionStep::Do(InteractionEffect::SendHubCommand(
                    command,
                )))
            }
            Action::HubsDiscover => {
                self.hub()?;
                Some(InteractionStep::Do(InteractionEffect::SendHubCommand(
                    HubCommand::DiscoverHubs,
                )))
            }
            Action::SwitchPulseMotorSlotsCreate => {
                let switch = self.switch()?;
                Some(InteractionStep::command(
                    self.pulse_motor_slots_for_switch(switch)?,
                    None,
                ))
            }
            Action::SwitchPulseMotorSlotAdd => {
                let switch = self.switch()?;
                // The branches mapped already keep their states of the
                // others, and have the new slot at its first.
                let mut data = layout.switches.get(&switch)?.clone();
                data.pulse_motor_slots.push(None);
                for mapping in &mut data.branch_mappings {
                    mapping.slot_states.push(PulseState::A);
                }
                Some(InteractionStep::command(
                    LayoutCommand::SetSwitch { switch, data },
                    None,
                ))
            }
            Action::StrategiesStart => control(ControlCommand::StartStrategies),
            Action::StrategiesPause => control(ControlCommand::PauseStrategies),
            Action::TrainsStop => control(ControlCommand::StopTrains),
            Action::Undo => Some(InteractionStep::command(LayoutCommand::Undo, None)),
            Action::Redo => Some(InteractionStep::command(LayoutCommand::Redo, None)),
            Action::LayoutSave => Some(InteractionStep::Do(InteractionEffect::AskLayoutStore(
                LayoutStoreRequest::Save,
            ))),
            Action::LayoutRevert => Some(InteractionStep::Do(InteractionEffect::AskLayoutStore(
                LayoutStoreRequest::Revert,
            ))),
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
                (!tracks.is_empty()).then_some(InteractionStep::Ask(Request::Place(
                    Place::MoveTracks { tracks, whole },
                )))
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
                        let name = environment.new_name(SubjectKind::Train);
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
                Some(InteractionStep::command(
                    LayoutCommand::SetTrain {
                        train,
                        data: Some(TrainData { home, ..data }),
                    },
                    select(Subject::Train(train)),
                ))
            }
            Action::DestinationWrap => {
                // One block gives the destination its name; several get a
                // numbered one.
                let data = match &self.blocks()[..] {
                    [] => return None,
                    [block] => environment.destination_of_block(*block, None),
                    blocks => Destination {
                        name: environment.new_name(SubjectKind::Destination),
                        ..Destination::for_blocks(blocks.iter().copied())
                    },
                };
                let destination = DestinationID(fresh(layout.destinations.keys().map(|id| &id.0)));
                Some(InteractionStep::command(
                    LayoutCommand::SetDestination {
                        destination,
                        data: Some(data),
                    },
                    select(Subject::Destination(destination)),
                ))
            }
            Action::TrainRelocate => {
                let (train, _) = self.train()?;
                let placed = world.control_state.train_states.contains_key(&train);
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
                let fits = |train: &ControlledTrain| train.has_strategy && !train.running;
                let train = self.controlled().filter(fits)?.id;
                control(ControlCommand::StartStrategy { train })
            }
            Action::TrainStrategyPause => {
                let fits = |train: &ControlledTrain| train.has_strategy && train.running;
                let train = self.controlled().filter(fits)?.id;
                control(ControlCommand::PauseStrategy { train })
            }
            Action::TrainPut => ask(Pick::Put {
                train: self.controlled()?.id,
            }),
            Action::SwitchThrow => {
                let switch = self.switch().filter(|_| world.control_runs())?;
                let branches = layout.branches(switch);
                let now = Layout::switch_position(
                    switch,
                    &branches,
                    &world.control_state.switch_positions,
                )?;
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
                    InteractionStep::command(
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
            | Action::DeleteStrategy
            | Action::DeleteHub
            | Action::DeletePulseMotor => {
                Some(InteractionStep::command(self.remove(action)?, None))
            }
            Action::BlockAdd => {
                let section = self.context?.section.clone()?;
                let data = BlockData {
                    name: environment.new_name(SubjectKind::Block),
                    section,
                    aligned: DirectedBlockConfig::default(),
                    against: DirectedBlockConfig::default(),
                    ..BlockData::default()
                };
                // The tracks are a block now: it is what stays selected.
                Some(InteractionStep::command(
                    LayoutCommand::AddBlock(data),
                    Some(SelectionAfterCommand::FirstCreatedOfKind(
                        SubjectKind::Block,
                    )),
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
                Some(InteractionStep::command(
                    LayoutCommand::SetMarker { track, marker },
                    Some(SelectionAfterCommand::FirstCreatedOfKind(
                        SubjectKind::Marker,
                    )),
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
                let name = environment.new_name(SubjectKind::Train);
                let data = Some(TrainData {
                    name,
                    ..TrainData::default()
                });
                Some(InteractionStep::command(
                    LayoutCommand::SetTrain { train, data },
                    select(Subject::Train(train)),
                ))
            }
            Action::DestinationAdd => {
                // It names no block yet: its blocks are added to it.
                let destination = DestinationID(fresh(layout.destinations.keys().map(|id| &id.0)));
                let data = Destination {
                    name: environment.new_name(SubjectKind::Destination),
                    ..Destination::default()
                };
                Some(InteractionStep::command(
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
                    name: environment.new_name(SubjectKind::Strategy),
                    policy: StrategyPolicy::Schedule {
                        destinations: Vec::new(),
                        dwell: Duration::from_secs(5),
                    },
                };
                Some(InteractionStep::command(
                    LayoutCommand::SetStrategy {
                        strategy,
                        data: Some(data),
                    },
                    select(Subject::Strategy(strategy)),
                ))
            }
            Action::HubAdd => {
                // Its name is the one the hub is discovered by: the user
                // sets it to the hub's own.
                let hub = HubID(fresh(layout.hubs.keys().map(|id| &id.0)));
                let data = Some(HubData {
                    name: environment.new_name(SubjectKind::Hub),
                });
                Some(InteractionStep::command(
                    LayoutCommand::SetHub { hub, data },
                    select(Subject::Hub(hub)),
                ))
            }
            Action::PulseMotorAdd => {
                let pulse_motor = PulseMotorID(fresh(layout.pulse_motors.keys().map(|id| &id.0)));
                let name = environment.new_name(SubjectKind::PulseMotor);
                let data = Some(PulseMotorData::unbound(name));
                Some(InteractionStep::command(
                    LayoutCommand::SetPulseMotor { pulse_motor, data },
                    select(Subject::PulseMotor(pulse_motor)),
                ))
            }
        }
    }

    /// The action as this context offers it, with its step, or `None` where
    /// it is not offered.
    pub fn offer(&self, action: Action) -> Option<(ActionOffer, InteractionStep)> {
        let mode = self.environment.world.mode;
        // Why it cannot be had for the mode it belongs to alone.
        let foreign = match (action.mode(), mode) {
            (Some(ActionMode::Edit), SessionMode::Control { .. }) => {
                Some(ActionUnavailableReason::ControlRuns)
            }
            (Some(ActionMode::Edit), SessionMode::Connecting) => {
                Some(ActionUnavailableReason::Connecting)
            }
            (Some(ActionMode::Control), SessionMode::Edit | SessionMode::Connecting) => {
                Some(ActionUnavailableReason::ControlOnly)
            }
            _ => None,
        };
        if foreign.is_some() && !action.standing() {
            return None;
        }
        let step = self.step(action)?;
        let reason = if foreign.is_some() {
            foreign
        } else if mode == SessionMode::Connecting && step.layout_command().is_some() {
            // The history's too: no command changes the layout now.
            Some(ActionUnavailableReason::Connecting)
        } else {
            // Undo and redo are the history's, which a mirror lacks: they
            // are not asked of the layout.
            let asked = step
                .layout_command()
                .filter(|command| !matches!(command, LayoutCommand::Undo | LayoutCommand::Redo));
            self.own_reason(action).or_else(|| {
                asked
                    .and_then(|command| self.environment.world.refusal(command))
                    .map(ActionUnavailableReason::Refused)
            })
        };
        let pressed = match action {
            Action::ModeEdit => mode == SessionMode::Edit,
            Action::ModeControl => matches!(mode, SessionMode::Control { .. }),
            // The run there is, or else the one there is to be.
            Action::VirtualOnlyToggle => match mode {
                SessionMode::Edit => {
                    let world = &self.environment.world;
                    world.layout_is_virtual_only || !world.has_transport
                }
                SessionMode::Connecting => false,
                SessionMode::Control { run, .. } => run == RunKind::Virtual,
            },
            _ => false,
        };
        let under_way = match action {
            // Not while every hub it waits for waits for the user.
            Action::ModeControl => {
                let view = self.environment.connecting_view();
                view.is_some_and(|view| view.is_hub_being_prepared)
            }
            Action::ModeEdit => self.environment.world.control_ends_once_trains_stand(),
            Action::HubsDiscover => self.environment.world.hardware_state.discovery.is_under_way,
            _ => false,
        };
        // A set of tracks may cover several kinds, each taken away on its
        // own: what takes one away is named for how many it takes.
        let set = matches!(self.selection, Some(Selection::Tracks(_)));
        let counted = match action {
            Action::DeleteTracks if set => {
                Some((CountedActionLabel::TrackDelete, self.tracks().len()))
            }
            Action::DeleteBlocks if set => {
                Some((CountedActionLabel::BlockRemove, self.blocks().len()))
            }
            Action::DeleteMarkers if set => {
                let markers = self.of_kind(SubjectKind::Marker).len();
                Some((CountedActionLabel::MarkerRemove, markers))
            }
            _ => None,
        };
        let hub_failed = self.hub().is_some_and(|hub| {
            let status = self.environment.world.hardware_state.hub_status(hub);
            status.failure.is_some()
        });
        let label = match counted {
            Some((label, count)) => ActionWording::Counted(label, count),
            None if action == Action::HubPrepare && hub_failed => {
                ActionWording::Named(ActionLabel::HubRetry)
            }
            None => ActionWording::Named(action.label()),
        };
        // The toggle of the run says in control mode what kind of run
        // this is.
        let of_other_mode = matches!(
            reason,
            Some(ActionUnavailableReason::ControlRuns | ActionUnavailableReason::ControlOnly)
        );
        let other_mode_only = of_other_mode && action != Action::VirtualOnlyToggle;
        let offer = ActionOffer {
            action,
            label,
            pressed,
            under_way,
            reason,
            other_mode_only,
        };
        Some((offer, step))
    }

    /// The actions this context offers.
    pub fn offers(&self) -> Vec<ActionOffer> {
        let all = Action::ALL.iter().copied();
        all.filter_map(|action| Some(self.offer(action)?.0))
            .collect()
    }
}

impl InteractionEnvironment<'_> {
    /// The actions offered for a subject as they would be were it the
    /// selection.
    pub fn offers_for_subject(&self, subject: Subject) -> Vec<ActionOffer> {
        let selection = Selection::Subject(subject);
        let context = self.world.layout.selection_context(&selection);
        let covers = !context.covered.is_empty();
        ActionContext {
            environment: self,
            selection: covers.then_some(&selection),
            context: covers.then_some(&context),
        }
        .offers()
    }
}
