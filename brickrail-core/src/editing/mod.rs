//! Layout editing: layout commands resolved into layout changes, and the
//! editor that holds the authoritative layout and its history. See
//! `docs/design/editing.md`.

pub mod command;
pub mod resolve;

use serde::{Deserialize, Serialize};

pub use command::{LayoutCommand, Rejection};
pub use resolve::resolve;

use crate::interaction::{self, Subject};
use crate::layout::{Layout, LayoutChange};

/// What the editor answers a command with: the changes it applied, for every
/// mirror to apply in order, and the state of the history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EditResponse {
    pub changes: Vec<LayoutChange>,
    /// The subjects the changes created, for a selection to move to.
    pub created: Vec<Subject>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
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
    /// Entries before `position` are applied; those at and after it have
    /// been undone and can be redone.
    position: usize,
    /// The position at which the layout is as it was last saved, if the
    /// history still reaches it.
    saved_position: Option<usize>,
}

impl LayoutEditor {
    /// Starts editing `layout` with an empty history, as loading a layout
    /// does.
    pub fn new(layout: Layout) -> Self {
        LayoutEditor {
            layout,
            history: Vec::new(),
            position: 0,
            saved_position: Some(0),
        }
    }

    /// Starts editing a layout that differs from what was last saved: a
    /// working copy with unsaved changes. It stays dirty until it is saved.
    pub fn unsaved(layout: Layout) -> Self {
        LayoutEditor {
            saved_position: None,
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
        self.position > 0
    }

    pub fn can_redo(&self) -> bool {
        self.position < self.history.len()
    }

    /// Whether the layout differs from what was last saved.
    pub fn is_dirty(&self) -> bool {
        self.saved_position != Some(self.position)
    }

    /// Records that the layout as it stands has been saved.
    pub fn mark_saved(&mut self) {
        self.saved_position = Some(self.position);
    }

    /// Resolves `command` without applying it: the query an edit in progress
    /// uses to learn whether its picks form a valid command and what else it
    /// would touch.
    pub fn resolve(&self, command: &LayoutCommand) -> Result<Vec<LayoutChange>, Rejection> {
        match command {
            LayoutCommand::Undo => {
                if !self.can_undo() {
                    return Err(Rejection::NothingToUndo);
                }
                Ok(LayoutChange::inverses(
                    &self.history[self.position - 1].changes,
                ))
            }
            LayoutCommand::Redo => {
                let entry = self
                    .history
                    .get(self.position)
                    .ok_or(Rejection::NothingToRedo)?;
                Ok(entry.changes.clone())
            }
            _ => resolve(&self.layout, command),
        }
    }

    /// Resolves and applies `command`. On a rejection nothing has changed. A
    /// command that resolves to no changes succeeds and leaves no history.
    pub fn command(&mut self, command: LayoutCommand) -> Result<EditResponse, Rejection> {
        let changes = self.resolve(&command)?;
        match command {
            LayoutCommand::Undo => self.position -= 1,
            LayoutCommand::Redo => self.position += 1,
            command => {
                if !changes.is_empty() {
                    // A saved position among the entries dropped here is
                    // out of reach for good.
                    if self
                        .saved_position
                        .is_some_and(|saved| saved > self.position)
                    {
                        self.saved_position = None;
                    }
                    self.history.truncate(self.position);
                    self.history.push(HistoryEntry {
                        command,
                        changes: changes.clone(),
                    });
                    self.position += 1;
                }
            }
        }
        self.layout
            .apply_all(&changes)
            .expect("resolved changes fit the layout they were resolved against");
        Ok(self.response(changes))
    }

    fn response(&self, changes: Vec<LayoutChange>) -> EditResponse {
        EditResponse {
            created: interaction::created(&changes),
            changes,
            can_undo: self.can_undo(),
            can_redo: self.can_redo(),
            dirty: self.is_dirty(),
        }
    }
}
