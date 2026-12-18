//! What the interaction gives: the step an action or an answer comes to, and
//! the effects the UI is to carry out. See "Actions" in
//! `docs/design/interaction.md`.

use serde::{Deserialize, Serialize};

use crate::editing::LayoutCommand;
use crate::interaction::request::Request;
use crate::interaction::{Selection, Subject, SubjectKind};
use crate::primitives::{LogicalBlockID, TrainID};
use crate::simulation::ControlCommand;

/// What the host's layout store is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Store {
    Save,
    Revert,
}

/// Something for the UI to carry out: the interaction changes nothing but
/// itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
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
