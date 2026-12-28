//! What the interaction is decided from besides its own state: the layout
//! and control state as the client has them, and what the host and the UI
//! say that only deciding needs.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::editing::{self, LayoutCommand};
use crate::geometry::Compass;
use crate::interaction::SubjectKind;
use crate::layout::destination::Destination;
use crate::layout::{Layout, LayoutChange};
use crate::primitives::{BlockDirection, BlockID};
use crate::simulation::SimulationState;

/// What the host says of the editor's history, which a mirror lacks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct History {
    pub can_undo: bool,
    pub can_redo: bool,
    /// Whether the layout differs from its saved copy.
    pub has_unsaved_changes: bool,
}

/// The words that become the user's data: the name a new subject is given.
/// The UI has them, as it has every text.
pub trait Words {
    /// The `n`th numbered name of a named kind.
    fn new_name(&self, kind: SubjectKind, n: usize) -> String;
    /// The name of a destination that is a block reached with the heading
    /// that points `toward`.
    fn headed(&self, block: &str, toward: Compass) -> String;
    /// The `n`th of several that would have the same name.
    fn again(&self, name: &str, n: usize) -> String;
}

/// The layout and control state as the client has them: what the interaction
/// shows is derived from these and its own state.
#[derive(Clone, Copy)]
pub struct World<'a> {
    pub layout: &'a Layout,
    /// Control state: that of control mode, or the resting one of edit mode.
    pub state: &'a SimulationState,
    /// Whether control runs.
    pub control: bool,
}

/// What an input is decided from besides the interaction's own state: the
/// world, and what only deciding needs of the host and the UI.
#[derive(Clone, Copy)]
pub struct Given<'a> {
    pub world: World<'a>,
    pub history: History,
    pub words: &'a dyn Words,
}

/// Why a layout command is not to be had as things stand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Refusal {
    Rejected(editing::LayoutCommandRejection),
    /// It changes the track itself, which no simulation takes while control
    /// runs.
    ControlRuns,
}

/// What a command resolves to as a layout stands, refused as the host would
/// refuse it: `control` says whether control runs.
pub fn resolve(
    layout: &Layout,
    control: bool,
    command: &LayoutCommand,
) -> Result<Vec<LayoutChange>, Refusal> {
    let changes = editing::resolve_command(layout, command).map_err(Refusal::Rejected)?;
    if control && changes.iter().any(LayoutChange::is_structural) {
        return Err(Refusal::ControlRuns);
    }
    Ok(changes)
}

impl World<'_> {
    pub fn resolve(&self, command: &LayoutCommand) -> Result<Vec<LayoutChange>, Refusal> {
        resolve(self.layout, self.control, command)
    }

    pub fn refusal(&self, command: &LayoutCommand) -> Option<Refusal> {
        self.resolve(command).err()
    }
}

impl Given<'_> {
    /// The name a new subject of a named kind is given: the numbered one
    /// with the first number none of the kind has yet.
    pub(crate) fn new_name(&self, kind: SubjectKind) -> String {
        let layout = self.world.layout;
        let taken: BTreeSet<&str> = match kind {
            SubjectKind::Block => layout.blocks.values().map(|one| &*one.name).collect(),
            SubjectKind::Train => layout.trains.values().map(|one| &*one.name).collect(),
            SubjectKind::Destination => {
                layout.destinations.values().map(|one| &*one.name).collect()
            }
            SubjectKind::Strategy => layout.strategies.values().map(|one| &*one.name).collect(),
            _ => return String::new(),
        };
        (1..)
            .map(|n| self.words.new_name(kind, n))
            .find(|name| !taken.contains(&**name))
            .expect("some number is free")
    }

    /// A new destination that names one block, reached with a heading or any
    /// way round. Its name says which block, and which heading where it has
    /// one: the user's to change from then on.
    pub(crate) fn destination_of_block(
        &self,
        block: BlockID,
        heading: Option<BlockDirection>,
    ) -> Destination {
        let of = self
            .world
            .layout
            .blocks
            .get(&block)
            .map(|data| data.name.clone())
            .unwrap_or_default();
        let toward = heading
            .zip(self.world.layout.headings(block))
            .map(|(heading, headings)| match heading {
                BlockDirection::Aligned => headings.aligned,
                BlockDirection::Against => headings.against,
            });
        let base = toward.map_or(of.clone(), |toward| self.words.headed(&of, toward));
        let taken: BTreeSet<&str> = self
            .world
            .layout
            .destinations
            .values()
            .map(|one| &*one.name)
            .collect();
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| self.words.again(&base, n)))
            .find(|name| !taken.contains(&**name))
            .expect("some number is free");
        Destination {
            name,
            blocks: BTreeMap::from([(block, heading)]),
        }
    }
}

/// An id one more than the greatest of `taken`.
pub(crate) fn fresh<'a>(taken: impl Iterator<Item = &'a u32>) -> u32 {
    taken.max().map_or(0, |greatest| greatest + 1)
}
