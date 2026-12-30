//! The fields of a subject: what of it the user sets in a panel, each with
//! its value, what it can be set to and the layout command an answer comes
//! to. See "Fields" in `docs/design/interaction.md`.
//!
//! The fields of a switch are defined here. Those of every other kind of
//! subject are still the UI's.

use serde::{Deserialize, Serialize};

use crate::editing::LayoutCommand;
use crate::interaction::world::{InteractionEnvironment, LayoutCommandRefusal, fresh};
use crate::interaction::{Subject, SubjectKind};
use crate::layout::hub::PulseMotorData;
use crate::layout::switch::{BranchMapping, SwitchData};
use crate::primitives::{PulseMotorID, PulseState, SwitchID, TrackConnectionID, Turn};

/// Where a field or a row of a subject is. The UI reads nothing from it: it
/// hands it back with an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldAddress {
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

/// What a choice field can be set to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldChoice {
    /// A state of a pulse motor, or none.
    PulseState(Option<PulseState>),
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum FieldAnswer {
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
}

/// An option of a choice field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChoiceOption {
    pub choice: FieldChoice,
    pub label: FieldLabel,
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
    /// One of a few options.
    Choice {
        chosen: FieldChoice,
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
    pub label: Option<FieldLabel>,
    pub address: FieldAddress,
    pub content: FieldContent,
}

impl InteractionEnvironment<'_> {
    /// The fields of a subject, in the order a panel shows them.
    pub fn fields(&self, subject: Subject) -> Vec<FieldView> {
        match subject {
            Subject::Switch(switch) => self.switch_fields(switch),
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
                    label: Some(FieldLabel::SwitchSlotPulseMotor),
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
            label: Some(FieldLabel::SwitchPulseMotorSlots),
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
                    let asked = (choice != chosen).then_some(FieldAnswer::Choose(choice));
                    ChoiceOption {
                        choice,
                        label,
                        refusal: asked.and_then(|answer| self.refusal(address, answer)),
                    }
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
                                chosen,
                                options: vec![
                                    option(None, FieldLabel::PulseStateNone),
                                    option(Some(PulseState::A), FieldLabel::PulseStateA),
                                    option(Some(PulseState::B), FieldLabel::PulseStateB),
                                ],
                            },
                        },
                    ],
                    removable: false,
                    actions: Vec::new(),
                }
            };
            Some(FieldView {
                label: Some(match turn {
                    Turn::Straight => FieldLabel::SwitchBranchStraight,
                    Turn::Left => FieldLabel::SwitchBranchLeft,
                    Turn::Right => FieldLabel::SwitchBranchRight,
                }),
                address: FieldAddress::SwitchBranch { switch, branch },
                content: FieldContent::List {
                    rows: slots.iter().enumerate().map(state_row).collect(),
                },
            })
        };
        let mappings: Vec<FieldView> = branches.filter_map(branch_field).collect();
        let mappings_field = (!mappings.is_empty()).then_some(FieldView {
            label: Some(FieldLabel::SwitchBranchMappings),
            address: FieldAddress::SwitchBranchMappings { switch },
            content: FieldContent::Group { fields: mappings },
        });
        std::iter::once(slots_field).chain(mappings_field).collect()
    }
}

fn set_switch(switch: SwitchID, data: SwitchData) -> LayoutCommand {
    LayoutCommand::SetSwitch { switch, data }
}
