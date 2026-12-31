//! What a panel says of a subject besides its fields: what it is called,
//! its marks and its status, and the subjects the inventory lists. And
//! what a request asks and a hint says, each named for the UI to put in
//! words. See "The inspector", "The inventory" and "Hints" in
//! `docs/design/interaction.md`.

use serde::{Deserialize, Serialize};

use crate::control_view::TrainControl;
use crate::geometry::Compass;
use crate::hardware::setup::hub_setups_of_layout;
use crate::hardware::{DownloadProgress, HubCommand, HubFailure, HubState, HubStatus};
use crate::interaction::actions::Action;
use crate::interaction::request::{Pick, Request};
use crate::interaction::state::Hint;
use crate::interaction::world::InteractionEnvironment;
use crate::interaction::{Handle, Subject, SubjectKind};
use crate::layout::Layout;
use crate::primitives::{
    BlockDirection, BlockID, Facing, HubID, LogicalBlockID, SwitchID, TrainID, Turn,
};
use crate::session::SessionMode;
use crate::simulation::StrategyStatus;

/// What a subject is called, wherever one is named: its name, or for one of
/// a kind without names its kind and its ID as it reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SubjectTitle {
    Named(String),
    Unnamed { kind: SubjectKind, id: String },
}

/// A short flag that says of a subject what its title does not. Derived,
/// never stored. The UI has the words for each under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Mark {
    /// A train without a home.
    TrainNotPlaced,
    /// The strategy of every train with none of its own.
    StrategyDefault,
    HubScanning,
    HubConnecting,
    HubDownloading,
    HubStarting,
    HubConfiguring,
    HubReady,
    /// A hub that became disconnected unasked.
    HubFailed,
}

/// What a slot of a subject's status is the state of. The UI has the words
/// for each under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StatusLabel {
    BlockOccupancy,
    SwitchPosition,
    /// The leg a train is on.
    TrainLeg,
    /// The plan a train has.
    TrainPlan,
    /// The strategy a train follows.
    TrainStrategy,
    HubState,
    HubFailure,
}

/// A state as a status slot says it. The UI has the words for each under
/// its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StatusWord {
    BlockFree,
    /// A block held by the train that follows.
    BlockHeld,
    /// A train standing in the block that follows, or driving to it.
    TrainStanding,
    TrainDriving,
    /// A train bound for what follows, or for nothing.
    TrainBound,
    TrainUnbound,
    TrainStrategyNone,
    StrategyRunning,
    StrategyPaused,
    StrategyFailed,
    /// A running strategy whose train dwells where it arrived.
    StrategyDwelling,
}

/// A part of a status slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StatusPart {
    Word(StatusWord),
    /// A subject, shown as its panel handle.
    Subject(Subject),
    /// The heading a train has or is to have in the block before it.
    Heading(Compass),
    Turn(Turn),
    HubState(HubState),
    HubFailure(HubFailure),
}

/// One piece of a subject's status: what it is the state of, and that
/// state. Each slot says one thing whatever the others say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StatusSlot {
    pub label: StatusLabel,
    pub parts: Vec<StatusPart>,
}

/// What a panel says of a subject besides its fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SubjectDescription {
    pub title: SubjectTitle,
    pub marks: Vec<Mark>,
    pub status: Vec<StatusSlot>,
}

/// A subject as the inventory lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InventoryRow {
    pub subject: Subject,
    pub title: SubjectTitle,
    pub marks: Vec<Mark>,
}

/// The subjects of one kind as the inventory lists them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct InventorySection {
    pub kind: SubjectKind,
    /// The action that creates one, for a kind made from nothing. What is
    /// made of tracks is created from a selection.
    pub create: Option<Action>,
    /// Whether its rows show from the start: those of a kind made from
    /// nothing do, and blocks, which are few. The rest of what the track is
    /// made of is many.
    pub starts_unfolded: bool,
    pub rows: Vec<InventoryRow>,
}

/// A hub as the hub panel lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubPanelRow {
    pub hub: HubID,
    pub title: SubjectTitle,
    pub status: HubStatus,
    /// How far the download to it is, while one is written.
    pub download_progress: Option<DownloadProgress>,
    /// Whether connecting mode waits for it: it has a binding and is not
    /// ready.
    pub is_waited_for: bool,
    /// The hub command that prepares it, for a hub that is disconnected.
    pub prepare: Option<HubCommand>,
    /// The hub command that disconnects it, for a hub that is not.
    pub disconnect: Option<HubCommand>,
}

/// What connecting mode waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HubPanelWaiting {
    /// A hub it waits for is being prepared.
    ForHubs,
    /// Every hub it waits for is disconnected: nothing goes on until the
    /// user prepares one.
    ForUser,
}

/// The hub panel: every hub of the layout as hardware state has it, in
/// every mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubPanelView {
    pub hubs: Vec<HubPanelRow>,
    /// What connecting mode waits for, or `None` in another mode.
    pub waiting: Option<HubPanelWaiting>,
    /// Whether a hub has a failure.
    pub has_failed_hub: bool,
}

/// What a request asks. The UI has the words for each under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PromptLabel {
    TrackMove,
    PortalAdd,
    DestinationBlocksAdd,
    StrategyStopsAdd,
}

/// What a request asks about a train. The UI has the words for each under
/// its name, with the train's place in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TrainPromptLabel {
    /// Where the train stands, set in edit mode or while control runs.
    TrainRelocate,
    TrainSend,
    TrainHome,
}

/// What a request asks, as a panel or the status bar says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RequestPrompt {
    Named(PromptLabel),
    ForTrain(TrainPromptLabel, SubjectTitle),
}

/// What a hint says where it has words of its own. The UI has the words for
/// each under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HintLabel {
    /// A drag lays track, or selects tracks.
    Stroke,
    Select,
    /// A drag carries a train to send it, to set its home, or to say where
    /// it stands.
    CarrySend,
    CarryHome,
    CarryRelocate,
    /// Where track is laid on from, and a slot it may be laid from.
    Grip,
    Slot,
}

/// A hint as the status bar says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HintWording {
    Named(HintLabel),
    Prompt(RequestPrompt),
    /// A control for the action: what it is called, its key and why it
    /// cannot be had.
    Action(Action),
    /// A subject, by what it is called.
    Title(SubjectTitle),
    /// The home of the train so called.
    HomeOf(SubjectTitle),
}

/// What a request asks.
pub fn request_prompt(layout: &Layout, request: &Request) -> RequestPrompt {
    let for_train =
        |label, train| RequestPrompt::ForTrain(label, subject_title(layout, Subject::Train(train)));
    match *request {
        Request::Place(_) => RequestPrompt::Named(PromptLabel::TrackMove),
        Request::Pick(Pick::Relocate { train } | Pick::Put { train }) => {
            for_train(TrainPromptLabel::TrainRelocate, train)
        }
        Request::Pick(Pick::Send { train }) => for_train(TrainPromptLabel::TrainSend, train),
        Request::Pick(Pick::Home { train }) => for_train(TrainPromptLabel::TrainHome, train),
        Request::Pick(Pick::Portal { .. }) => RequestPrompt::Named(PromptLabel::PortalAdd),
        Request::Pick(Pick::DestinationBlock { .. }) => {
            RequestPrompt::Named(PromptLabel::DestinationBlocksAdd)
        }
        Request::Pick(Pick::StrategyStop { .. }) => {
            RequestPrompt::Named(PromptLabel::StrategyStopsAdd)
        }
    }
}

/// A hint as the status bar says it, or `None` for one there is nothing to
/// say of.
pub fn hint_wording(layout: &Layout, hint: &Hint) -> Option<HintWording> {
    let title = |subject| subject_title(layout, subject);
    Some(match hint {
        Hint::Request(request) => HintWording::Prompt(request_prompt(layout, request)),
        // The requests a drag of a train answers.
        Hint::Carry(Pick::Send { .. }) => HintWording::Named(HintLabel::CarrySend),
        Hint::Carry(Pick::Home { .. }) => HintWording::Named(HintLabel::CarryHome),
        Hint::Carry(Pick::Relocate { .. }) => HintWording::Named(HintLabel::CarryRelocate),
        Hint::Carry(_) => return None,
        Hint::Stroke => HintWording::Named(HintLabel::Stroke),
        Hint::Select => HintWording::Named(HintLabel::Select),
        Hint::Action(action) => HintWording::Action(*action),
        // Several subjects have no one name.
        Hint::Subjects(subjects) => match subjects[..] {
            [subject] => HintWording::Title(title(subject)),
            _ => return None,
        },
        Hint::Handle(Handle::HomeRing(train)) => HintWording::HomeOf(title(Subject::Train(*train))),
        // What a drag lays track from says so: it is no more than that. A
        // slot says how it comes to be that.
        Hint::Handle(Handle::TrackGrip(_) | Handle::SlotGrip(_)) => {
            HintWording::Named(HintLabel::Grip)
        }
        Hint::Handle(Handle::Slot(_)) => HintWording::Named(HintLabel::Slot),
        Hint::Handle(handle) => HintWording::Title(title(handle.subject())),
    })
}

/// The name of a subject of a named kind, or `None` for one of another kind
/// or one the layout lacks.
pub fn subject_name(layout: &Layout, subject: Subject) -> Option<&str> {
    Some(match subject {
        Subject::Block(block) => &layout.blocks.get(&block)?.name,
        Subject::Train(train) => &layout.trains.get(&train)?.name,
        Subject::Destination(destination) => &layout.destinations.get(&destination)?.name,
        Subject::Strategy(strategy) => &layout.strategies.get(&strategy)?.name,
        Subject::Hub(hub) => &layout.hubs.get(&hub)?.name,
        Subject::PulseMotor(pulse_motor) => &layout.pulse_motors.get(&pulse_motor)?.name,
        Subject::Track(_)
        | Subject::Connection(_)
        | Subject::Switch(_)
        | Subject::OpenEnd(_)
        | Subject::Marker(_)
        | Subject::Slot(_) => return None,
    })
}

/// What a subject is called. An empty name names nothing: the subject is
/// then called as one without a name.
pub fn subject_title(layout: &Layout, subject: Subject) -> SubjectTitle {
    match subject_name(layout, subject) {
        Some(name) if !name.is_empty() => SubjectTitle::Named(name.to_string()),
        _ => SubjectTitle::Unnamed {
            kind: subject.kind(),
            id: id_as_it_reads(subject),
        },
    }
}

/// A subject's ID as it reads: every kind's in a form of its own, so that
/// with the name of the kind before it it names the subject.
fn id_as_it_reads(subject: Subject) -> String {
    match subject {
        Subject::Block(block) => block.to_string(),
        Subject::Track(track) | Subject::Marker(track) => track.to_string(),
        Subject::Connection(connection) => {
            format!("{}..{}", connection.track_a.track, connection.track_b.track)
        }
        Subject::Switch(switch) => switch.to_string(),
        Subject::OpenEnd(end) => format!("{}>{:?}", end.track, end.direction),
        Subject::Train(train) => train.0.to_string(),
        Subject::Destination(destination) => destination.0.to_string(),
        Subject::Strategy(strategy) => strategy.0.to_string(),
        Subject::Hub(hub) => hub.0.to_string(),
        Subject::PulseMotor(pulse_motor) => pulse_motor.0.to_string(),
        Subject::Slot(slot) => {
            let cell = slot.cell;
            format!("{},{},{}|{:?}", cell.x, cell.y, cell.l, slot.side)
        }
    }
}

/// The kinds the inventory lists, in the order of its sections.
const LISTED_KINDS: [SubjectKind; 10] = [
    SubjectKind::Train,
    SubjectKind::Destination,
    SubjectKind::Strategy,
    SubjectKind::Hub,
    SubjectKind::PulseMotor,
    SubjectKind::Block,
    SubjectKind::Marker,
    SubjectKind::Switch,
    SubjectKind::Connection,
    SubjectKind::Track,
];

impl InteractionEnvironment<'_> {
    /// What a panel says of a subject besides its fields.
    pub fn description(&self, subject: Subject) -> SubjectDescription {
        SubjectDescription {
            title: subject_title(self.world.layout, subject),
            marks: self.marks(subject),
            status: self.status(subject),
        }
    }

    /// The inventory: every listed kind a section, with the subjects of
    /// the kind the layout has.
    pub fn inventory(&self) -> Vec<InventorySection> {
        let layout = self.world.layout;
        let section = |kind: SubjectKind| {
            let create = match kind {
                SubjectKind::Train => Some(Action::TrainAdd),
                SubjectKind::Destination => Some(Action::DestinationAdd),
                SubjectKind::Strategy => Some(Action::StrategyAdd),
                SubjectKind::Hub => Some(Action::HubAdd),
                SubjectKind::PulseMotor => Some(Action::PulseMotorAdd),
                _ => None,
            };
            let row = |subject: Subject| InventoryRow {
                subject,
                title: subject_title(layout, subject),
                marks: self.marks(subject),
            };
            InventorySection {
                kind,
                create,
                starts_unfolded: create.is_some() || kind == SubjectKind::Block,
                rows: self.subjects_of_kind(kind).into_iter().map(row).collect(),
            }
        };
        LISTED_KINDS.into_iter().map(section).collect()
    }

    /// The hub panel as things stand.
    pub fn hub_panel_view(&self) -> HubPanelView {
        let world = &self.world;
        let connecting = world.mode == SessionMode::Connecting;
        let command = |command: HubCommand| world.has_transport.then_some(command);
        let hubs: Vec<HubPanelRow> = hub_setups_of_layout(world.layout)
            .into_iter()
            .map(|(hub, setup)| {
                let status = world.hardware_state.hub_status(hub);
                let disconnected = status.state == HubState::Disconnected;
                let ready = status.state == HubState::Ready;
                let prepare = command(HubCommand::Connect { hub });
                let disconnect = command(HubCommand::Disconnect { hub });
                HubPanelRow {
                    hub,
                    title: subject_title(world.layout, Subject::Hub(hub)),
                    status,
                    download_progress: world.hardware_state.download_progress.get(&hub).copied(),
                    is_waited_for: connecting && setup.has_binding && !ready,
                    prepare: prepare.filter(|_| disconnected),
                    disconnect: disconnect.filter(|_| !disconnected),
                }
            })
            .collect();
        let waited_for = || hubs.iter().filter(|row| row.is_waited_for);
        let waiting = connecting.then(|| {
            if waited_for().any(|row| row.status.state != HubState::Disconnected) {
                HubPanelWaiting::ForHubs
            } else {
                HubPanelWaiting::ForUser
            }
        });
        let has_failed_hub = hubs.iter().any(|row| row.status.failure.is_some());
        HubPanelView {
            hubs,
            waiting,
            has_failed_hub,
        }
    }

    /// The subjects of a kind the layout has, for a kind the inventory
    /// lists.
    fn subjects_of_kind(&self, kind: SubjectKind) -> Vec<Subject> {
        let layout = self.world.layout;
        match kind {
            SubjectKind::Train => layout.trains.keys().copied().map(Subject::Train).collect(),
            SubjectKind::Destination => {
                let destinations = layout.destinations.keys().copied();
                destinations.map(Subject::Destination).collect()
            }
            SubjectKind::Strategy => {
                let strategies = layout.strategies.keys().copied();
                strategies.map(Subject::Strategy).collect()
            }
            SubjectKind::Hub => layout.hubs.keys().copied().map(Subject::Hub).collect(),
            SubjectKind::PulseMotor => {
                let pulse_motors = layout.pulse_motors.keys().copied();
                pulse_motors.map(Subject::PulseMotor).collect()
            }
            SubjectKind::Block => layout.blocks.keys().copied().map(Subject::Block).collect(),
            SubjectKind::Marker => layout
                .markers
                .keys()
                .copied()
                .map(Subject::Marker)
                .collect(),
            SubjectKind::Switch => layout
                .switches
                .keys()
                .copied()
                .map(Subject::Switch)
                .collect(),
            SubjectKind::Connection => layout.portals().map(Subject::Connection).collect(),
            SubjectKind::Track => layout.tracks.iter().copied().map(Subject::Track).collect(),
            SubjectKind::OpenEnd | SubjectKind::Slot => Vec::new(),
        }
    }

    /// The marks of a subject.
    pub fn marks(&self, subject: Subject) -> Vec<Mark> {
        let layout = self.world.layout;
        let mark = match subject {
            Subject::Train(train) => {
                let placed = layout
                    .trains
                    .get(&train)
                    .is_some_and(|data| data.home.is_some());
                (!placed).then_some(Mark::TrainNotPlaced)
            }
            Subject::Strategy(strategy) => {
                (layout.default_strategy == Some(strategy)).then_some(Mark::StrategyDefault)
            }
            Subject::Hub(hub) => {
                let status = self.world.hardware_state.hub_status(hub);
                match (status.failure, status.state) {
                    (Some(_), _) => Some(Mark::HubFailed),
                    // Nothing of one that was never connected.
                    (None, HubState::Disconnected) => None,
                    (None, HubState::Scanning) => Some(Mark::HubScanning),
                    (None, HubState::Connecting) => Some(Mark::HubConnecting),
                    (None, HubState::Downloading) => Some(Mark::HubDownloading),
                    (None, HubState::Starting) => Some(Mark::HubStarting),
                    (None, HubState::Configuring) => Some(Mark::HubConfiguring),
                    (None, HubState::Ready) => Some(Mark::HubReady),
                }
            }
            _ => None,
        };
        mark.into_iter().collect()
    }

    /// What control state or hardware state says of a subject. Of control
    /// state there is nothing to say unless control runs.
    pub fn status(&self, subject: Subject) -> Vec<StatusSlot> {
        match subject {
            Subject::Hub(hub) => self.hub_status(hub),
            _ if !self.world.control_runs() => Vec::new(),
            Subject::Block(block) => self.block_status(block),
            Subject::Switch(switch) => self.switch_status(switch),
            Subject::Train(train) => self.train_status(train),
            _ => Vec::new(),
        }
    }

    /// A hub's status as hardware state has it, in every mode: how far it
    /// is toward being ready, and why it became disconnected where it did
    /// unasked.
    fn hub_status(&self, hub: HubID) -> Vec<StatusSlot> {
        let status = self.world.hardware_state.hub_status(hub);
        let connection = StatusSlot {
            label: StatusLabel::HubState,
            parts: vec![StatusPart::HubState(status.state)],
        };
        let failure = status.failure.map(|failure| StatusSlot {
            label: StatusLabel::HubFailure,
            parts: vec![StatusPart::HubFailure(failure)],
        });
        std::iter::once(connection).chain(failure).collect()
    }

    fn block_status(&self, block: BlockID) -> Vec<StatusSlot> {
        let view = self.world.layout.control_view(self.world.control_state);
        let Some(found) = view.blocks.iter().find(|one| one.id == block) else {
            return Vec::new();
        };
        let parts = match found.held_by {
            None => vec![StatusPart::Word(StatusWord::BlockFree)],
            Some(train) => vec![
                StatusPart::Word(StatusWord::BlockHeld),
                StatusPart::Subject(Subject::Train(train)),
            ],
        };
        vec![StatusSlot {
            label: StatusLabel::BlockOccupancy,
            parts,
        }]
    }

    fn switch_status(&self, switch: SwitchID) -> Vec<StatusSlot> {
        let view = self.world.layout.control_view(self.world.control_state);
        let found = view.switches.iter().find(|one| one.id == switch);
        let slot = found.map(|found| StatusSlot {
            label: StatusLabel::SwitchPosition,
            parts: vec![StatusPart::Turn(found.turn)],
        });
        slot.into_iter().collect()
    }

    /// A train's status, a slot for each thing that has a state of its
    /// own: the leg it is on, the plan it has and the strategy it follows.
    /// Every slot shows whatever its state is, the lack of a plan or a
    /// strategy too.
    fn train_status(&self, train: TrainID) -> Vec<StatusSlot> {
        let layout = self.world.layout;
        let view = layout.control_view(self.world.control_state);
        let Some(control) = view.trains.iter().find(|one| one.id == train) else {
            return Vec::new();
        };
        let word = StatusPart::Word;
        let leg = match control.leg_to {
            Some(leg_to) if control.driving => (StatusWord::TrainDriving, leg_to),
            _ => (StatusWord::TrainStanding, control.position),
        };
        let leg_parts = std::iter::once(word(leg.0)).chain(self.standing_in(leg.1));
        let plan_parts = match &control.destination {
            Some(_) => std::iter::once(word(StatusWord::TrainBound))
                .chain(self.bound_for(control))
                .collect(),
            None => vec![word(StatusWord::TrainUnbound)],
        };
        // The strategy it follows: its own, or else the layout's default.
        let own = layout.trains.get(&train).and_then(|data| data.strategy);
        let strategy = own.or(layout.default_strategy);
        let strategy_parts = match strategy {
            Some(strategy) if control.has_strategy => {
                let state = match control.strategy_status {
                    StrategyStatus::Running if control.dwells_until.is_some() => {
                        StatusWord::StrategyDwelling
                    }
                    StrategyStatus::Running => StatusWord::StrategyRunning,
                    StrategyStatus::Failed => StatusWord::StrategyFailed,
                    StrategyStatus::Paused => StatusWord::StrategyPaused,
                };
                vec![
                    StatusPart::Subject(Subject::Strategy(strategy)),
                    word(state),
                ]
            }
            _ => vec![word(StatusWord::TrainStrategyNone)],
        };
        let slot = |label, parts| StatusSlot { label, parts };
        vec![
            slot(StatusLabel::TrainLeg, leg_parts.collect()),
            slot(StatusLabel::TrainPlan, plan_parts),
            slot(StatusLabel::TrainStrategy, strategy_parts),
        ]
    }

    /// A block, with the heading a train has or is to have there where one
    /// is known.
    fn block_with_heading(
        &self,
        block: BlockID,
        heading: Option<BlockDirection>,
    ) -> Vec<StatusPart> {
        let headings = self.world.layout.headings(block);
        let compass = heading
            .zip(headings)
            .map(|(heading, headings)| match heading {
                BlockDirection::Aligned => headings.aligned,
                BlockDirection::Against => headings.against,
            });
        let block = StatusPart::Subject(Subject::Block(block));
        std::iter::once(block)
            .chain(compass.map(StatusPart::Heading))
            .collect()
    }

    /// The block a train stands in or drives to, with its heading there:
    /// the direction it would travel there facing forward.
    fn standing_in(&self, logical_block: LogicalBlockID) -> Vec<StatusPart> {
        let aligned = logical_block.direction == BlockDirection::Aligned;
        let forward = logical_block.facing == Facing::Forward;
        let heading = if aligned == forward {
            BlockDirection::Aligned
        } else {
            BlockDirection::Against
        };
        self.block_with_heading(logical_block.block, Some(heading))
    }

    /// Where a train is bound for: the destination its plan serves, or the
    /// blocks it was sent to directly.
    fn bound_for(&self, control: &TrainControl) -> Vec<StatusPart> {
        if let Some(destination) = control.destination_source {
            return vec![StatusPart::Subject(Subject::Destination(destination))];
        }
        let blocks = control.destination.iter().flatten();
        let blocks: Vec<(&BlockID, &Option<BlockDirection>)> = blocks.collect();
        match blocks[..] {
            [(&block, &heading)] => self.block_with_heading(block, heading),
            _ => {
                let block =
                    |&(&block, _): &(&BlockID, _)| StatusPart::Subject(Subject::Block(block));
                blocks.iter().map(block).collect()
            }
        }
    }
}
