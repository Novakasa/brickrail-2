//! What a panel says of a subject besides its fields: what it is called,
//! its marks and its status, and the subjects the inventory lists. And
//! what a request asks and a hint says, each named for the UI to put in
//! words. See "The inspector", "The inventory" and "Hints" in
//! `docs/design/interaction.md`.

use serde::{Deserialize, Serialize};

use crate::control_view::TrainControl;
use crate::geometry::Compass;
use crate::hardware::setup::hub_setups_of_layout;
use crate::hardware::{HubFailure, HubState};
use crate::interaction::actions::{Action, ActionOffer};
use crate::interaction::request::{Pick, Request};
use crate::interaction::state::Hint;
use crate::interaction::world::InteractionEnvironment;
use crate::interaction::{Handle, Subject, SubjectKind};
use crate::layout::Layout;
use crate::primitives::{
    BlockDirection, BlockID, Facing, HubID, LogicalBlockID, PulseMotorID, PulseState, SwitchID,
    TrainID, Turn,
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
    PulseMotorState,
    /// Whether a committed leg holds a pulse motor.
    PulseMotorHold,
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
    /// A switch without a position.
    SwitchNoPosition,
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
    /// A pulse motor in neither of its states.
    PulseMotorUnknown,
    PulseMotorFree,
    /// A pulse motor held by the train that follows.
    PulseMotorHeld,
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
    PulseState(PulseState),
    /// How far something that takes a while is: so much of so much done.
    Progress {
        done: u32,
        total: u32,
    },
}

/// One piece of a subject's status: what it is the state of, and that
/// state. Each slot says one thing whatever the others say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StatusSlot {
    pub label: StatusLabel,
    /// Whether it is something the user should see now, such as a hub's
    /// failure.
    pub needs_attention: bool,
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
    /// Whether its status has something the user should see now.
    pub needs_attention: bool,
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

/// What a panel shows of a subject besides its title and its fields: its
/// status and the actions offered for it. The inspector shows it of the
/// selected subject and the inventory of each subject it lists.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SubjectCard {
    pub subject: Subject,
    pub status: Vec<StatusSlot>,
    pub offers: Vec<ActionOffer>,
}

/// What connecting mode waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConnectingView {
    /// The hubs with a binding: the mode lasts until each is ready.
    pub hubs_with_binding: Vec<HubID>,
    /// Whether one of them is being prepared. With none, the mode waits
    /// for the user.
    pub is_hub_being_prepared: bool,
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

/// The kinds the inventory lists, in the order of its sections: those
/// with a status while control runs, then the rest.
const LISTED_KINDS: [SubjectKind; 10] = [
    SubjectKind::Train,
    SubjectKind::Hub,
    SubjectKind::PulseMotor,
    SubjectKind::Block,
    SubjectKind::Switch,
    SubjectKind::Destination,
    SubjectKind::Strategy,
    SubjectKind::Marker,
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
                needs_attention: self.needs_attention(subject),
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

    /// Whether a subject's status has something the user should see now,
    /// which is asked of every subject the inventory lists.
    pub fn needs_attention(&self, subject: Subject) -> bool {
        match subject {
            Subject::Hub(hub) => self.world.hardware_state.hub_status(hub).failure.is_some(),
            _ => false,
        }
    }

    /// What a panel shows of each of these subjects.
    pub fn subject_cards(&self, subjects: &[Subject]) -> Vec<SubjectCard> {
        let card = |&subject: &Subject| SubjectCard {
            subject,
            status: self.status(subject),
            offers: self.offers_for_subject(subject),
        };
        subjects.iter().map(card).collect()
    }

    /// What connecting mode waits for, or `None` in another mode.
    pub fn connecting_view(&self) -> Option<ConnectingView> {
        if self.world.mode != SessionMode::Connecting {
            return None;
        }
        let hubs_with_binding: Vec<HubID> = hub_setups_of_layout(self.world.layout)
            .into_iter()
            .filter(|(_, setup)| setup.has_binding)
            .map(|(hub, _)| hub)
            .collect();
        let is_hub_being_prepared = hubs_with_binding.iter().any(|&hub| {
            let state = self.world.hardware_state.hub_status(hub).state;
            !matches!(state, HubState::Disconnected | HubState::Ready)
        });
        Some(ConnectingView {
            hubs_with_binding,
            is_hub_being_prepared,
        })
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
            Subject::PulseMotor(pulse_motor) => self.pulse_motor_status(pulse_motor),
            _ => Vec::new(),
        }
    }

    /// A hub's status as hardware state has it, in every mode: how far it
    /// is toward being ready, and why it became disconnected where it did
    /// unasked.
    fn hub_status(&self, hub: HubID) -> Vec<StatusSlot> {
        let status = self.world.hardware_state.hub_status(hub);
        let download = self.world.hardware_state.download_progress.get(&hub);
        let progress = download.map(|progress| StatusPart::Progress {
            done: progress.accepted_write_count,
            total: progress.write_count,
        });
        let connection = StatusSlot {
            label: StatusLabel::HubState,
            needs_attention: false,
            parts: std::iter::once(StatusPart::HubState(status.state))
                .chain(progress)
                .collect(),
        };
        let failure = status.failure.map(|failure| StatusSlot {
            label: StatusLabel::HubFailure,
            needs_attention: true,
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
            needs_attention: false,
            parts,
        }]
    }

    fn switch_status(&self, switch: SwitchID) -> Vec<StatusSlot> {
        let view = self.world.layout.control_view(self.world.control_state);
        let found = view.switches.iter().find(|one| one.id == switch);
        let slot = found.map(|found| StatusSlot {
            label: StatusLabel::SwitchPosition,
            needs_attention: false,
            parts: vec![match found.turn {
                Some(turn) => StatusPart::Turn(turn),
                None => StatusPart::Word(StatusWord::SwitchNoPosition),
            }],
        });
        slot.into_iter().collect()
    }

    /// A pulse motor's status: the state it is in, and the train a
    /// committed leg of which holds it there.
    fn pulse_motor_status(&self, pulse_motor: PulseMotorID) -> Vec<StatusSlot> {
        let control_state = self.world.control_state;
        let state = match control_state.pulse_motor_states.get(&pulse_motor) {
            Some(&state) => StatusPart::PulseState(state),
            None => StatusPart::Word(StatusWord::PulseMotorUnknown),
        };
        let held = control_state.held_pulse_motor_states(self.world.layout);
        let hold = match held.get(&pulse_motor) {
            Some(&(_, train)) => vec![
                StatusPart::Word(StatusWord::PulseMotorHeld),
                StatusPart::Subject(Subject::Train(train)),
            ],
            None => vec![StatusPart::Word(StatusWord::PulseMotorFree)],
        };
        let slot = |label, parts| StatusSlot {
            label,
            needs_attention: false,
            parts,
        };
        vec![
            slot(StatusLabel::PulseMotorState, vec![state]),
            slot(StatusLabel::PulseMotorHold, hold),
        ]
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
        let slot = |label, parts| StatusSlot {
            label,
            needs_attention: false,
            parts,
        };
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
