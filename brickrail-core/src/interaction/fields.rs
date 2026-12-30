//! The fields of a subject: what of it the user sets in a panel, each with
//! its value, what it can be set to and the layout command an answer comes
//! to. See "Fields" in `docs/design/interaction.md`.
//!
//! The fields of a track, a marker, a switch, a hub and a pulse motor are
//! defined here. Those of every other kind of subject are still the UI's.

use serde::{Deserialize, Serialize};

use crate::editing::LayoutCommand;
use crate::geometry::{Compass, track_heading};
use crate::interaction::world::{InteractionEnvironment, LayoutCommandRefusal, fresh};
use crate::interaction::{Subject, SubjectKind};
use crate::layout::hub::{Binding, HubData, PulseMotorData};
use crate::layout::marker::MarkerData;
use crate::layout::switch::{BranchMapping, SwitchData};
use crate::primitives::{
    DirectedTrackID, HubID, MarkerColor, Port, PulseMotorID, PulseState, SwitchID,
    TrackConnectionID, TrackDirection, TrackID, Turn,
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

/// Where a field or a row of a subject is. The UI reads nothing from it: it
/// hands it back with an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldAddress {
    /// Which ways trains may travel along a track.
    TrackTravel { track: TrackID },
    /// The colour of the marker on a track.
    MarkerColor { track: TrackID },
    /// The name of a hub, as one of those discovery has heard.
    HubDiscoveredName { hub: HubID },
    PulseMotor {
        pulse_motor: PulseMotorID,
        field: PulseMotorField,
    },
    /// The pulse motor slots of a switch.
    SwitchSlots { switch: SwitchID },
    /// One pulse motor slot of a switch, and the pulse motor in it.
    SwitchSlot {
        switch: SwitchID,
        slot_number: usize,
    },
    /// The mappings of a switch's branches.
    SwitchBranchMappings { switch: SwitchID },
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
    /// A state of a pulse motor, or none.
    PulseState(Option<PulseState>),
    Port(Port),
    /// The Bluetooth name of a hub that discovery has heard.
    DiscoveredHubName(String),
}

/// Something a row offers to do besides setting its fields. The UI has the
/// words for it under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum RowAction {
    /// An empty pulse motor slot takes a new pulse motor, named after its
    /// switch and the slot.
    PulseMotorCreate,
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
    /// A row is taken out of its list.
    RemoveRow,
    /// Every row of a list that names this subject lets go of it.
    LetGoOf(Subject),
    /// A row does what it offers.
    Run(RowAction),
}

/// What a field or one of its options is called. The UI has the words for
/// each under its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldLabel {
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
}

/// What a field or an option of a choice is called: a name the UI has the
/// words for, one with a heading in them, or the user's own data as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Label {
    Named(FieldLabel),
    Heading(HeadingLabel, Compass),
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

/// A row of a list field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RowView {
    pub address: FieldAddress,
    pub fields: Vec<FieldView>,
    /// Whether the row can be taken out of its list.
    pub removable: bool,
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
        /// What naming nothing is called.
        none: Option<FieldLabel>,
        /// Whether it can be set to name nothing.
        optional: bool,
        candidates: Vec<ReferenceCandidate>,
    },
    /// Another subject that the field shows and does not set, or none.
    Shown {
        of: SubjectKind,
        names: Option<Subject>,
        none: Option<FieldLabel>,
    },
    List {
        rows: Vec<RowView>,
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
    /// The fields of a subject, in the order a panel shows them.
    pub fn fields(&self, subject: Subject) -> Vec<FieldView> {
        match subject {
            Subject::Track(track) => self.track_fields(track),
            Subject::Marker(track) => self.marker_fields(track),
            Subject::Switch(switch) => self.switch_fields(switch),
            Subject::Hub(hub) => self.hub_fields(hub),
            Subject::PulseMotor(pulse_motor) => self.pulse_motor_fields(pulse_motor),
            _ => Vec::new(),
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
                let data = self.pulse_motor_with_answer(data, field, answer)?;
                Some(LayoutCommand::SetPulseMotor {
                    pulse_motor,
                    data: Some(data),
                })
            }
            FieldAddress::SwitchSlots { switch } => {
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

    /// A hub's name as one of those discovery has heard, while it has heard
    /// any.
    fn hub_fields(&self, hub: HubID) -> Vec<FieldView> {
        let Some(data) = self.world.layout.hubs.get(&hub) else {
            return Vec::new();
        };
        let discovered = &self.world.hardware_state.discovery.discovered_hub_names;
        if discovered.is_empty() {
            return Vec::new();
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
        vec![FieldView {
            label: Some(Label::Named(FieldLabel::HubDiscoveredName)),
            address,
            content: FieldContent::Choice {
                options: discovered.iter().map(option).collect(),
                chosen,
            },
        }]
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
            address(PulseMotorField::Hub),
            address(PulseMotorField::Port),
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
                FieldContent::Text {
                    value: data.pulse_strength.to_string(),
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
    /// it has one.
    fn binding_fields(
        &self,
        binding: Option<Binding>,
        hub_address: FieldAddress,
        port_address: FieldAddress,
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
            label: Some(Label::Named(FieldLabel::BindingHub)),
            address: hub_address,
            content: FieldContent::Reference {
                of: SubjectKind::Hub,
                names: binding.map(|binding| Subject::Hub(binding.hub)),
                none: Some(FieldLabel::BindingNone),
                optional: true,
                candidates: candidates.collect(),
            },
        };
        let port_field = binding.map(|binding| {
            let chosen = FieldChoice::Port(binding.port);
            let option = |port: Port| {
                let label = Label::Verbatim(port.letter().to_string());
                self.option(port_address, Some(&chosen), FieldChoice::Port(port), label)
            };
            FieldView {
                label: Some(Label::Named(FieldLabel::BindingPort)),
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
                    },
                }],
                removable: true,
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
                    removable: false,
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

/// A length of time typed in seconds, or `None` for anything else.
fn seconds(typed: &str) -> Option<Duration> {
    let seconds: f64 = typed.trim().parse().ok()?;
    Duration::try_from_secs_f64(seconds).ok()
}

/// A whole number from nothing to `most` as it is typed, or `None` for
/// anything else.
fn whole_number(typed: &str, most: u8) -> Option<u8> {
    let typed = typed.trim();
    let digits_only = !typed.is_empty() && typed.bytes().all(|byte| byte.is_ascii_digit());
    let number: u8 = typed.parse().ok().filter(|_| digits_only)?;
    (number <= most).then_some(number)
}

fn set_switch(switch: SwitchID, data: SwitchData) -> LayoutCommand {
    LayoutCommand::SetSwitch { switch, data }
}
