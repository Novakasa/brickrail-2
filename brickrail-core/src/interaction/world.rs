//! What the interaction is decided from besides its own state: the layout
//! and control state as the client has them, and what the host and the UI
//! say that only deciding needs.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::editing::{self, LayoutCommand};
use crate::geometry::Compass;
use crate::hardware::HardwareMirror;
use crate::interaction::SubjectKind;
use crate::layout::destination::Destination;
use crate::layout::{Layout, LayoutChange};
use crate::primitives::{BlockDirection, BlockID};
use crate::session::SessionMode;
use crate::simulation::SimulationState;

/// What the host says of the editor's history, which a mirror lacks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct EditorHistoryStatus {
    pub can_undo: bool,
    pub can_redo: bool,
    /// Whether the layout differs from its saved copy.
    pub has_unsaved_changes: bool,
}

/// The words that become the user's data: the name a new subject is given.
/// The UI has them, as it has every text.
pub trait NameWording {
    /// The `n`th numbered name of a named kind.
    fn new_name(&self, kind: SubjectKind, n: usize) -> String;
    /// The name of a destination that is a block, reached with the heading
    /// that points `toward` or, for `None`, any way round.
    fn destination_name_for_block(&self, block: &str, toward: Option<Compass>) -> String;
    /// The name of the `n`th pulse motor made for a switch.
    fn pulse_motor_name_for_switch(&self, switch: &str, n: usize) -> String;
    /// The `n`th of several that would have the same name.
    fn repeated_name(&self, name: &str, n: usize) -> String;
}

/// The layout, control state and hardware state as the client has them,
/// with the mode its host's session is in: what the interaction shows is
/// derived from these and its own state.
#[derive(Clone, Copy)]
pub struct ClientWorld<'a> {
    pub layout: &'a Layout,
    /// Control state: that of control mode, or the resting one otherwise.
    pub control_state: &'a SimulationState,
    pub mode: SessionMode,
    pub hardware_state: &'a HardwareMirror,
    /// Whether the host has a transport: without one it rejects hub commands
    /// and every run is a virtual one.
    pub has_transport: bool,
    /// Whether persistent state has the layout virtual only, as edit mode knows
    /// it.
    pub layout_is_virtual_only: bool,
}

/// What an input is decided from besides the interaction's own state: the
/// world, and what only deciding needs of the host and the UI.
#[derive(Clone, Copy)]
pub struct InteractionEnvironment<'a> {
    pub world: ClientWorld<'a>,
    pub history: EditorHistoryStatus,
    pub name_wording: &'a dyn NameWording,
}

/// Why a layout command is not to be had as things stand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum LayoutCommandRefusal {
    Rejected(editing::LayoutCommandRejection),
    /// It changes the track itself, which no simulation takes while control
    /// runs.
    ControlRuns,
    /// The layout does not change in connecting mode.
    Connecting,
}

/// What a command resolves to as a layout stands, refused as the host would
/// refuse it in `mode`.
pub fn resolve(
    layout: &Layout,
    mode: SessionMode,
    command: &LayoutCommand,
) -> Result<Vec<LayoutChange>, LayoutCommandRefusal> {
    if mode == SessionMode::Connecting {
        return Err(LayoutCommandRefusal::Connecting);
    }
    let changes =
        editing::resolve_command(layout, command).map_err(LayoutCommandRefusal::Rejected)?;
    let control_runs = matches!(mode, SessionMode::Control { .. });
    if control_runs && changes.iter().any(LayoutChange::is_structural) {
        return Err(LayoutCommandRefusal::ControlRuns);
    }
    Ok(changes)
}

impl ClientWorld<'_> {
    /// Whether control runs.
    pub fn control_runs(&self) -> bool {
        matches!(self.mode, SessionMode::Control { .. })
    }

    /// Whether control ends by itself once the trains stand.
    pub fn control_ends_once_trains_stand(&self) -> bool {
        matches!(
            self.mode,
            SessionMode::Control {
                ends_once_trains_stand: true,
                ..
            }
        )
    }

    pub fn in_edit_mode(&self) -> bool {
        self.mode == SessionMode::Edit
    }

    pub fn resolve(
        &self,
        command: &LayoutCommand,
    ) -> Result<Vec<LayoutChange>, LayoutCommandRefusal> {
        resolve(self.layout, self.mode, command)
    }

    pub fn refusal(&self, command: &LayoutCommand) -> Option<LayoutCommandRefusal> {
        self.resolve(command).err()
    }
}

impl InteractionEnvironment<'_> {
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
            SubjectKind::Hub => layout.hubs.values().map(|one| &*one.name).collect(),
            SubjectKind::PulseMotor => layout.pulse_motors.values().map(|one| &*one.name).collect(),
            _ => return String::new(),
        };
        (1..)
            .map(|n| self.name_wording.new_name(kind, n))
            .find(|name| !taken.contains(&**name))
            .expect("some number is free")
    }

    /// A new destination that names one block, reached with a heading or any
    /// way round. Its name says that it is a destination, of which block,
    /// and with which heading where it has one: the user's to change from
    /// then on.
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
        let base = self.name_wording.destination_name_for_block(&of, toward);
        let taken: BTreeSet<&str> = self
            .world
            .layout
            .destinations
            .values()
            .map(|one| &*one.name)
            .collect();
        let name = std::iter::once(base.clone())
            .chain((2..).map(|n| self.name_wording.repeated_name(&base, n)))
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
