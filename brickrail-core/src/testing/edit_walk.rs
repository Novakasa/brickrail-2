//! The edit walk: a seeded random walk of layout commands through the
//! editing harness. Each command is generated against the layout as it
//! stands, mostly from what the layout has and now and then from what it may
//! not have, so the walk exercises the resolver's cascades and rejections
//! against one another. The harness checks the layout after every command;
//! the walk adds the undo round trip and the batch check.
//!
//! Resolving is a pure function of the layout and the command, so a failing
//! step is reproduced by the layout before it and its command alone. Both
//! are printed when a walk panics.

use std::collections::{BTreeMap, BTreeSet};

use crate::editing::{LayoutCommand, LayoutEditor};
use crate::layout::Layout;
use crate::layout::block::{BlockData, DirectedBlockConfig};
use crate::layout::destination::Destination;
use crate::layout::hub::{Binding, HubData, PulseMotorData};
use crate::layout::marker::MarkerData;
use crate::layout::strategy::{Strategy, StrategyPolicy};
use crate::layout::switch::{BranchMapping, SwitchData};
use crate::layout::train::{TrainData, TrainHardware, TrainMotor};
use crate::primitives::*;
use crate::simulation::strategy::splitmix64;
use crate::time::Duration;

use super::EditClient;

const ORIENTATIONS: [Orientation; 6] = [
    Orientation::NS,
    Orientation::NE,
    Orientation::NW,
    Orientation::SE,
    Orientation::SW,
    Orientation::EW,
];

const COLORS: [MarkerColor; 4] = [
    MarkerColor::None,
    MarkerColor::Red,
    MarkerColor::Green,
    MarkerColor::Blue,
];

const SPEEDS: [TrainSpeed; 3] = [TrainSpeed::Slow, TrainSpeed::Cruise, TrainSpeed::Fast];

/// Trains, destinations, strategies, hubs and pulse motors draw their IDs from a pool this
/// small, so that commands keep landing on entries that exist.
const ID_POOL: usize = 4;

/// A deterministic stream of draws from a seed.
pub struct Draws {
    seed: u64,
    step: u64,
}

impl Draws {
    pub fn new(seed: u64) -> Self {
        Draws { seed, step: 0 }
    }

    fn next(&mut self) -> u64 {
        let value = splitmix64(self.seed, self.step);
        self.step += 1;
        value
    }

    /// A number in `0..n`.
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn of<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    /// One of `items`, or none when there are none.
    fn pick<T>(&mut self, items: impl ExactSizeIterator<Item = T>) -> Option<T> {
        let len = items.len();
        if len == 0 {
            return None;
        }
        let index = self.below(len);
        { items }.nth(index)
    }

    fn id(&mut self) -> u32 {
        self.below(ID_POOL) as u32 + 1
    }
}

/// A track somewhere on a small grid, whether or not the layout has it.
fn any_track(draws: &mut Draws) -> TrackID {
    let cell = CellID::new(draws.below(8) as i32, draws.below(4) as i32, 0);
    TrackID::new(cell, draws.of(&ORIENTATIONS))
}

/// A track of the layout, or now and then one it may not have.
fn track(layout: &Layout, draws: &mut Draws) -> TrackID {
    if draws.one_in(10) {
        return any_track(draws);
    }
    match draws.pick(layout.tracks.iter()) {
        Some(track) => *track,
        None => any_track(draws),
    }
}

fn directed(layout: &Layout, draws: &mut Draws) -> DirectedTrackID {
    let direction = draws.of(&[TrackDirection::First, TrackDirection::Last]);
    DirectedTrackID::new(track(layout, draws), direction)
}

/// A run of tracks leading out of one end of a track, each fitting the one
/// before it. Now and then a track that does not fit.
fn run(layout: &Layout, draws: &mut Draws) -> Vec<TrackID> {
    let mut at = directed(layout, draws);
    let mut tracks = vec![at.track];
    for _ in 0..draws.below(4) {
        if draws.one_in(20) {
            tracks.push(any_track(draws));
            break;
        }
        let back = at.to_cardinal().opposite();
        let fitting: Vec<Orientation> = ORIENTATIONS
            .into_iter()
            .filter(|orientation| orientation.get_direction_to(back).is_some())
            .collect();
        let next = TrackID::new(
            at.track.cell.get_neighbor(at.to_cardinal()),
            draws.of(&fitting),
        );
        at = next
            .get_directed_to(back)
            .expect("the orientation was chosen to face back")
            .opposite();
        tracks.push(next);
    }
    tracks
}

/// A chain of directed tracks following the layout's connections from a
/// track, as a block section would.
fn chain(layout: &Layout, draws: &mut Draws) -> Vec<DirectedTrackID> {
    let mut at = directed(layout, draws);
    let mut section = vec![at];
    for _ in 0..draws.below(5) {
        let onward: Vec<DirectedTrackID> = layout
            .connections
            .iter()
            .filter_map(|conn| {
                if conn.track_a == at {
                    Some(conn.track_b.opposite())
                } else if conn.track_b == at {
                    Some(conn.track_a.opposite())
                } else {
                    None
                }
            })
            .collect();
        let Some(next) = draws.pick(onward.into_iter()) else {
            break;
        };
        at = next;
        section.push(at);
    }
    section
}

/// A connection between a track and one beside it where the two fit, else a
/// portal between any two track ends.
fn connection(layout: &Layout, draws: &mut Draws) -> TrackConnectionID {
    let from = track(layout, draws);
    let beside: Vec<TrackConnectionID> = layout
        .tracks
        .iter()
        .filter_map(|to| from.get_connection_to(*to))
        .collect();
    match draws.pick(beside.into_iter()) {
        Some(conn) if !draws.one_in(4) => conn,
        _ => TrackConnectionID::new(directed(layout, draws), directed(layout, draws)),
    }
}

fn existing_connection(layout: &Layout, draws: &mut Draws) -> TrackConnectionID {
    if draws.one_in(10) {
        return connection(layout, draws);
    }
    match draws.pick(layout.connections.iter()) {
        Some(conn) => *conn,
        None => connection(layout, draws),
    }
}

/// A block of the layout, or now and then one it may not have.
fn block(layout: &Layout, draws: &mut Draws) -> BlockID {
    let made_up = draws.one_in(10);
    match draws.pick(layout.blocks.keys()) {
        Some(block) if !made_up => *block,
        _ => BlockID::new(any_track(draws), any_track(draws)),
    }
}

fn block_data(section: Vec<DirectedTrackID>, draws: &mut Draws) -> BlockData {
    BlockData {
        name: format!("block {}", draws.below(100)),
        section,
        aligned: DirectedBlockConfig {
            passthrough_speed: draws.of(&SPEEDS),
        },
        against: DirectedBlockConfig {
            passthrough_speed: draws.of(&SPEEDS),
        },
        passthrough_only: [BlockDirection::Aligned, BlockDirection::Against]
            .into_iter()
            .filter(|_| draws.one_in(4))
            .collect(),
        non_reversible: draws.one_in(4),
    }
}

/// New data for a block: its own section, either way round, or now and then
/// some other chain.
fn changed_block(layout: &Layout, block: BlockID, draws: &mut Draws) -> BlockData {
    let section = match layout.blocks.get(&block) {
        Some(data) if !draws.one_in(5) => {
            let direction = draws.of(&[BlockDirection::Aligned, BlockDirection::Against]);
            data.directed_section(direction)
        }
        _ => chain(layout, draws),
    };
    block_data(section, draws)
}

fn destination(layout: &Layout, draws: &mut Draws) -> Destination {
    // Now and then no block at all.
    let count = if draws.one_in(10) {
        0
    } else {
        1 + draws.below(3)
    };
    Destination {
        name: format!("destination {}", draws.below(100)),
        blocks: (0..count)
            .map(|_| {
                let heading: Option<BlockDirection> = draws.of(&[
                    None,
                    Some(BlockDirection::Aligned),
                    Some(BlockDirection::Against),
                ]);
                (block(layout, draws), heading)
            })
            .collect(),
    }
}

/// A destination of the layout, or now and then one it may not have.
fn destination_id(layout: &Layout, draws: &mut Draws) -> DestinationID {
    let made_up = draws.one_in(10);
    match draws.pick(layout.destinations.keys()) {
        Some(id) if !made_up => *id,
        _ => DestinationID(draws.id()),
    }
}

fn strategy(layout: &Layout, draws: &mut Draws) -> Strategy {
    let destinations = (0..draws.below(4))
        .map(|_| destination_id(layout, draws))
        .collect();
    let dwell = Duration::from_secs(draws.below(5) as u64);
    let policy = if draws.one_in(2) {
        StrategyPolicy::Schedule {
            destinations,
            dwell,
        }
    } else {
        StrategyPolicy::Random {
            destinations,
            dwell,
            seed: draws.next(),
        }
    };
    Strategy {
        name: format!("strategy {}", draws.below(100)),
        policy,
    }
}

fn train(layout: &Layout, draws: &mut Draws) -> TrainData {
    let strategy = match draws.below(4) {
        0 => None,
        1 => Some(StrategyID(draws.id())),
        _ => draws.pick(layout.strategies.keys()).copied(),
    };
    // A home in any block, another train's now and then, or in none.
    let home = match draws.below(3) {
        0 => None,
        _ => draws
            .pick(layout.blocks.keys())
            .map(|&block| DirectedBlockID {
                block,
                direction: if draws.below(2) == 0 {
                    BlockDirection::Aligned
                } else {
                    BlockDirection::Against
                },
            }),
    };
    let hardware = TrainHardware {
        motors: (0..draws.below(3))
            .map(|_| TrainMotor {
                binding: binding(layout, draws),
                inverted: draws.one_in(2),
            })
            .collect(),
        sensor_binding: binding(layout, draws),
        ..TrainHardware::default()
    };
    TrainData {
        name: format!("train {}", draws.below(100)),
        strategy,
        home,
        hardware,
    }
}

/// No binding, or one to a port of a hub of the layout, or now and then of a
/// hub it may not have. The ports are few, so that bindings meet.
fn binding(layout: &Layout, draws: &mut Draws) -> Option<Binding> {
    if draws.one_in(2) {
        return None;
    }
    let made_up = draws.one_in(10);
    let hub = match draws.pick(layout.hubs.keys()) {
        Some(hub) if !made_up => *hub,
        _ => HubID(draws.id()),
    };
    let port = draws.of(&[Port::A, Port::B, Port::C]);
    Some(Binding { hub, port })
}

fn pulse_motor(layout: &Layout, draws: &mut Draws) -> PulseMotorData {
    PulseMotorData {
        name: format!("pulse motor {}", draws.below(100)),
        binding: binding(layout, draws),
        inverted: draws.one_in(2),
        pulse_length: Duration::from_millis(100 * draws.below(10) as u64),
        pulse_strength: draws.below(101) as u8,
    }
}

/// A pulse motor of the layout, or now and then one it may not have.
fn pulse_motor_id(layout: &Layout, draws: &mut Draws) -> PulseMotorID {
    let made_up = draws.one_in(10);
    match draws.pick(layout.pulse_motors.keys()) {
        Some(id) if !made_up => *id,
        _ => PulseMotorID(draws.id()),
    }
}

/// A switch of the layout, or now and then a track end that may be none.
fn switch(layout: &Layout, draws: &mut Draws) -> SwitchID {
    let made_up = draws.one_in(10);
    match draws.pick(layout.switches.keys()) {
        Some(switch) if !made_up => *switch,
        _ => SwitchID(directed(layout, draws)),
    }
}

/// An entry for a switch: some pulse motors, and mappings for some of its
/// branches that give each of those pulse motors a state. Now and then a
/// mapping for a connection that may be no branch, or one that leaves the
/// pulse motors out.
fn switch_data(layout: &Layout, switch: SwitchID, draws: &mut Draws) -> SwitchData {
    let pulse_motors: BTreeSet<PulseMotorID> = (0..draws.below(3))
        .map(|_| pulse_motor_id(layout, draws))
        .collect();
    let mut branches = layout.branches(switch);
    if draws.one_in(10) {
        branches.push(existing_connection(layout, draws));
    }
    let mut branch_mappings = vec![];
    for branch in branches {
        if draws.one_in(3) {
            continue;
        }
        let mut pulse_motor_states = BTreeMap::new();
        for pulse_motor in &pulse_motors {
            if !draws.one_in(20) {
                pulse_motor_states.insert(*pulse_motor, draws.of(&[PulseState::A, PulseState::B]));
            }
        }
        branch_mappings.push(BranchMapping {
            branch,
            pulse_motor_states,
        });
    }
    SwitchData {
        pulse_motors,
        branch_mappings,
    }
}

/// A strategy of the layout, or now and then one it may not have, or none.
fn default_strategy(layout: &Layout, draws: &mut Draws) -> Option<StrategyID> {
    match draws.below(4) {
        0 => None,
        1 => Some(StrategyID(draws.id())),
        _ => draws.pick(layout.strategies.keys()).copied(),
    }
}

/// The next command of a walk over `layout`.
pub fn command(layout: &Layout, draws: &mut Draws) -> LayoutCommand {
    match draws.below(26) {
        0..=2 => LayoutCommand::AddTracks(run(layout, draws)),
        3 => LayoutCommand::RemoveTracks(
            (0..=draws.below(2)).map(|_| track(layout, draws)).collect(),
        ),
        4 => LayoutCommand::AddConnection(connection(layout, draws)),
        5 => LayoutCommand::RemoveConnection(existing_connection(layout, draws)),
        6 => LayoutCommand::SetMarker {
            track: track(layout, draws),
            marker: (!draws.one_in(3)).then(|| MarkerData {
                color: draws.of(&COLORS),
            }),
        },
        7..=9 => {
            let section = chain(layout, draws);
            LayoutCommand::AddBlock(block_data(section, draws))
        }
        10 => {
            let block = block(layout, draws);
            LayoutCommand::SetBlock {
                block,
                data: changed_block(layout, block, draws),
            }
        }
        11 => LayoutCommand::RemoveBlock(block(layout, draws)),
        12 => LayoutCommand::SetTrain {
            train: TrainID(draws.id()),
            data: (!draws.one_in(4)).then(|| train(layout, draws)),
        },
        13..=14 => LayoutCommand::SetDestination {
            destination: DestinationID(draws.id()),
            data: (!draws.one_in(4)).then(|| destination(layout, draws)),
        },
        15 => LayoutCommand::SetStrategy {
            strategy: StrategyID(draws.id()),
            data: (!draws.one_in(4)).then(|| strategy(layout, draws)),
        },
        // Each part is generated against the layout before the batch, so a
        // later part may meet what an earlier one changed.
        16 => LayoutCommand::Batch(
            (0..2 + draws.below(2))
                .map(|_| command(layout, draws))
                .collect(),
        ),
        17 => LayoutCommand::MoveTracks {
            tracks: (0..=draws.below(5)).map(|_| track(layout, draws)).collect(),
            dx: draws.below(5) as i32 - 2,
            dy: draws.below(5) as i32 - 2,
        },
        18 => LayoutCommand::SetDefaultStrategy(default_strategy(layout, draws)),
        19 => LayoutCommand::SetHub {
            hub: HubID(draws.id()),
            data: (!draws.one_in(4)).then(|| HubData {
                name: format!("hub {}", draws.below(100)),
            }),
        },
        20..=21 => LayoutCommand::SetPulseMotor {
            pulse_motor: PulseMotorID(draws.id()),
            data: (!draws.one_in(4)).then(|| pulse_motor(layout, draws)),
        },
        22..=23 => {
            let switch = switch(layout, draws);
            LayoutCommand::SetSwitch {
                switch,
                data: switch_data(layout, switch, draws),
            }
        }
        24 => LayoutCommand::SetProhibitedDirections {
            track: track(layout, draws),
            directions: [TrackDirection::First, TrackDirection::Last]
                .into_iter()
                .filter(|_| draws.one_in(2))
                .collect(),
        },
        _ if draws.one_in(2) => LayoutCommand::Undo,
        _ => LayoutCommand::Redo,
    }
}

/// Every kind of command a walk generates.
pub const KINDS: [&str; 20] = [
    "AddTracks",
    "RemoveTracks",
    "MoveTracks",
    "AddConnection",
    "RemoveConnection",
    "SetMarker",
    "SetProhibitedDirections",
    "AddBlock",
    "SetBlock",
    "RemoveBlock",
    "SetTrain",
    "SetDestination",
    "SetStrategy",
    "SetDefaultStrategy",
    "SetSwitch",
    "SetHub",
    "SetPulseMotor",
    "Batch",
    "Undo",
    "Redo",
];

fn kind(command: &LayoutCommand) -> &'static str {
    match command {
        LayoutCommand::AddTracks(_) => "AddTracks",
        LayoutCommand::RemoveTracks(_) => "RemoveTracks",
        LayoutCommand::MoveTracks { .. } => "MoveTracks",
        LayoutCommand::AddConnection(_) => "AddConnection",
        LayoutCommand::RemoveConnection(_) => "RemoveConnection",
        LayoutCommand::SetMarker { .. } => "SetMarker",
        LayoutCommand::SetProhibitedDirections { .. } => "SetProhibitedDirections",
        LayoutCommand::AddBlock(_) => "AddBlock",
        LayoutCommand::SetBlock { .. } => "SetBlock",
        LayoutCommand::RemoveBlock(_) => "RemoveBlock",
        LayoutCommand::SetTrain { .. } => "SetTrain",
        LayoutCommand::SetDestination { .. } => "SetDestination",
        LayoutCommand::SetStrategy { .. } => "SetStrategy",
        LayoutCommand::SetDefaultStrategy(_) => "SetDefaultStrategy",
        LayoutCommand::SetSwitch { .. } => "SetSwitch",
        LayoutCommand::SetHub { .. } => "SetHub",
        LayoutCommand::SetPulseMotor { .. } => "SetPulseMotor",
        LayoutCommand::Batch(_) => "Batch",
        LayoutCommand::Undo => "Undo",
        LayoutCommand::Redo => "Redo",
    }
}

/// How many commands of each kind the walks sent, accepted and rejected: the
/// evidence that the walks reached what they were meant to.
#[derive(Debug, Default)]
pub struct Tally {
    kinds: BTreeMap<&'static str, (usize, usize)>,
}

impl Tally {
    fn record(&mut self, command: &LayoutCommand, accepted: bool) {
        let (yes, no) = self.kinds.entry(kind(command)).or_default();
        if accepted {
            *yes += 1;
        } else {
            *no += 1;
        }
    }

    pub fn accepted(&self, kind: &str) -> usize {
        self.kinds.get(kind).map_or(0, |(yes, _)| *yes)
    }

    pub fn rejected(&self, kind: &str) -> usize {
        self.kinds.get(kind).map_or(0, |(_, no)| *no)
    }
}

/// Prints the step a walk panicked in.
struct Repro<'a> {
    seed: u64,
    step: usize,
    before: &'a Layout,
    command: &'a LayoutCommand,
}

impl Drop for Repro<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!(
                "edit walk failed: seed {}, step {}\ncommand: {:?}\nlayout before: {:?}",
                self.seed, self.step, self.command, self.before
            );
        }
    }
}

/// Applies a batch's parts one by one to a fresh editor over `before`. The
/// layout they leave, or none if one of them is rejected.
fn one_by_one(before: &Layout, parts: &[LayoutCommand]) -> Option<Layout> {
    let mut editor = LayoutEditor::new(before.clone());
    for part in parts {
        if matches!(part, LayoutCommand::Undo | LayoutCommand::Redo) {
            return None;
        }
        editor.apply_command(part.clone()).ok()?;
    }
    Some(editor.layout().clone())
}

/// Walks `steps` commands from `layout` under `seed`. Panics, naming the
/// step, when the harness finds the layout invalid or its mirror out of
/// step, when the resolver breaks one of its own assumptions, when an undo
/// does not restore the layout it undoes, or when a batch and its parts
/// disagree.
pub fn edit_walk(layout: Layout, seed: u64, steps: usize, tally: &mut Tally) -> EditClient {
    let mut draws = Draws::new(seed);
    let mut client = EditClient::new(layout);
    for step in 0..steps {
        let before = client.layout().clone();
        let command = command(&before, &mut draws);
        let _repro = Repro {
            seed,
            step,
            before: &before,
            command: &command,
        };
        let result = client.command(command.clone());
        tally.record(&command, result.is_ok());

        if let LayoutCommand::Batch(parts) = &command {
            let apart = one_by_one(&before, parts);
            match (&result, &apart) {
                (Ok(_), Some(layout)) => {
                    assert_eq!(client.layout(), layout, "a batch differs from its parts")
                }
                (Err(_), None) => {}
                _ => panic!("a batch and its parts disagree on acceptance"),
            }
        }

        let history = matches!(command, LayoutCommand::Undo | LayoutCommand::Redo);
        let changed = result.is_ok_and(|response| !response.changes.is_empty());
        if changed && !history && draws.one_in(3) {
            let after = client.layout().clone();
            client.undo();
            assert_eq!(*client.layout(), before, "undo did not restore the layout");
            client.redo();
            assert_eq!(*client.layout(), after, "redo did not restore the layout");
        }
    }
    client
}
