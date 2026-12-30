//! What the interaction gives: the step an action or an answer comes to, and
//! the effects the UI is to carry out. See "Actions" in
//! `docs/design/interaction.md`.

use serde::{Deserialize, Serialize};

use crate::editing::LayoutCommand;
use crate::hardware::HubCommand;
use crate::interaction::request::Request;
use crate::interaction::{Selection, Subject, SubjectKind};
use crate::primitives::{LogicalBlockID, TrainID};
use crate::simulation::ControlCommand;

/// What the host's layout store is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum LayoutStoreRequest {
    Save,
    Revert,
}

/// Something for the UI to carry out: the interaction changes nothing but
/// itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum InteractionEffect {
    /// Send a layout command. Once it is applied the UI hands back what it
    /// created together with `select_after`, if there is one.
    SendLayoutCommand {
        command: LayoutCommand,
        select_after: Option<SelectionAfterCommand>,
    },
    SendControlCommand(ControlCommand),
    /// Record that a train stands in a block, in edit mode.
    RelocateTrain {
        train: TrainID,
        block: LogicalBlockID,
    },
    /// Begin control.
    BeginControl,
    /// Set whether the layout is virtual only, in edit mode.
    SetLayoutVirtualOnly(bool),
    /// End control mode, or connecting mode.
    EndControl,
    /// Stop every train at once and end control mode.
    EmergencyStop,
    SendHubCommand(HubCommand),
    AskLayoutStore(LayoutStoreRequest),
}

/// What is selected once a layout command is applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SelectionAfterCommand {
    Select(Selection),
    /// The first subject of a kind the command created.
    FirstCreatedOfKind(SubjectKind),
    /// What was moved, where it now is: the one block if a whole block was
    /// moved, and the tracks otherwise.
    MovedTracks {
        whole: bool,
    },
}

impl SelectionAfterCommand {
    pub fn resolve_selection(&self, created_subjects: &[Subject]) -> Option<Selection> {
        match self {
            SelectionAfterCommand::Select(selection) => Some(selection.clone()),
            SelectionAfterCommand::FirstCreatedOfKind(kind) => created_subjects
                .iter()
                .find(|subject| subject.kind() == *kind)
                .map(|&subject| Selection::Subject(subject)),
            SelectionAfterCommand::MovedTracks { whole } => {
                let mut blocks = created_subjects
                    .iter()
                    .filter(|subject| subject.kind() == SubjectKind::Block);
                if let (true, Some(&block), None) = (*whole, blocks.next(), blocks.next()) {
                    return Some(Selection::Subject(block));
                }
                let tracks = created_subjects.iter().filter_map(|subject| match subject {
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
pub enum InteractionStep {
    Do(InteractionEffect),
    Select(Option<Selection>),
    Ask(Request),
}

impl InteractionStep {
    pub(crate) fn command(
        command: LayoutCommand,
        select_after: Option<SelectionAfterCommand>,
    ) -> InteractionStep {
        InteractionStep::Do(InteractionEffect::SendLayoutCommand {
            command,
            select_after,
        })
    }

    /// The layout command it sends, if it sends one.
    pub fn layout_command(&self) -> Option<&LayoutCommand> {
        match self {
            InteractionStep::Do(InteractionEffect::SendLayoutCommand { command, .. }) => {
                Some(command)
            }
            _ => None,
        }
    }
}
