//! Layout editing: layout commands resolved into layout changes, and the
//! editor that holds the authoritative layout and its history. See
//! `docs/design/editing.md`.

pub mod command;
pub mod resolve;

use serde::{Deserialize, Serialize};

pub use command::{LayoutCommand, LayoutCommandRejection};
pub use resolve::resolve_command;

use crate::interaction::{self, Subject};
use crate::layout::{Layout, LayoutChange};

/// What the editor answers a command with: the changes it applied, for every
/// mirror to apply in order, and the state of the history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EditResponse {
    pub changes: Vec<LayoutChange>,
    /// The subjects the changes created, for a selection to move to.
    pub created_subjects: Vec<Subject>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub has_unsaved_changes: bool,
}

/// An applied command with the changes it resolved to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub command: LayoutCommand,
    pub changes: Vec<LayoutChange>,
}

/// The core component that holds the authoritative layout and its history.
/// It resolves commands, applies their changes and emits them.
#[derive(Clone, Debug)]
pub struct LayoutEditor {
    layout: Layout,
    history: Vec<HistoryEntry>,
    /// Entries before `history_position` are applied; those at and after it have
    /// been undone and can be redone.
    history_position: usize,
    /// The position at which the layout is as it was last saved, if the
    /// history still reaches it.
    saved_history_position: Option<usize>,
}

impl LayoutEditor {
    /// Starts editing `layout` with an empty history, as loading a layout
    /// does.
    pub fn new(layout: Layout) -> Self {
        LayoutEditor {
            layout,
            history: Vec::new(),
            history_position: 0,
            saved_history_position: Some(0),
        }
    }

    /// Starts editing a layout that differs from what was last saved: a
    /// working copy with unsaved changes. It has unsaved changes until it is saved.
    pub fn new_with_unsaved_layout(layout: Layout) -> Self {
        LayoutEditor {
            saved_history_position: None,
            ..LayoutEditor::new(layout)
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn history(&self) -> &[HistoryEntry] {
        &self.history
    }

    pub fn can_undo(&self) -> bool {
        self.history_position > 0
    }

    pub fn can_redo(&self) -> bool {
        self.history_position < self.history.len()
    }

    /// Whether the layout differs from what was last saved.
    pub fn has_unsaved_changes(&self) -> bool {
        self.saved_history_position != Some(self.history_position)
    }

    /// Records that the layout as it stands has been saved.
    pub fn mark_layout_saved(&mut self) {
        self.saved_history_position = Some(self.history_position);
    }

    /// Resolves `command` without applying it: the query an edit in progress
    /// uses to learn whether its picks form a valid command and what else it
    /// would touch.
    pub fn resolve_command(
        &self,
        command: &LayoutCommand,
    ) -> Result<Vec<LayoutChange>, LayoutCommandRejection> {
        match command {
            LayoutCommand::Undo => {
                if !self.can_undo() {
                    return Err(LayoutCommandRejection::NothingToUndo);
                }
                Ok(LayoutChange::inverses(
                    &self.history[self.history_position - 1].changes,
                ))
            }
            LayoutCommand::Redo => {
                let entry = self
                    .history
                    .get(self.history_position)
                    .ok_or(LayoutCommandRejection::NothingToRedo)?;
                Ok(entry.changes.clone())
            }
            _ => resolve_command(&self.layout, command),
        }
    }

    /// Resolves and applies `command`. On a rejection nothing has changed. A
    /// command that resolves to no changes succeeds and leaves no history.
    pub fn apply_command(
        &mut self,
        command: LayoutCommand,
    ) -> Result<EditResponse, LayoutCommandRejection> {
        let changes = self.resolve_command(&command)?;
        match command {
            LayoutCommand::Undo => self.history_position -= 1,
            LayoutCommand::Redo => self.history_position += 1,
            command => {
                if !changes.is_empty() {
                    // A saved position among the entries dropped here is
                    // out of reach for good.
                    if self
                        .saved_history_position
                        .is_some_and(|saved| saved > self.history_position)
                    {
                        self.saved_history_position = None;
                    }
                    self.history.truncate(self.history_position);
                    self.history.push(HistoryEntry {
                        command,
                        changes: changes.clone(),
                    });
                    self.history_position += 1;
                }
            }
        }
        self.layout
            .apply_changes(&changes)
            .expect("resolved changes fit the layout they were resolved against");
        Ok(self.build_response(changes))
    }

    fn build_response(&self, changes: Vec<LayoutChange>) -> EditResponse {
        EditResponse {
            created_subjects: interaction::created_subjects(&changes),
            changes,
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
            has_unsaved_changes: self.has_unsaved_changes(),
        }
    }
}
