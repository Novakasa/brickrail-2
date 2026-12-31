//! The fields of a subject: what of it the user sets in a panel, each with
//! its value, what it can be set to and the layout command an answer comes
//! to. See "Fields" in `docs/design/interaction.md`.

use serde::{Deserialize, Serialize};

use crate::editing::LayoutCommand;
use crate::geometry::{Compass, track_heading};
use crate::hardware::HubCommand;
use crate::interaction::descriptions::subject_name;
use crate::interaction::request::Pick;
use crate::interaction::world::{InteractionEnvironment, LayoutCommandRefusal, fresh};
use crate::interaction::{Subject, SubjectKind};
use crate::layout::block::BlockData;
use crate::layout::destination::Destination;
use crate::layout::hub::{Binding, HubData, PulseMotorData};
use crate::layout::marker::MarkerData;
use crate::layout::strategy::{Strategy, StrategyPolicy};
use crate::layout::switch::{BranchMapping, SwitchData};
use crate::layout::train::{TrainData, TrainMotor};
use crate::primitives::{
    BlockDirection, BlockID, DestinationID, DirectedTrackID, HubID, MarkerColor, Port,
    PulseMotorID, PulseState, StrategyID, SwitchID, TrackConnectionID, TrackDirection, TrackID,
    TrainID, TrainSpeed, Turn,
};
use crate::time::Duration;

/// A field of a pulse motor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PulseMotorField {
    /// The hub it is plugged into.
    Hub,
    /// The port of its hub it is plugged into.
    Port,
    Inverted,
    PulseLength,
    PulseStrength,
}

/// A field of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum BlockField {
    /// Which way round a train may wait in it.
    Waiting,
    /// Whether a train may reverse in it.
    Reversing,
    /// The speed of a train that passes through, travelling this way.
    PassthroughSpeed(BlockDirection),
}

/// Which way round a train may wait in a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum BlockWaiting {
    Either,
    /// Only with this heading.
    Only(BlockDirection),
    Neither,
}

/// A part of a train's speed configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SpeedPart {
    Slow,
    Cruise,
    Fast,
    Acceleration,
    Deceleration,
}

/// A field of a train.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TrainField {
    Strategy,
    Home,
    /// The hub its sensor is plugged into, and the port of that hub.
    SensorHub,
    SensorPort,
    Motors,
    Speeds,
    Speed(SpeedPart),
}

/// A motor of a train as a row, or a field of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TrainMotorField {
    Row,
    Hub,
    Port,
    Inverted,
}

/// A field of a strategy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StrategyField {
    Kind,
    Dwell,
    Seed,
    /// The destinations its policy names.
    Stops,
}

/// The kinds of policy a strategy can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StrategyKind {
    Schedule,
    Random,
}

/// Where a field or a row of a subject is. The UI reads nothing from it: it
/// hands it back with an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldAddress {
    /// The name of a subject of a named kind.
    Name {
        subject: Subject,
    },
    /// Which ways trains may travel along a track.
    TrackTravel {
        track: TrackID,
    },
    /// The colour of the marker on a track.
    MarkerColor {
        track: TrackID,
    },
    Block {
        block: BlockID,
        field: BlockField,
    },
    Train {
        train: TrainID,
        field: TrainField,
    },
    /// One of a train's motors, by its place among them.
    TrainMotor {
        train: TrainID,
        motor_number: usize,
        field: TrainMotorField,
    },
    /// The blocks a destination names.
    DestinationBlocks {
        destination: DestinationID,
    },
    /// One block a destination names, and the way it is reached.
    DestinationBlock {
        destination: DestinationID,
        block: BlockID,
    },
    Strategy {
        strategy: StrategyID,
        field: StrategyField,
    },
    /// One of the destinations a strategy's policy names, by its place
    /// among them.
    StrategyStop {
        strategy: StrategyID,
        stop_number: usize,
    },
    /// The name of a hub, as one of those discovery has heard.
    HubDiscoveredName {
        hub: HubID,
    },
    /// The discovery a hub takes its name from.
    HubDiscovery {
        hub: HubID,
    },
    PulseMotor {
        pulse_motor: PulseMotorID,
        field: PulseMotorField,
    },
    /// The pulse motor slots of a switch.
    SwitchSlots {
        switch: SwitchID,
    },
    /// One pulse motor slot of a switch, and the pulse motor in it.
    SwitchSlot {
        switch: SwitchID,
        slot_number: usize,
    },
    /// The mappings of a switch's branches.
    SwitchBranchMappings {
        switch: SwitchID,
    },
    /// The states of a switch's slots for one of its branches.
    SwitchBranch {
        switch: SwitchID,
        branch: TrackConnectionID,
    },
    /// The state of one slot of a switch for one of its branches.
    SwitchBranchSlot {
        switch: SwitchID,
        branch: TrackConnectionID,
        slot_number: usize,
    },
}

/// Which ways trains may travel along a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TrackTravel {
    Both,
    /// Only the way that travels the track in this direction.
    Only(TrackDirection),
    Neither,
}

/// What a choice field can be set to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldChoice {
    TrackTravel(TrackTravel),
    MarkerColor(MarkerColor),
    BlockWaiting(BlockWaiting),
    TrainSpeed(TrainSpeed),
    /// The heading a destination's block is reached with, or any.
    DestinationWay(Option<BlockDirection>),
    StrategyKind(StrategyKind),
    /// A state of a pulse motor, or none.
    PulseState(Option<PulseState>),
    Port(Port),
    /// The Bluetooth name of a hub that discovery has heard.
    DiscoveredHubName(String),
}

/// Something a row, a list or a reference offers to do besides setting its
/// fields. The UI has the words for it under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RowAction {
    /// An empty pulse motor slot takes a new pulse motor, named after its
    /// switch and the slot.
    PulseMotorCreate,
    /// A train takes one more motor, plugged in nowhere.
    TrainMotorAdd,
    /// A part plugged into no hub takes a new hub, named as any new hub is.
    HubCreate,
    /// A switch that has fewer pulse motor slots than its branches need
    /// takes empty ones for the rest, and each of its branches a mapping.
    SwitchPulseMotorSlotsCreate,
    /// A switch takes one more pulse motor slot, empty, beside those it
    /// has.
    SwitchPulseMotorSlotAdd,
    /// The hubs that advertise are discovered, for a hub to take its name
    /// from.
    HubsDiscover,
}

/// What the user gives at a field address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldAnswer {
    /// A text field takes what was typed.
    Text(String),
    /// A toggle is set on or off.
    Toggle(bool),
    /// A reference names this subject, or nothing.
    Name(Option<Subject>),
    /// A choice takes this option.
    Choose(FieldChoice),
    /// A list takes one more row, for this subject.
    AddRow(Subject),
    /// A row is taken out of its list.
    RemoveRow,
    /// A row changes places with the one before it, or the one after.
    MoveRowUp,
    MoveRowDown,
    /// Every row of a list that names this subject lets go of it.
    LetGoOf(Subject),
    /// A row, a list or a reference does what it offers.
    Run(RowAction),
}

/// What a field or one of its options is called. The UI has the words for
/// each under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldLabel {
    Name,
    TrackTravel,
    TrackTravelBoth,
    TrackTravelNeither,
    MarkerColor,
    /// The marker that matches every colour.
    MarkerColorAny,
    MarkerColorRed,
    MarkerColorYellow,
    MarkerColorGreen,
    MarkerColorBlue,
    MarkerColorCyan,
    MarkerColorWhite,
    MarkerColorBlack,
    BlockWaiting,
    BlockWaitingEither,
    BlockWaitingNever,
    BlockReversing,
    SpeedSlow,
    SpeedCruise,
    SpeedFast,
    TrainStrategy,
    /// A train with no strategy of its own.
    TrainStrategyNone,
    TrainHome,
    TrainHomeNone,
    TrainSensorHub,
    TrainSensorPort,
    TrainMotors,
    TrainSpeeds,
    TrainSpeedSlow,
    TrainSpeedCruise,
    TrainSpeedFast,
    TrainAcceleration,
    TrainDeceleration,
    DestinationBlocks,
    DestinationBlocksAdd,
    /// A destination's block reached any way round.
    DestinationWayAny,
    StrategyKind,
    StrategyKindSchedule,
    StrategyKindRandom,
    StrategyDwell,
    StrategySeed,
    /// The destinations of a schedule, and those of a random policy.
    StrategyStops,
    StrategyDestinations,
    StrategyStopsAdd,
    StrategyDestinationsAdd,
    /// Why nothing can be added: the layout has no destination, or the
    /// policy names every one already.
    StrategyStopsAddNone,
    StrategyDestinationsAddAll,
    /// Adding by picking a block, and what that does.
    StrategyStopsAddBlock,
    StrategyDestinationsAddBlock,
    StrategyStopsAddBlockHint,
    SwitchPulseMotorSlots,
    /// The pulse motor in a slot of a switch.
    SwitchSlotPulseMotor,
    /// A slot of a switch that holds no pulse motor.
    SwitchSlotEmpty,
    SwitchBranchMappings,
    /// The states of a switch's slots for the branch that leads straight
    /// on, and for those that turn off.
    SwitchBranchStraight,
    SwitchBranchLeft,
    SwitchBranchRight,
    PulseStateNone,
    PulseStateA,
    PulseStateB,
    /// The hub a part is plugged into.
    BindingHub,
    /// The port of its hub a part is plugged into.
    BindingPort,
    /// A part that is plugged into no hub.
    BindingNone,
    MotorInverted,
    PulseMotorPulseLength,
    PulseMotorPulseStrength,
    HubDiscoveredName,
}

/// What a field or one of its options is called after a heading. The UI
/// has the words for each under its name, with the heading's place in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HeadingLabel {
    /// Trains travel along a track only with this heading.
    TrackTravelOnly,
    /// A destination's block reached with this heading.
    DestinationWayFacing,
    /// A train may wait in a block only with this heading.
    BlockWaitingFacing,
    /// The speed of a train that passes through a block with this heading.
    BlockPassthroughSpeed,
}

/// What a row is called after its number among the rows. The UI has the
/// words for each under its name, with the number's place in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum NumberedLabel {
    TrainMotorTitle,
}

/// What a field or an option of a choice is called: a name the UI has the
/// words for, one with a heading or a number in them, or the user's own data
/// as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Label {
    Named(FieldLabel),
    Heading(HeadingLabel, Compass),
    Numbered(NumberedLabel, usize),
    Verbatim(String),
}

/// An option of a choice field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChoiceOption {
    pub choice: FieldChoice,
    pub label: Label,
    /// Why the field cannot be set to it as things stand, or `None`.
    pub refusal: Option<LayoutCommandRefusal>,
}

/// A subject a reference field can name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ReferenceCandidate {
    pub subject: Subject,
    /// Why the field cannot name it as things stand, or `None`.
    pub refusal: Option<LayoutCommandRefusal>,
}

/// The pick request that sets a reference on the canvas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PickOffer {
    pub pick: Pick,
    /// What the control that starts it is called, where the pick is not of
    /// the kind of subject the field names.
    pub label: Option<FieldLabel>,
    /// What the pick does, where its label cannot say all of it.
    pub hint: Option<FieldLabel>,
}

/// A row of a list field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RowView {
    pub address: FieldAddress,
    /// What the row is called, where its fields do not say it.
    pub title: Option<Label>,
    pub fields: Vec<FieldView>,
    /// Whether the row can be taken out of its list.
    pub removable: bool,
    /// Whether it can change places with the row before it, and with the
    /// one after.
    pub movable_up: bool,
    pub movable_down: bool,
    /// What the row offers to do as things stand.
    pub actions: Vec<RowAction>,
}

/// What a field holds and can be set to, by its kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldContent {
    /// What the user types. The core reads the answer: one it cannot
    /// read comes to no command.
    Text {
        value: String,
    },
    /// A whole number from nothing to `most`, where the value can by its
    /// nature go no further: typed, or slid to. It is answered as a text
    /// is.
    BoundedNumber {
        value: u8,
        most: u8,
    },
    Toggle {
        on: bool,
    },
    /// One of a few options, or none of them yet.
    Choice {
        chosen: Option<FieldChoice>,
        options: Vec<ChoiceOption>,
    },
    /// Another subject, or none.
    Reference {
        of: SubjectKind,
        names: Option<Subject>,
        /// The subject that stands in while it names nothing.
        fallback: Option<Subject>,
        /// What naming nothing is called.
        none: Option<FieldLabel>,
        /// Whether it can be set to name nothing.
        optional: bool,
        candidates: Vec<ReferenceCandidate>,
        /// Why it has no candidates, where it may have none.
        unavailable: Option<FieldLabel>,
        pick: Option<PickOffer>,
        /// What the reference offers to do as things stand, answered at its
        /// address.
        actions: Vec<RowAction>,
    },
    /// Another subject that the field shows and does not set, or none.
    Shown {
        of: SubjectKind,
        names: Option<Subject>,
        none: Option<FieldLabel>,
    },
    /// Something the field does when asked, and holds no value of: what a
    /// subject offers that is no layout command, at the field it serves.
    /// It is answered at the field's address.
    Operation {
        action: RowAction,
        /// Whether what it asks for is under way and not yet there.
        is_under_way: bool,
    },
    List {
        rows: Vec<RowView>,
        /// The field that adds a row once it is answered: a reference at
        /// the list's address, which takes the subject as a row to add.
        add: Option<Box<FieldView>>,
        /// What the list offers to do as things stand, answered at its
        /// address.
        actions: Vec<RowAction>,
    },
    /// Fields that belong together and show as one.
    Group {
        fields: Vec<FieldView>,
    },
}

/// A field of a subject as a panel shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FieldView {
    /// What the field is called, where its place does not say it.
    pub label: Option<Label>,
    pub address: FieldAddress,
    pub content: FieldContent,
}

impl InteractionEnvironment<'_> {
    /// The fields of a subject, in the order a panel shows them: its name,
    /// where its kind is a named one, then those of its kind.
    pub fn fields(&self, subject: Subject) -> Vec<FieldView> {
        let name_field = subject_name(self.world.layout, subject).map(|name| FieldView {
            label: Some(Label::Named(FieldLabel::Name)),
            address: FieldAddress::Name { subject },
            content: FieldContent::Text {
                value: name.to_string(),
            },
        });
        let mut fields: Vec<FieldView> = name_field.into_iter().collect();
        fields.extend(self.fields_of_kind(subject));
        fields
    }

    /// The command that gives a subject of a named kind another name.
    fn rename_command(&self, subject: Subject, name: String) -> Option<LayoutCommand> {
        let layout = self.world.layout;
        Some(match subject {
            Subject::Block(block) => {
                let data = layout.blocks.get(&block)?.clone();
                let data = BlockData { name, ..data };
                LayoutCommand::SetBlock { block, data }
            }
            Subject::Train(train) => {
                let data = layout.trains.get(&train)?.clone();
                set_train(train, TrainData { name, ..data })
            }
            Subject::Destination(destination) => {
                let data = layout.destinations.get(&destination)?.clone();
                set_destination(destination, Destination { name, ..data })
            }
            Subject::Strategy(strategy) => {
                let data = layout.strategies.get(&strategy)?.clone();
                let data = Some(Strategy { name, ..data });
                LayoutCommand::SetStrategy { strategy, data }
            }
            Subject::Hub(hub) => {
                layout.hubs.get(&hub)?;
                let data = Some(HubData { name });
                LayoutCommand::SetHub { hub, data }
            }
            Subject::PulseMotor(pulse_motor) => {
                let data = layout.pulse_motors.get(&pulse_motor)?.clone();
                let data = Some(PulseMotorData { name, ..data });
                LayoutCommand::SetPulseMotor { pulse_motor, data }
            }
            Subject::Track(_)
            | Subject::Connection(_)
            | Subject::Switch(_)
            | Subject::OpenEnd(_)
            | Subject::Marker(_)
            | Subject::Slot(_) => return None,
        })
    }

    /// The fields a subject has by its kind.
    fn fields_of_kind(&self, subject: Subject) -> Vec<FieldView> {
        match subject {
            Subject::Track(track) => self.track_fields(track),
            Subject::Marker(track) => self.marker_fields(track),
            Subject::Block(block) => self.block_fields(block),
            Subject::Train(train) => self.train_fields(train),
            Subject::Destination(destination) => self.destination_fields(destination),
            Subject::Strategy(strategy) => self.strategy_fields(strategy),
            Subject::Switch(switch) => self.switch_fields(switch),
            Subject::Hub(hub) => self.hub_fields(hub),
            Subject::PulseMotor(pulse_motor) => self.pulse_motor_fields(pulse_motor),
            Subject::Connection(_) | Subject::OpenEnd(_) | Subject::Slot(_) => Vec::new(),
        }
    }

    /// The hub command an answer at a field address comes to, or `None`
    /// where the address takes no such answer.
    pub fn field_hub_command(
        &self,
        address: FieldAddress,
        answer: FieldAnswer,
    ) -> Option<HubCommand> {
        match (address, answer) {
            (FieldAddress::HubDiscovery { hub }, FieldAnswer::Run(RowAction::HubsDiscover)) => {
                let known = self.world.layout.hubs.contains_key(&hub);
                (known && self.world.has_transport).then_some(HubCommand::DiscoverHubs)
            }
            _ => None,
        }
    }

    /// The layout command an answer at a field address comes to, or `None`
    /// where the address takes no such answer.
    pub fn field_command(
        &self,
        address: FieldAddress,
        answer: FieldAnswer,
    ) -> Option<LayoutCommand> {
        match address {
            // A name is never empty.
            FieldAddress::Name { subject } => {
                let FieldAnswer::Text(typed) = answer else {
                    return None;
                };
                let name = typed.trim();
                let name = (!name.is_empty()).then(|| name.to_string())?;
                self.rename_command(subject, name)
            }
            FieldAddress::TrackTravel { track } => {
                let FieldAnswer::Choose(FieldChoice::TrackTravel(travel)) = answer else {
                    return None;
                };
                self.world.layout.tracks.get(&track)?;
                let both = [TrackDirection::First, TrackDirection::Last];
                let directions = match travel {
                    TrackTravel::Both => Vec::new(),
                    TrackTravel::Only(allowed) => {
                        both.into_iter().filter(|&one| one != allowed).collect()
                    }
                    TrackTravel::Neither => both.to_vec(),
                };
                Some(LayoutCommand::SetProhibitedDirections { track, directions })
            }
            FieldAddress::MarkerColor { track } => {
                let FieldAnswer::Choose(FieldChoice::MarkerColor(color)) = answer else {
                    return None;
                };
                self.world.layout.markers.get(&track)?;
                let marker = Some(MarkerData { color });
                Some(LayoutCommand::SetMarker { track, marker })
            }
            FieldAddress::Block { block, field } => {
                let mut data = self.world.layout.blocks.get(&block)?.clone();
                match (field, answer) {
                    (
                        BlockField::Waiting,
                        FieldAnswer::Choose(FieldChoice::BlockWaiting(waiting)),
                    ) => {
                        // A train waits with every heading the block is not
                        // passthrough-only for.
                        let both = [BlockDirection::Aligned, BlockDirection::Against];
                        let waits = |heading: &BlockDirection| match waiting {
                            BlockWaiting::Either => true,
                            BlockWaiting::Only(only) => *heading == only,
                            BlockWaiting::Neither => false,
                        };
                        data.passthrough_only =
                            both.into_iter().filter(|one| !waits(one)).collect();
                    }
                    (BlockField::Reversing, FieldAnswer::Toggle(allowed)) => {
                        data.non_reversible = !allowed;
                    }
                    (
                        BlockField::PassthroughSpeed(direction),
                        FieldAnswer::Choose(FieldChoice::TrainSpeed(speed)),
                    ) => {
                        let configuration = match direction {
                            BlockDirection::Aligned => &mut data.aligned,
                            BlockDirection::Against => &mut data.against,
                        };
                        configuration.passthrough_speed = speed;
                    }
                    _ => return None,
                }
                Some(LayoutCommand::SetBlock { block, data })
            }
            FieldAddress::Train { train, field } => {
                let mut data = self.world.layout.trains.get(&train)?.clone();
                let hardware = &mut data.hardware;
                let mut hub_creation = None;
                match (field, answer) {
                    (TrainField::Strategy, FieldAnswer::Name(None)) => data.strategy = None,
                    (
                        TrainField::Strategy,
                        FieldAnswer::Name(Some(Subject::Strategy(strategy))),
                    ) => data.strategy = Some(strategy),
                    // A home is set by its pick alone.
                    (TrainField::Home, FieldAnswer::Name(None)) => data.home = None,
                    (TrainField::SensorHub, FieldAnswer::Name(hub)) => {
                        hardware.sensor_binding =
                            self.binding_to_hub(hardware.sensor_binding, hub)?;
                    }
                    (TrainField::SensorHub, FieldAnswer::Run(RowAction::HubCreate)) => {
                        let (binding, creation) =
                            self.binding_to_new_hub(hardware.sensor_binding)?;
                        hardware.sensor_binding = Some(binding);
                        hub_creation = Some(creation);
                    }
                    (TrainField::SensorPort, FieldAnswer::Choose(FieldChoice::Port(port))) => {
                        hardware.sensor_binding.as_mut()?.port = port;
                    }
                    (TrainField::Motors, FieldAnswer::Run(RowAction::TrainMotorAdd)) => {
                        hardware.motors.push(TrainMotor::default());
                    }
                    // A motor outlives its hub: it is unbound, not taken out.
                    (TrainField::Motors, FieldAnswer::LetGoOf(Subject::Hub(hub))) => {
                        let on_hub = |motor: &&mut TrainMotor| {
                            motor.binding.is_some_and(|binding| binding.hub == hub)
                        };
                        let mut bound = hardware.motors.iter_mut().filter(on_hub).peekable();
                        bound.peek()?;
                        bound.for_each(|motor| motor.binding = None);
                    }
                    (TrainField::Speed(part), FieldAnswer::Text(typed)) => {
                        let speeds = &mut hardware.speed_configuration;
                        let (speed, most) = match part {
                            SpeedPart::Slow => (&mut speeds.slow, 100),
                            SpeedPart::Cruise => (&mut speeds.cruise, 100),
                            SpeedPart::Fast => (&mut speeds.fast, 100),
                            SpeedPart::Acceleration => (&mut speeds.acceleration, 255),
                            SpeedPart::Deceleration => (&mut speeds.deceleration, 255),
                        };
                        *speed = whole_number(&typed, most)?;
                    }
                    _ => return None,
                }
                Some(with_creation_first(hub_creation, set_train(train, data)))
            }
            FieldAddress::TrainMotor {
                train,
                motor_number,
                field,
            } => {
                let mut data = self.world.layout.trains.get(&train)?.clone();
                let motors = &mut data.hardware.motors;
                let motor = motors.get_mut(motor_number)?;
                let mut hub_creation = None;
                match (field, answer) {
                    (TrainMotorField::Row, FieldAnswer::RemoveRow) => {
                        motors.remove(motor_number);
                    }
                    (TrainMotorField::Hub, FieldAnswer::Name(hub)) => {
                        motor.binding = self.binding_to_hub(motor.binding, hub)?;
                    }
                    (TrainMotorField::Hub, FieldAnswer::Run(RowAction::HubCreate)) => {
                        let (binding, creation) = self.binding_to_new_hub(motor.binding)?;
                        motor.binding = Some(binding);
                        hub_creation = Some(creation);
                    }
                    (TrainMotorField::Port, FieldAnswer::Choose(FieldChoice::Port(port))) => {
                        motor.binding.as_mut()?.port = port;
                    }
                    (TrainMotorField::Inverted, FieldAnswer::Toggle(inverted)) => {
                        motor.inverted = inverted;
                    }
                    _ => return None,
                }
                Some(with_creation_first(hub_creation, set_train(train, data)))
            }
            FieldAddress::DestinationBlocks { destination } => {
                let FieldAnswer::LetGoOf(Subject::Block(block)) = answer else {
                    return None;
                };
                let mut data = self.world.layout.destinations.get(&destination)?.clone();
                data.blocks.remove(&block)?;
                Some(set_destination(destination, data))
            }
            FieldAddress::DestinationBlock { destination, block } => {
                let mut data = self.world.layout.destinations.get(&destination)?.clone();
                let way = data.blocks.get_mut(&block)?;
                match answer {
                    FieldAnswer::Choose(FieldChoice::DestinationWay(chosen)) => *way = chosen,
                    FieldAnswer::RemoveRow => {
                        data.blocks.remove(&block);
                    }
                    _ => return None,
                }
                Some(set_destination(destination, data))
            }
            FieldAddress::Strategy { strategy, field } => {
                let data = self.world.layout.strategies.get(&strategy)?;
                let mut policy = PolicyParts::of(&data.policy);
                match (field, answer) {
                    (StrategyField::Kind, FieldAnswer::Choose(FieldChoice::StrategyKind(kind))) => {
                        policy.kind = kind;
                    }
                    (StrategyField::Dwell, FieldAnswer::Text(typed)) => {
                        policy.dwell = seconds(&typed)?;
                    }
                    (StrategyField::Seed, FieldAnswer::Text(typed)) => {
                        policy.seed = digits(&typed)?.parse().ok()?;
                    }
                    (
                        StrategyField::Stops,
                        FieldAnswer::AddRow(Subject::Destination(destination)),
                    ) => {
                        if !policy.takes(destination) {
                            return None;
                        }
                        policy.destinations.push(destination);
                    }
                    (
                        StrategyField::Stops,
                        FieldAnswer::LetGoOf(Subject::Destination(destination)),
                    ) => {
                        if !policy.destinations.contains(&destination) {
                            return None;
                        }
                        policy.destinations.retain(|&one| one != destination);
                    }
                    _ => return None,
                }
                Some(set_strategy(strategy, data, policy))
            }
            FieldAddress::StrategyStop {
                strategy,
                stop_number,
            } => {
                let data = self.world.layout.strategies.get(&strategy)?;
                let mut policy = PolicyParts::of(&data.policy);
                let stops = &mut policy.destinations;
                if stop_number >= stops.len() {
                    return None;
                }
                // The order says something only where stops are taken in
                // order.
                let ordered = policy.kind == StrategyKind::Schedule;
                match answer {
                    FieldAnswer::RemoveRow => {
                        stops.remove(stop_number);
                    }
                    FieldAnswer::MoveRowUp if ordered && stop_number > 0 => {
                        stops.swap(stop_number, stop_number - 1);
                    }
                    FieldAnswer::MoveRowDown if ordered && stop_number + 1 < stops.len() => {
                        stops.swap(stop_number, stop_number + 1);
                    }
                    _ => return None,
                }
                Some(set_strategy(strategy, data, policy))
            }
            FieldAddress::HubDiscovery { .. } => None,
            FieldAddress::HubDiscoveredName { hub } => {
                let FieldAnswer::Choose(FieldChoice::DiscoveredHubName(name)) = answer else {
                    return None;
                };
                self.world.layout.hubs.get(&hub)?;
                let data = Some(HubData { name });
                Some(LayoutCommand::SetHub { hub, data })
            }
            FieldAddress::PulseMotor { pulse_motor, field } => {
                let data = self.world.layout.pulse_motors.get(&pulse_motor)?;
                let set = |data: PulseMotorData| LayoutCommand::SetPulseMotor {
                    pulse_motor,
                    data: Some(data),
                };
                if field == PulseMotorField::Hub && answer == FieldAnswer::Run(RowAction::HubCreate)
                {
                    let (binding, creation) = self.binding_to_new_hub(data.binding)?;
                    let binding = Some(binding);
                    let data = PulseMotorData {
                        binding,
                        ..data.clone()
                    };
                    return Some(with_creation_first(Some(creation), set(data)));
                }
                Some(set(self.pulse_motor_with_answer(data, field, answer)?))
            }
            FieldAddress::SwitchSlots { switch } => {
                if answer == FieldAnswer::Run(RowAction::SwitchPulseMotorSlotsCreate) {
                    return self.pulse_motor_slots_for_switch(switch);
                }
                if answer == FieldAnswer::Run(RowAction::SwitchPulseMotorSlotAdd) {
                    // The branches mapped already keep their states of the
                    // others, and have the new slot at its first.
                    let mut data = self.world.layout.switches.get(&switch)?.clone();
                    data.pulse_motor_slots.push(None);
                    for mapping in &mut data.branch_mappings {
                        mapping.slot_states.push(PulseState::A);
                    }
                    return Some(set_switch(switch, data));
                }
                let FieldAnswer::LetGoOf(Subject::PulseMotor(pulse_motor)) = answer else {
                    return None;
                };
                let entry = self.world.layout.switches.get(&switch)?;
                let holds = entry.pulse_motors().any(|held| held == pulse_motor);
                holds.then(|| set_switch(switch, entry.clone().without_pulse_motor(pulse_motor)))
            }
            FieldAddress::SwitchSlot {
                switch,
                slot_number,
            } => self.switch_slot_command(switch, slot_number, answer),
            FieldAddress::SwitchBranchMappings { .. } | FieldAddress::SwitchBranch { .. } => None,
            FieldAddress::SwitchBranchSlot {
                switch,
                branch,
                slot_number,
            } => {
                let FieldAnswer::Choose(FieldChoice::PulseState(state)) = answer else {
                    return None;
                };
                let mut data = self.world.layout.switches.get(&switch)?.clone();
                if slot_number >= data.pulse_motor_slots.len() {
                    return None;
                }
                // A mapping gives every slot a state: one that is new
                // starts the others at their first.
                let mappings = &data.branch_mappings;
                let mut slot_states = mappings
                    .iter()
                    .find(|mapping| mapping.branch == branch)
                    .map(|mapping| mapping.slot_states.clone())
                    .unwrap_or_else(|| vec![PulseState::A; data.pulse_motor_slots.len()]);
                data = data.without_branch(branch);
                if let Some(state) = state {
                    slot_states[slot_number] = state;
                    data.branch_mappings.push(BranchMapping {
                        branch,
                        slot_states,
                    });
                }
                Some(set_switch(switch, data.with_mappings_in_branch_order()))
            }
        }
    }

    /// The command that gives a switch the pulse motor slots its branches
    /// need, empty ones beside those it has, and maps its branches to their
    /// states, or `None` where it has that many already. One pulse motor
    /// tells two branches apart and two tell three: by the way they turn,
    /// the first branch has every motor at A, the last has every motor at
    /// B, and the one between has the first motor alone at B.
    fn pulse_motor_slots_for_switch(&self, switch: SwitchID) -> Option<LayoutCommand> {
        let layout = self.world.layout;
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

    fn switch_slot_command(
        &self,
        switch: SwitchID,
        slot_number: usize,
        answer: FieldAnswer,
    ) -> Option<LayoutCommand> {
        let mut data = self.world.layout.switches.get(&switch)?.clone();
        let held = *data.pulse_motor_slots.get(slot_number)?;
        match answer {
            // The mappings stay as they are, so a switch that shares the
            // pulse motor of another takes it into a slot mapped already.
            FieldAnswer::Name(None) => {
                data.pulse_motor_slots[slot_number] = None;
                Some(set_switch(switch, data))
            }
            FieldAnswer::Name(Some(Subject::PulseMotor(pulse_motor))) => {
                data.pulse_motor_slots[slot_number] = Some(pulse_motor);
                Some(set_switch(switch, data))
            }
            FieldAnswer::RemoveRow => Some(set_switch(switch, data.without_slot(slot_number))),
            FieldAnswer::Run(RowAction::PulseMotorCreate) if held.is_none() => {
                let (pulse_motor, create) = self.new_pulse_motor_for_slot(switch, slot_number);
                data.pulse_motor_slots[slot_number] = Some(pulse_motor);
                Some(LayoutCommand::Batch(vec![create, set_switch(switch, data)]))
            }
            _ => None,
        }
    }

    /// A new pulse motor for a slot of a switch, with the command that
    /// creates it: named after the switch and the slot, with a number after
    /// the name where another pulse motor has it.
    fn new_pulse_motor_for_slot(
        &self,
        switch: SwitchID,
        slot_number: usize,
    ) -> (PulseMotorID, LayoutCommand) {
        let existing = &self.world.layout.pulse_motors;
        let taken = |name: &str| existing.values().any(|one| one.name == name);
        let wording = self.name_wording;
        let own = wording.pulse_motor_name_for_switch(&switch.to_string(), slot_number + 1);
        let name = std::iter::once(own.clone())
            .chain((2..).map(|again| wording.repeated_name(&own, again)))
            .find(|name| !taken(name))
            .expect("some number is free");
        let pulse_motor = PulseMotorID(fresh(existing.keys().map(|id| &id.0)));
        let data = Some(PulseMotorData::unbound(name));
        (
            pulse_motor,
            LayoutCommand::SetPulseMotor { pulse_motor, data },
        )
    }

    /// An option of the choice at an address. The one that is chosen is
    /// always to be had.
    fn option(
        &self,
        address: FieldAddress,
        chosen: Option<&FieldChoice>,
        choice: FieldChoice,
        label: Label,
    ) -> ChoiceOption {
        let asked = (chosen != Some(&choice)).then(|| FieldAnswer::Choose(choice.clone()));
        ChoiceOption {
            refusal: asked.and_then(|answer| self.refusal(address, answer)),
            choice,
            label,
        }
    }

    /// Which ways trains may travel along a track: both, one of the two,
    /// named by the way a train heads that travels it, or neither. The
    /// other directions are the track's prohibited directions.
    fn track_fields(&self, track: TrackID) -> Vec<FieldView> {
        let layout = self.world.layout;
        if !layout.tracks.contains(&track) {
            return Vec::new();
        }
        let prohibits = |direction| {
            let directed = DirectedTrackID::new(track, direction);
            layout.prohibited_directions.contains(&directed)
        };
        let chosen = match (
            prohibits(TrackDirection::First),
            prohibits(TrackDirection::Last),
        ) {
            (false, false) => TrackTravel::Both,
            (false, true) => TrackTravel::Only(TrackDirection::First),
            (true, false) => TrackTravel::Only(TrackDirection::Last),
            (true, true) => TrackTravel::Neither,
        };
        let chosen = FieldChoice::TrackTravel(chosen);
        let address = FieldAddress::TrackTravel { track };
        let option = |travel: TrackTravel, label: Label| {
            let choice = FieldChoice::TrackTravel(travel);
            self.option(address, Some(&chosen), choice, label)
        };
        let only = |direction: TrackDirection| {
            let heading = track_heading(DirectedTrackID::new(track, direction));
            let label = Label::Heading(HeadingLabel::TrackTravelOnly, heading);
            option(TrackTravel::Only(direction), label)
        };
        let named = |travel, label| option(travel, Label::Named(label));
        vec![FieldView {
            label: Some(Label::Named(FieldLabel::TrackTravel)),
            address,
            content: FieldContent::Choice {
                options: vec![
                    named(TrackTravel::Both, FieldLabel::TrackTravelBoth),
                    only(TrackDirection::First),
                    only(TrackDirection::Last),
                    named(TrackTravel::Neither, FieldLabel::TrackTravelNeither),
                ],
                chosen: Some(chosen),
            },
        }]
    }

    /// The colour of the marker on a track.
    fn marker_fields(&self, track: TrackID) -> Vec<FieldView> {
        let Some(data) = self.world.layout.markers.get(&track) else {
            return Vec::new();
        };
        let chosen = FieldChoice::MarkerColor(data.color);
        let address = FieldAddress::MarkerColor { track };
        let option = |(color, label): (MarkerColor, FieldLabel)| {
            let choice = FieldChoice::MarkerColor(color);
            self.option(address, Some(&chosen), choice, Label::Named(label))
        };
        let colors = [
            (MarkerColor::None, FieldLabel::MarkerColorAny),
            (MarkerColor::Red, FieldLabel::MarkerColorRed),
            (MarkerColor::Yellow, FieldLabel::MarkerColorYellow),
            (MarkerColor::Green, FieldLabel::MarkerColorGreen),
            (MarkerColor::Blue, FieldLabel::MarkerColorBlue),
            (MarkerColor::Cyan, FieldLabel::MarkerColorCyan),
            (MarkerColor::White, FieldLabel::MarkerColorWhite),
            (MarkerColor::Black, FieldLabel::MarkerColorBlack),
        ];
        vec![FieldView {
            label: Some(Label::Named(FieldLabel::MarkerColor)),
            address,
            content: FieldContent::Choice {
                options: colors.into_iter().map(option).collect(),
                chosen: Some(chosen),
            },
        }]
    }

    /// Which way round a train may wait in a block: either, with one of the
    /// block's two headings, named by the way a train standing there with
    /// it points, or neither. Then whether a train may reverse in it, and
    /// the speed of a train that passes through, for each way of
    /// travelling, named by the way it leads.
    fn block_fields(&self, block: BlockID) -> Vec<FieldView> {
        let layout = self.world.layout;
        let Some((data, headings)) = layout.blocks.get(&block).zip(layout.headings(block)) else {
            return Vec::new();
        };
        let address = |field| FieldAddress::Block { block, field };
        let compass = |direction| match direction {
            BlockDirection::Aligned => headings.aligned,
            BlockDirection::Against => headings.against,
        };
        let waits = |heading| !data.passthrough_only.contains(&heading);
        let chosen = match (
            waits(BlockDirection::Aligned),
            waits(BlockDirection::Against),
        ) {
            (true, true) => BlockWaiting::Either,
            (true, false) => BlockWaiting::Only(BlockDirection::Aligned),
            (false, true) => BlockWaiting::Only(BlockDirection::Against),
            (false, false) => BlockWaiting::Neither,
        };
        let chosen = FieldChoice::BlockWaiting(chosen);
        let waiting = |waiting, label| {
            let choice = FieldChoice::BlockWaiting(waiting);
            self.option(address(BlockField::Waiting), Some(&chosen), choice, label)
        };
        let only = |heading| {
            let label = Label::Heading(HeadingLabel::BlockWaitingFacing, compass(heading));
            waiting(BlockWaiting::Only(heading), label)
        };
        let waiting_field = FieldView {
            label: Some(Label::Named(FieldLabel::BlockWaiting)),
            address: address(BlockField::Waiting),
            content: FieldContent::Choice {
                options: vec![
                    waiting(
                        BlockWaiting::Either,
                        Label::Named(FieldLabel::BlockWaitingEither),
                    ),
                    only(BlockDirection::Against),
                    only(BlockDirection::Aligned),
                    waiting(
                        BlockWaiting::Neither,
                        Label::Named(FieldLabel::BlockWaitingNever),
                    ),
                ],
                chosen: Some(chosen.clone()),
            },
        };
        let reversing_field = FieldView {
            label: Some(Label::Named(FieldLabel::BlockReversing)),
            address: address(BlockField::Reversing),
            content: FieldContent::Toggle {
                on: !data.non_reversible,
            },
        };
        let speed_field = |direction| {
            let configuration = match direction {
                BlockDirection::Aligned => &data.aligned,
                BlockDirection::Against => &data.against,
            };
            let address = address(BlockField::PassthroughSpeed(direction));
            let chosen = FieldChoice::TrainSpeed(configuration.passthrough_speed);
            let option = |(speed, label): (TrainSpeed, FieldLabel)| {
                let choice = FieldChoice::TrainSpeed(speed);
                self.option(address, Some(&chosen), choice, Label::Named(label))
            };
            let speeds = [
                (TrainSpeed::Slow, FieldLabel::SpeedSlow),
                (TrainSpeed::Cruise, FieldLabel::SpeedCruise),
                (TrainSpeed::Fast, FieldLabel::SpeedFast),
            ];
            let heading = compass(direction);
            FieldView {
                label: Some(Label::Heading(HeadingLabel::BlockPassthroughSpeed, heading)),
                address,
                content: FieldContent::Choice {
                    options: speeds.into_iter().map(option).collect(),
                    chosen: Some(chosen.clone()),
                },
            }
        };
        vec![
            waiting_field,
            reversing_field,
            speed_field(BlockDirection::Against),
            speed_field(BlockDirection::Aligned),
        ]
    }

    /// A train's entry: its strategy, for which the default strategy
    /// stands in while it has none of its own, its home, set by a pick, and
    /// its hardware: where its sensor is plugged in, its motors, each a row
    /// with where it is plugged in and whether it is inverted, and its
    /// speed configuration.
    fn train_fields(&self, train: TrainID) -> Vec<FieldView> {
        let layout = self.world.layout;
        let Some(data) = layout.trains.get(&train) else {
            return Vec::new();
        };
        let address = |field| FieldAddress::Train { train, field };
        let field = |field, label, content| FieldView {
            label: Some(Label::Named(label)),
            address: address(field),
            content,
        };
        let strategies = layout.strategies.keys().map(|&strategy| {
            let subject = Subject::Strategy(strategy);
            let asked = (data.strategy != Some(strategy)).then_some(subject);
            let asked = asked.map(|subject| FieldAnswer::Name(Some(subject)));
            let address = address(TrainField::Strategy);
            ReferenceCandidate {
                subject,
                refusal: asked.and_then(|answer| self.refusal(address, answer)),
            }
        });
        let strategy_field = field(
            TrainField::Strategy,
            FieldLabel::TrainStrategy,
            FieldContent::Reference {
                of: SubjectKind::Strategy,
                names: data.strategy.map(Subject::Strategy),
                fallback: layout.default_strategy.map(Subject::Strategy),
                none: Some(FieldLabel::TrainStrategyNone),
                optional: true,
                candidates: strategies.collect(),
                unavailable: None,
                pick: None,
                actions: Vec::new(),
            },
        );
        let home_field = field(
            TrainField::Home,
            FieldLabel::TrainHome,
            FieldContent::Reference {
                of: SubjectKind::Block,
                names: data.home.map(|home| Subject::Block(home.block)),
                fallback: None,
                none: Some(FieldLabel::TrainHomeNone),
                optional: true,
                candidates: Vec::new(),
                unavailable: None,
                pick: Some(PickOffer {
                    pick: Pick::Home { train },
                    label: None,
                    hint: None,
                }),
                actions: Vec::new(),
            },
        );
        let hardware = &data.hardware;
        let sensor_fields = self.binding_fields(
            hardware.sensor_binding,
            (FieldLabel::TrainSensorHub, address(TrainField::SensorHub)),
            (FieldLabel::TrainSensorPort, address(TrainField::SensorPort)),
        );
        let motor_row = |(motor_number, motor): (usize, &TrainMotor)| {
            let address = |field| FieldAddress::TrainMotor {
                train,
                motor_number,
                field,
            };
            let mut fields = self.binding_fields(
                motor.binding,
                (FieldLabel::BindingHub, address(TrainMotorField::Hub)),
                (FieldLabel::BindingPort, address(TrainMotorField::Port)),
            );
            fields.push(FieldView {
                label: Some(Label::Named(FieldLabel::MotorInverted)),
                address: address(TrainMotorField::Inverted),
                content: FieldContent::Toggle { on: motor.inverted },
            });
            RowView {
                address: address(TrainMotorField::Row),
                title: Some(Label::Numbered(
                    NumberedLabel::TrainMotorTitle,
                    motor_number + 1,
                )),
                fields,
                removable: true,
                movable_up: false,
                movable_down: false,
                actions: Vec::new(),
            }
        };
        let motors_field = field(
            TrainField::Motors,
            FieldLabel::TrainMotors,
            FieldContent::List {
                rows: hardware.motors.iter().enumerate().map(motor_row).collect(),
                add: None,
                // A new motor is plugged in nowhere: its row asks for the
                // hub.
                actions: vec![RowAction::TrainMotorAdd],
            },
        );
        let speeds = hardware.speed_configuration;
        let duty = |part, label, value: u8| {
            let content = FieldContent::BoundedNumber { value, most: 100 };
            field(TrainField::Speed(part), label, content)
        };
        let rate = |part, label, value: u8| {
            let value = value.to_string();
            field(TrainField::Speed(part), label, FieldContent::Text { value })
        };
        let speeds_field = field(
            TrainField::Speeds,
            FieldLabel::TrainSpeeds,
            FieldContent::Group {
                fields: vec![
                    duty(SpeedPart::Slow, FieldLabel::TrainSpeedSlow, speeds.slow),
                    duty(
                        SpeedPart::Cruise,
                        FieldLabel::TrainSpeedCruise,
                        speeds.cruise,
                    ),
                    duty(SpeedPart::Fast, FieldLabel::TrainSpeedFast, speeds.fast),
                    rate(
                        SpeedPart::Acceleration,
                        FieldLabel::TrainAcceleration,
                        speeds.acceleration,
                    ),
                    rate(
                        SpeedPart::Deceleration,
                        FieldLabel::TrainDeceleration,
                        speeds.deceleration,
                    ),
                ],
            },
        );
        [strategy_field, home_field]
            .into_iter()
            .chain(sensor_fields)
            .chain([motors_field, speeds_field])
            .collect()
    }

    /// The blocks a destination names, each with the way it is reached:
    /// any way round, or with one of the block's two headings, named by the
    /// way a train standing there with it points. A block is added by
    /// picking it.
    fn destination_fields(&self, destination: DestinationID) -> Vec<FieldView> {
        let layout = self.world.layout;
        let Some(data) = layout.destinations.get(&destination) else {
            return Vec::new();
        };
        let block_row = |(&block, &way): (&BlockID, &Option<BlockDirection>)| {
            let address = FieldAddress::DestinationBlock { destination, block };
            let chosen = FieldChoice::DestinationWay(way);
            let option = |way: Option<BlockDirection>, label: Label| {
                let choice = FieldChoice::DestinationWay(way);
                self.option(address, Some(&chosen), choice, label)
            };
            let facing = |heading| Label::Heading(HeadingLabel::DestinationWayFacing, heading);
            let any = option(None, Label::Named(FieldLabel::DestinationWayAny));
            let headed = layout.headings(block).into_iter().flat_map(|headings| {
                [
                    option(Some(BlockDirection::Against), facing(headings.against)),
                    option(Some(BlockDirection::Aligned), facing(headings.aligned)),
                ]
            });
            RowView {
                address,
                fields: vec![
                    FieldView {
                        label: None,
                        address,
                        content: FieldContent::Shown {
                            of: SubjectKind::Block,
                            names: Some(Subject::Block(block)),
                            none: None,
                        },
                    },
                    FieldView {
                        label: None,
                        address,
                        content: FieldContent::Choice {
                            options: std::iter::once(any).chain(headed).collect(),
                            chosen: Some(chosen),
                        },
                    },
                ],
                title: None,
                removable: true,
                movable_up: false,
                movable_down: false,
                actions: Vec::new(),
            }
        };
        let address = FieldAddress::DestinationBlocks { destination };
        let add = FieldView {
            label: Some(Label::Named(FieldLabel::DestinationBlocksAdd)),
            address,
            content: FieldContent::Reference {
                of: SubjectKind::Block,
                names: None,
                none: None,
                optional: false,
                candidates: Vec::new(),
                unavailable: None,
                fallback: None,
                pick: Some(PickOffer {
                    pick: Pick::DestinationBlock { destination },
                    label: None,
                    hint: None,
                }),
                actions: Vec::new(),
            },
        };
        vec![FieldView {
            label: Some(Label::Named(FieldLabel::DestinationBlocks)),
            address,
            content: FieldContent::List {
                rows: data.blocks.iter().map(block_row).collect(),
                add: Some(Box::new(add)),
                actions: Vec::new(),
            },
        }]
    }

    /// A strategy's policy: its kind, its dwell, the seed of a random one,
    /// and the destinations it names. Those of a schedule are in its order
    /// and may repeat; a random policy names each once. A destination is
    /// added from those of the layout, or by picking a block, which stands
    /// for the destination that names just it.
    fn strategy_fields(&self, strategy: StrategyID) -> Vec<FieldView> {
        let layout = self.world.layout;
        let Some(data) = layout.strategies.get(&strategy) else {
            return Vec::new();
        };
        let policy = PolicyParts::of(&data.policy);
        let scheduled = policy.kind == StrategyKind::Schedule;
        let address = |field| FieldAddress::Strategy { strategy, field };
        let field = |field, label, content| FieldView {
            label: Some(Label::Named(label)),
            address: address(field),
            content,
        };
        let chosen = FieldChoice::StrategyKind(policy.kind);
        let kind = |kind, label| {
            let choice = FieldChoice::StrategyKind(kind);
            let address = address(StrategyField::Kind);
            self.option(address, Some(&chosen), choice, Label::Named(label))
        };
        let kind_field = field(
            StrategyField::Kind,
            FieldLabel::StrategyKind,
            FieldContent::Choice {
                options: vec![
                    kind(StrategyKind::Schedule, FieldLabel::StrategyKindSchedule),
                    kind(StrategyKind::Random, FieldLabel::StrategyKindRandom),
                ],
                chosen: Some(chosen.clone()),
            },
        );
        let dwell_field = field(
            StrategyField::Dwell,
            FieldLabel::StrategyDwell,
            FieldContent::Text {
                value: policy.dwell.as_secs_f64().to_string(),
            },
        );
        let seed_field = (!scheduled).then(|| {
            let value = policy.seed.to_string();
            field(
                StrategyField::Seed,
                FieldLabel::StrategySeed,
                FieldContent::Text { value },
            )
        });

        let stops = &policy.destinations;
        let stop_row = |(stop_number, &stop): (usize, &DestinationID)| {
            let address = FieldAddress::StrategyStop {
                strategy,
                stop_number,
            };
            RowView {
                address,
                fields: vec![FieldView {
                    label: None,
                    address,
                    content: FieldContent::Shown {
                        of: SubjectKind::Destination,
                        names: Some(Subject::Destination(stop)),
                        none: None,
                    },
                }],
                title: None,
                removable: true,
                movable_up: scheduled && stop_number > 0,
                movable_down: scheduled && stop_number + 1 < stops.len(),
                actions: Vec::new(),
            }
        };
        let stops_address = address(StrategyField::Stops);
        let addable = layout.destinations.keys().filter(|&&one| policy.takes(one));
        let candidates: Vec<ReferenceCandidate> = addable
            .map(|&destination| {
                let subject = Subject::Destination(destination);
                ReferenceCandidate {
                    subject,
                    refusal: self.refusal(stops_address, FieldAnswer::AddRow(subject)),
                }
            })
            .collect();
        let unavailable = if layout.destinations.is_empty() {
            FieldLabel::StrategyStopsAddNone
        } else {
            FieldLabel::StrategyDestinationsAddAll
        };
        let unavailable = candidates.is_empty().then_some(unavailable);
        let by_kind = |of_schedule, of_random| if scheduled { of_schedule } else { of_random };
        let add = FieldView {
            label: Some(Label::Named(by_kind(
                FieldLabel::StrategyStopsAdd,
                FieldLabel::StrategyDestinationsAdd,
            ))),
            address: stops_address,
            content: FieldContent::Reference {
                of: SubjectKind::Destination,
                names: None,
                none: None,
                optional: false,
                candidates,
                unavailable,
                fallback: None,
                pick: Some(PickOffer {
                    pick: Pick::StrategyStop { strategy },
                    label: Some(by_kind(
                        FieldLabel::StrategyStopsAddBlock,
                        FieldLabel::StrategyDestinationsAddBlock,
                    )),
                    hint: Some(FieldLabel::StrategyStopsAddBlockHint),
                }),
                actions: Vec::new(),
            },
        };
        let stops_field = field(
            StrategyField::Stops,
            by_kind(FieldLabel::StrategyStops, FieldLabel::StrategyDestinations),
            FieldContent::List {
                rows: stops.iter().enumerate().map(stop_row).collect(),
                add: Some(Box::new(add)),
                actions: Vec::new(),
            },
        );
        [kind_field, dwell_field]
            .into_iter()
            .chain(seed_field)
            .chain([stops_field])
            .collect()
    }

    /// The discovery a hub takes its name from, on a host that can reach
    /// hubs, and the hub's name as one of those discovery has heard, while
    /// it has heard any.
    fn hub_fields(&self, hub: HubID) -> Vec<FieldView> {
        let Some(data) = self.world.layout.hubs.get(&hub) else {
            return Vec::new();
        };
        let discovery = &self.world.hardware_state.discovery;
        let discover = self.world.has_transport.then_some(FieldView {
            label: None,
            address: FieldAddress::HubDiscovery { hub },
            content: FieldContent::Operation {
                action: RowAction::HubsDiscover,
                is_under_way: discovery.is_under_way,
            },
        });
        let discovered = &discovery.discovered_hub_names;
        if discovered.is_empty() {
            return discover.into_iter().collect();
        }
        let address = FieldAddress::HubDiscoveredName { hub };
        // A name that is none of them leaves the choice still to make.
        let chosen = discovered
            .contains(&data.name)
            .then(|| FieldChoice::DiscoveredHubName(data.name.clone()));
        let option = |name: &String| {
            let choice = FieldChoice::DiscoveredHubName(name.clone());
            self.option(
                address,
                chosen.as_ref(),
                choice,
                Label::Verbatim(name.clone()),
            )
        };
        let name = FieldView {
            label: Some(Label::Named(FieldLabel::HubDiscoveredName)),
            address,
            content: FieldContent::Choice {
                options: discovered.iter().map(option).collect(),
                chosen,
            },
        };
        discover.into_iter().chain([name]).collect()
    }

    /// A pulse motor's entry: where it is plugged in, whether it is
    /// inverted, and its pulse.
    fn pulse_motor_fields(&self, pulse_motor: PulseMotorID) -> Vec<FieldView> {
        let Some(data) = self.world.layout.pulse_motors.get(&pulse_motor) else {
            return Vec::new();
        };
        let address = |field| FieldAddress::PulseMotor { pulse_motor, field };
        let field = |field, label, content| FieldView {
            label: Some(Label::Named(label)),
            address: address(field),
            content,
        };
        let mut fields = self.binding_fields(
            data.binding,
            (FieldLabel::BindingHub, address(PulseMotorField::Hub)),
            (FieldLabel::BindingPort, address(PulseMotorField::Port)),
        );
        fields.extend([
            field(
                PulseMotorField::Inverted,
                FieldLabel::MotorInverted,
                FieldContent::Toggle { on: data.inverted },
            ),
            field(
                PulseMotorField::PulseLength,
                FieldLabel::PulseMotorPulseLength,
                FieldContent::Text {
                    value: data.pulse_length.as_secs_f64().to_string(),
                },
            ),
            field(
                PulseMotorField::PulseStrength,
                FieldLabel::PulseMotorPulseStrength,
                FieldContent::BoundedNumber {
                    value: data.pulse_strength,
                    most: 100,
                },
            ),
        ]);
        fields
    }

    /// A pulse motor's entry with the answer at one of its fields, or
    /// `None` where the field cannot read the answer.
    fn pulse_motor_with_answer(
        &self,
        data: &PulseMotorData,
        field: PulseMotorField,
        answer: FieldAnswer,
    ) -> Option<PulseMotorData> {
        let mut data = data.clone();
        match (field, answer) {
            (PulseMotorField::Hub, FieldAnswer::Name(hub)) => {
                data.binding = self.binding_to_hub(data.binding, hub)?;
            }
            (PulseMotorField::Port, FieldAnswer::Choose(FieldChoice::Port(port))) => {
                data.binding.as_mut()?.port = port;
            }
            (PulseMotorField::Inverted, FieldAnswer::Toggle(inverted)) => data.inverted = inverted,
            (PulseMotorField::PulseLength, FieldAnswer::Text(typed)) => {
                data.pulse_length = seconds(&typed)?;
            }
            (PulseMotorField::PulseStrength, FieldAnswer::Text(typed)) => {
                data.pulse_strength = whole_number(&typed, 100)?;
            }
            _ => return None,
        }
        Some(data)
    }

    /// Where a part is plugged in: its hub, and the port of that hub once
    /// it has one, each under the label and at the address given for it.
    fn binding_fields(
        &self,
        binding: Option<Binding>,
        (hub_label, hub_address): (FieldLabel, FieldAddress),
        (port_label, port_address): (FieldLabel, FieldAddress),
    ) -> Vec<FieldView> {
        let hubs = self.world.layout.hubs.keys();
        let candidates = hubs.map(|&hub| {
            let subject = Subject::Hub(hub);
            let is_named = binding.is_some_and(|binding| binding.hub == hub);
            let asked = (!is_named).then_some(FieldAnswer::Name(Some(subject)));
            ReferenceCandidate {
                subject,
                refusal: asked.and_then(|answer| self.refusal(hub_address, answer)),
            }
        });
        let hub_field = FieldView {
            label: Some(Label::Named(hub_label)),
            address: hub_address,
            content: FieldContent::Reference {
                of: SubjectKind::Hub,
                names: binding.map(|binding| Subject::Hub(binding.hub)),
                none: Some(FieldLabel::BindingNone),
                optional: true,
                candidates: candidates.collect(),
                unavailable: None,
                fallback: None,
                pick: None,
                // A part plugged in nowhere may have no hub to name yet.
                actions: match binding {
                    None => vec![RowAction::HubCreate],
                    Some(_) => Vec::new(),
                },
            },
        };
        let port_field = binding.map(|binding| {
            let chosen = FieldChoice::Port(binding.port);
            let option = |port: Port| {
                let label = Label::Verbatim(port.letter().to_string());
                self.option(port_address, Some(&chosen), FieldChoice::Port(port), label)
            };
            FieldView {
                label: Some(Label::Named(port_label)),
                address: port_address,
                content: FieldContent::Choice {
                    options: Port::ALL.into_iter().map(option).collect(),
                    chosen: Some(chosen),
                },
            }
        });
        std::iter::once(hub_field).chain(port_field).collect()
    }

    /// The binding of a part whose hub field names `hub`, or `None` where
    /// it names no hub at all: plugged in nowhere for no hub, as it is for
    /// the hub it has, and at the first free port of another.
    fn binding_to_hub(
        &self,
        binding: Option<Binding>,
        hub: Option<Subject>,
    ) -> Option<Option<Binding>> {
        match hub {
            None => Some(None),
            Some(Subject::Hub(hub)) => Some(Some(match binding {
                Some(binding) if binding.hub == hub => binding,
                _ => Binding {
                    hub,
                    port: self.world.layout.first_free_port(hub),
                },
            })),
            Some(_) => None,
        }
    }

    /// The binding of a part that is plugged in nowhere to a new hub, at
    /// the hub's first port, with the command that creates the hub, or
    /// `None` where the part is plugged in.
    fn binding_to_new_hub(&self, binding: Option<Binding>) -> Option<(Binding, LayoutCommand)> {
        if binding.is_some() {
            return None;
        }
        let layout = self.world.layout;
        let hub = HubID(fresh(layout.hubs.keys().map(|id| &id.0)));
        let data = Some(HubData {
            name: self.new_name(SubjectKind::Hub),
        });
        let port = layout.first_free_port(hub);
        Some((Binding { hub, port }, LayoutCommand::SetHub { hub, data }))
    }

    /// Why an answer at a field address is not to be had as things stand,
    /// or `None`.
    fn refusal(&self, address: FieldAddress, answer: FieldAnswer) -> Option<LayoutCommandRefusal> {
        let command = self.field_command(address, answer)?;
        self.world.refusal(&command)
    }

    /// A switch's entry: its pulse motor slots, each with the pulse motor
    /// in it, and the mappings of its branches as one group, for each
    /// branch the state of every slot. A branch with no state set has no
    /// mapping.
    fn switch_fields(&self, switch: SwitchID) -> Vec<FieldView> {
        let layout = self.world.layout;
        let Some(entry) = layout.switches.get(&switch) else {
            return Vec::new();
        };
        let slots = &entry.pulse_motor_slots;
        let slot_row = |(slot_number, held): (usize, &Option<PulseMotorID>)| {
            let address = FieldAddress::SwitchSlot {
                switch,
                slot_number,
            };
            let candidates = layout.pulse_motors.keys().map(|&pulse_motor| {
                let subject = Subject::PulseMotor(pulse_motor);
                // What the slot holds is always to be had.
                let asked = (*held != Some(pulse_motor)).then_some(subject);
                ReferenceCandidate {
                    subject,
                    refusal: asked.and_then(|subject| {
                        self.refusal(address, FieldAnswer::Name(Some(subject)))
                    }),
                }
            });
            RowView {
                address,
                fields: vec![FieldView {
                    label: Some(Label::Named(FieldLabel::SwitchSlotPulseMotor)),
                    address,
                    content: FieldContent::Reference {
                        of: SubjectKind::PulseMotor,
                        names: held.map(Subject::PulseMotor),
                        none: Some(FieldLabel::SwitchSlotEmpty),
                        optional: true,
                        candidates: candidates.collect(),
                        unavailable: None,
                        fallback: None,
                        pick: None,
                        actions: Vec::new(),
                    },
                }],
                title: None,
                removable: true,
                movable_up: false,
                movable_down: false,
                actions: match held {
                    None => vec![RowAction::PulseMotorCreate],
                    Some(_) => Vec::new(),
                },
            }
        };
        let slots_field = FieldView {
            label: Some(Label::Named(FieldLabel::SwitchPulseMotorSlots)),
            address: FieldAddress::SwitchSlots { switch },
            content: FieldContent::List {
                rows: slots.iter().enumerate().map(slot_row).collect(),
                add: None,
                actions: self
                    .pulse_motor_slots_for_switch(switch)
                    .map(|_| RowAction::SwitchPulseMotorSlotsCreate)
                    .into_iter()
                    .chain([RowAction::SwitchPulseMotorSlotAdd])
                    .collect(),
            },
        };
        // A switch without slots has nothing to map its branches to.
        let branches = layout.branches(switch).into_iter();
        let branches = branches.filter(|_| !slots.is_empty());
        let branch_field = |branch: TrackConnectionID| {
            let turn = branch.turn_from(switch.0.track)?;
            let mappings = &entry.branch_mappings;
            let mapping = mappings.iter().find(|mapping| mapping.branch == branch);
            let state_row = |(slot_number, held): (usize, &Option<PulseMotorID>)| {
                let address = FieldAddress::SwitchBranchSlot {
                    switch,
                    branch,
                    slot_number,
                };
                let chosen = mapping.and_then(|mapping| mapping.slot_states.get(slot_number));
                let chosen = FieldChoice::PulseState(chosen.copied());
                let option = |state: Option<PulseState>, label: FieldLabel| {
                    let choice = FieldChoice::PulseState(state);
                    self.option(address, Some(&chosen), choice, Label::Named(label))
                };
                RowView {
                    address,
                    fields: vec![
                        FieldView {
                            label: None,
                            address: FieldAddress::SwitchSlot {
                                switch,
                                slot_number,
                            },
                            content: FieldContent::Shown {
                                of: SubjectKind::PulseMotor,
                                names: held.map(Subject::PulseMotor),
                                none: Some(FieldLabel::SwitchSlotEmpty),
                            },
                        },
                        FieldView {
                            label: None,
                            address,
                            content: FieldContent::Choice {
                                options: vec![
                                    option(None, FieldLabel::PulseStateNone),
                                    option(Some(PulseState::A), FieldLabel::PulseStateA),
                                    option(Some(PulseState::B), FieldLabel::PulseStateB),
                                ],
                                chosen: Some(chosen),
                            },
                        },
                    ],
                    title: None,
                    removable: false,
                    movable_up: false,
                    movable_down: false,
                    actions: Vec::new(),
                }
            };
            Some(FieldView {
                label: Some(Label::Named(match turn {
                    Turn::Straight => FieldLabel::SwitchBranchStraight,
                    Turn::Left => FieldLabel::SwitchBranchLeft,
                    Turn::Right => FieldLabel::SwitchBranchRight,
                })),
                address: FieldAddress::SwitchBranch { switch, branch },
                content: FieldContent::List {
                    rows: slots.iter().enumerate().map(state_row).collect(),
                    add: None,
                    actions: Vec::new(),
                },
            })
        };
        let mappings: Vec<FieldView> = branches.filter_map(branch_field).collect();
        let mappings_field = (!mappings.is_empty()).then_some(FieldView {
            label: Some(Label::Named(FieldLabel::SwitchBranchMappings)),
            address: FieldAddress::SwitchBranchMappings { switch },
            content: FieldContent::Group { fields: mappings },
        });
        std::iter::once(slots_field).chain(mappings_field).collect()
    }
}

/// A policy taken apart, whichever kind it is, to be put together again as
/// either. A schedule has no seed: one made random starts at none.
struct PolicyParts {
    kind: StrategyKind,
    destinations: Vec<DestinationID>,
    dwell: Duration,
    seed: u64,
}

impl PolicyParts {
    fn of(policy: &StrategyPolicy) -> Self {
        let (kind, destinations, dwell, seed) = match policy {
            StrategyPolicy::Schedule {
                destinations,
                dwell,
            } => (StrategyKind::Schedule, destinations, dwell, 0),
            StrategyPolicy::Random {
                destinations,
                dwell,
                seed,
            } => (StrategyKind::Random, destinations, dwell, *seed),
        };
        PolicyParts {
            kind,
            destinations: destinations.clone(),
            dwell: *dwell,
            seed,
        }
    }

    /// Whether the policy takes a destination as one more: a schedule may
    /// stop at one again, a random policy names each once.
    fn takes(&self, destination: DestinationID) -> bool {
        self.kind == StrategyKind::Schedule || !self.destinations.contains(&destination)
    }

    fn into_policy(self) -> StrategyPolicy {
        let PolicyParts {
            kind,
            destinations,
            dwell,
            seed,
        } = self;
        match kind {
            StrategyKind::Schedule => StrategyPolicy::Schedule {
                destinations,
                dwell,
            },
            StrategyKind::Random => StrategyPolicy::Random {
                destinations,
                dwell,
                seed,
            },
        }
    }
}

/// A command with the one that creates what it names before it, where there
/// is one.
fn with_creation_first(creation: Option<LayoutCommand>, command: LayoutCommand) -> LayoutCommand {
    match creation {
        Some(creation) => LayoutCommand::Batch(vec![creation, command]),
        None => command,
    }
}

fn set_train(train: TrainID, data: TrainData) -> LayoutCommand {
    let data = Some(data);
    LayoutCommand::SetTrain { train, data }
}

fn set_destination(destination: DestinationID, data: Destination) -> LayoutCommand {
    let data = Some(data);
    LayoutCommand::SetDestination { destination, data }
}

fn set_strategy(strategy: StrategyID, data: &Strategy, policy: PolicyParts) -> LayoutCommand {
    let data = Some(Strategy {
        name: data.name.clone(),
        policy: policy.into_policy(),
    });
    LayoutCommand::SetStrategy { strategy, data }
}

/// What was typed where it is digits and nothing else, or `None`.
fn digits(typed: &str) -> Option<&str> {
    let typed = typed.trim();
    let digits_only = !typed.is_empty() && typed.bytes().all(|byte| byte.is_ascii_digit());
    digits_only.then_some(typed)
}

/// A length of time typed in seconds, or `None` for anything else.
fn seconds(typed: &str) -> Option<Duration> {
    let seconds: f64 = typed.trim().parse().ok()?;
    Duration::try_from_secs_f64(seconds).ok()
}

/// A whole number from nothing to `most` as it is typed, or `None` for
/// anything else.
fn whole_number(typed: &str, most: u8) -> Option<u8> {
    let number: u8 = digits(typed)?.parse().ok()?;
    (number <= most).then_some(number)
}

fn set_switch(switch: SwitchID, data: SwitchData) -> LayoutCommand {
    LayoutCommand::SetSwitch { switch, data }
}
