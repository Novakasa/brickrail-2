//! Control state as a renderer draws it: where each train is, what it
//! holds, and how the switches are set. Queries over a layout and the
//! control state that runs on it; a client asks them of its two mirrors.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use glam::Vec2;

use crate::driver::target_speed;
use crate::geometry::{LayoutView, Point, rail_along};
use crate::geometry::{sensor_past, track_centre};
use crate::interaction::{Handle, HandleShape, PanelZone, Shape, ShapePart, pick_handles};
use crate::layout::Layout;
use crate::leg_progress::LegProgress;
use crate::persistent::PersistentState;
use crate::primitives::{BlockDirection, BlockID, DestinationID, LogicalBlockID};
use crate::primitives::{DirectedTrackID, Facing, SwitchID, TrackID, TrainSpeed};
use crate::primitives::{TrackConnectionID, TrainID, Turn};
use crate::route::RouteLeg;
use crate::simulation::{Notice, Simulation, SimulationState, StrategyStatus, TrainState};
use crate::time::Time;

/// The symbol a train will have at the end of one of its committed legs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LegPanel {
    /// The symbol's line, as [`TrainControl::in_panel`], for the way round
    /// the train comes to be in the block.
    pub line: Vec<Point>,
    /// The way the train faces there: its sensor will be past the marker
    /// at that end the way the train travels.
    pub facing: Facing,
    /// What the train does in the block once it is there.
    pub leg_end: LegEnd,
}

/// What a train does in the block a committed leg ends in, by the driver's
/// speed rule ([`target_speed`]) and the leg queued after that one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum LegEnd {
    /// It drives on through at this speed, the leg's baked-in speed from
    /// its last marker: another leg with the same facing follows.
    Passes(TrainSpeed),
    /// It comes to a stand and turns around: a leg with the other facing
    /// follows.
    Turns,
    /// It comes to a stand: no leg follows.
    Stops,
}

/// A placed train in control mode. Rails are lines along the track, one or
/// several where a portal leaves a gap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrainControl {
    pub id: TrainID,
    pub name: String,
    /// The block the train last fully entered.
    pub position: LogicalBlockID,
    /// Whether the train is executing a leg.
    pub driving: bool,
    /// The block the leg a driving train is on ends in, the way round the
    /// train comes to be there.
    pub leg_to: Option<LogicalBlockID>,
    /// The speed a driving train's driver aims for, along
    /// [`TrainControl::heading`]: its [`target_speed`] as the train's legs
    /// and progress give it, not a measurement.
    pub speed: Option<TrainSpeed>,
    /// Every connection between two tracks the train holds, however the
    /// switches are set.
    pub held: Vec<TrackConnectionID>,
    /// The stretch of rail the train is in, as its connections in the order
    /// the train passes them: the whole section of its block
    /// while it stands, and while it drives the rail up to the marker whose
    /// hit comes next, from the marker before that one on the rail of its
    /// leg: the marker its sensor passed last. A train that turns around
    /// awaits that marker again: its stretch reaches from it to the next
    /// marker of the block on the side the train's body is on, or to the
    /// block's end. It is what the train's legs and its progress say,
    /// however the switches are set.
    pub stretch: Vec<TrackConnectionID>,
    /// The marker the train's sensor passed last: the one it stopped past
    /// while it stands.
    pub passed: Option<Point>,
    /// The train's sensor as it is marked: a little past that marker the
    /// way the train travels. A standing train's is there; a driving
    /// train's is somewhere between that marker and the one it awaits.
    pub sensor: Option<Point>,
    /// The marker whose hit a driving train awaits next.
    pub awaited: Option<Point>,
    /// Which way round a driving train travels: forward with its sensor
    /// leading, backward with it trailing. One that turns around travels
    /// the way it will face once it has.
    pub travels: Option<Facing>,
    /// The way a driving train goes: the rail of its committed legs from
    /// the last marker it passed, and before that the leg it is on as far
    /// back as the train still holds every track. One line for each connection,
    /// from track centre to track centre, in travel order. Rail the legs
    /// pass twice, as out and back round a reversal loop, is in it twice,
    /// once each way. A portal has no line.
    pub route: Vec<Vec<Point>>,
    /// How many of the route's lines lie behind the stretch the train is
    /// in.
    pub route_behind: usize,
    /// How many of the route's lines lie before the end of that stretch:
    /// those behind it and its own. A train that turns around has the
    /// stretch in its route the way it leaves by.
    pub route_awaited: usize,
    /// The blocks the train's plan leads to, if it has one, each with the
    /// heading it is to be reached with or `None` for any way round.
    pub destination: Option<BTreeMap<BlockID, Option<BlockDirection>>>,
    /// The destination of the layout that plan serves, where it serves one:
    /// a train sent somewhere directly has none.
    pub destination_source: Option<DestinationID>,
    /// The train's places in the panels of those blocks: in each the end
    /// its sensor is to stop at, or both ends where either will do. Trains
    /// heading for the same place of a block have the same point.
    pub goals: Vec<Point>,
    /// The train's symbol in the panel of the block it is in: a line along
    /// the middle of the panel, from the train's sensor toward its rear. The
    /// sensor is toward the end of the block it stopped at, or would have.
    /// Empty where the block has no panel.
    pub in_panel: Vec<Point>,
    /// The symbols a driving train will have along its committed legs, one
    /// in the panel of each block a leg ends in, in the order the train
    /// comes to them. None for a standing train, for a block with no panel
    /// or for the block the train is in, and one for a block the legs end
    /// in more than once: the first. The train is pointed at by each as by
    /// its own.
    pub leg_panels: Vec<LegPanel>,
    /// Whether the train follows a strategy: its own or the layout's default.
    pub has_strategy: bool,
    /// Whether that strategy runs, is paused or has failed.
    pub strategy_status: StrategyStatus,
    /// Until when the train dwells before its strategy sends it on.
    pub dwells_until: Option<Time>,
}

/// A switch in control mode: its branches and the one it is set to, if it
/// has a position.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SwitchControl {
    pub id: SwitchID,
    pub branches: Vec<TrackConnectionID>,
    pub position: Option<TrackConnectionID>,
    /// Where the branch it is set to leads.
    pub turn: Option<Turn>,
    /// The train a committed leg of which holds a pulse motor of the
    /// switch, which keeps it as it is set.
    pub held_by: Option<TrainID>,
}

/// A block in control mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BlockControl {
    pub id: BlockID,
    /// The train holding the block's tracks: one that stands in it, is on
    /// its way to it or has yet to leave it wholly.
    pub held_by: Option<TrainID>,
}

/// Control state as a renderer draws it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ControlView {
    pub trains: Vec<TrainControl>,
    pub switches: Vec<SwitchControl>,
    pub blocks: Vec<BlockControl>,
    pub notices: Vec<Notice>,
}

/// How wide a train's symbol is in a panel, to either side: as wide as a
/// renderer draws it, so that it is picked by all that shows of it.
pub const SYMBOL_HALF_WIDTH: f32 = 0.09;

/// Where a train is on the rail, as far as control state knows.
struct OnRail {
    stretch: Vec<TrackConnectionID>,
    passed: Option<Point>,
    sensor: Option<Point>,
    awaited: Option<Point>,
}

/// A leg's sensor trajectory cut at its markers: for each marker, its place
/// in the leg's path. Each marker lies further along the path than the one
/// before it, so a track the leg passes twice, out and back round a
/// reversal loop, gives two places to the marker on it.
fn marker_places(leg: &RouteLeg, path: &[DirectedTrackID]) -> Vec<usize> {
    let mut last = 0;
    let mut from = 0;
    leg.markers
        .iter()
        .map(|marker| {
            let ahead = path.get(from..).unwrap_or_default();
            if let Some(offset) = ahead.iter().position(|d| d.track == marker.track) {
                last = from + offset;
                from = last + 1;
            }
            last
        })
        .collect()
}

/// The speed a train is taken to drive at: see [`TrainControl::speed`].
fn speed(train: &TrainState) -> Option<TrainSpeed> {
    let TrainState::Driving {
        front_leg,
        progress,
        queued_legs,
    } = train
    else {
        return None;
    };
    let last = front_leg.markers.len().checked_sub(1)?;
    let passed = progress.marker_index.min(last);
    Some(target_speed(
        front_leg.markers[passed].speed,
        last - passed,
        front_leg.facing(),
        queued_legs.front().map(RouteLeg::facing),
    ))
}

/// The stretch a driving train is in, as two places in the path of its front
/// leg: see [`TrainControl::stretch`]. `marked` says whether a track has a
/// marker.
fn stretch_places(
    front_leg: &RouteLeg,
    progress: &LegProgress,
    path: &[DirectedTrackID],
    marked: impl Fn(TrackID) -> bool,
) -> (usize, usize) {
    let places = marker_places(front_leg, path);
    let awaited = places[(progress.marker_index + 1).min(places.len() - 1)];
    // A train that turns around came sensor first or sensor last: its body
    // is behind the marker the way it came, or ahead of it.
    if front_leg.is_reversal() && front_leg.start_block.facing == Facing::Backward {
        let after = (awaited + 1..path.len())
            .find(|&at| marked(path[at].track))
            .unwrap_or(path.len() - 1);
        return (awaited, after);
    }
    let before = (0..awaited)
        .rev()
        .find(|&at| marked(path[at].track))
        .unwrap_or(0);
    (before, awaited)
}

/// The way a train goes, and how many of its lines lie behind the stretch
/// the train is in and before the end of it: see [`TrainControl::route`].
/// `holds` says whether the train holds a track and `marked` whether a
/// track has a marker. A reversal leg moves the train nowhere and adds
/// nothing; the block it reverses in keeps the direction the train came
/// into it by.
fn route(
    train: &TrainState,
    holds: impl Fn(DirectedTrackID) -> bool,
    marked: impl Fn(TrackID) -> bool,
) -> (Vec<Vec<Point>>, usize, usize) {
    let TrainState::Driving {
        front_leg,
        progress,
        queued_legs,
    } = train
    else {
        return (Vec::new(), 0, 0);
    };
    let lines = |path: &[DirectedTrackID]| -> Vec<Vec<Point>> {
        path.windows(2).flat_map(rail_along).collect()
    };
    let mut paths = Vec::new();
    let (mut behind_lines, mut awaited_lines) = (0, 0);
    let front_path = front_leg.path();
    let (from, awaited) = stretch_places(front_leg, progress, &front_path, marked);
    if front_leg.is_reversal() {
        // The leg it leaves by begins with the block, the other way: the
        // stretch is the same tracks of it, counted from the other end.
        if let Some(next) = queued_legs.front().filter(|leg| !leg.is_reversal()) {
            let path = next.path();
            let mirrored = |at: usize| (front_path.len() - 1 - at).min(path.len() - 1);
            behind_lines = lines(&path[..=mirrored(awaited)]).len();
            awaited_lines = lines(&path[..=mirrored(from)]).len();
        }
    } else {
        let path = front_path;
        // Back from the marker, as far as the train holds every track.
        let behind = (0..from)
            .rev()
            .take_while(|&at| holds(path[at]) && holds(path[at + 1]))
            .last()
            .unwrap_or(from);
        behind_lines = lines(&path[behind..=from]).len();
        awaited_lines = lines(&path[behind..=awaited]).len();
        paths.push(path[behind..].to_vec());
    }
    // A leg begins with the block the leg before it ended with: that rail
    // is in the route already, unless the train turned around there and
    // leaves the block the other way.
    let mut driven_into = !front_leg.is_reversal();
    for leg in queued_legs {
        if leg.is_reversal() {
            driven_into = false;
            continue;
        }
        let path = leg.path();
        let skip = if driven_into {
            leg.start_block.section.len().saturating_sub(1)
        } else {
            0
        };
        paths.push(path[skip..].to_vec());
        driven_into = true;
    }
    let route = paths.iter().flat_map(|path| lines(path)).collect();
    (route, behind_lines, awaited_lines)
}

impl Layout {
    /// Where a train is on the rail: in the whole of its block, past its
    /// enter marker, while it stands, and between two markers of its leg
    /// while it drives. One that turns around is where it stood, past the
    /// marker it stopped past and awaits again.
    fn on_rail(&self, train: &TrainState) -> OnRail {
        let connections = |path: &[DirectedTrackID]| -> Vec<TrackConnectionID> {
            path.windows(2)
                .map(|pair| TrackConnectionID::new(pair[0], pair[1].opposite()))
                .collect()
        };
        match train {
            TrainState::Standing(position) => {
                let section = self
                    .blocks
                    .get(&position.block)
                    .map(|block| block.directed_section(position.direction));
                let sensor = self.standing_sensor(*position);
                OnRail {
                    stretch: section.map_or_else(Vec::new, |section| connections(&section)),
                    passed: sensor.map(|(marker, _)| marker.into()),
                    sensor: sensor.map(|(_, sensor)| sensor.into()),
                    awaited: None,
                }
            }
            TrainState::Driving {
                front_leg,
                progress,
                ..
            } => {
                let path = front_leg.path();
                let (before, awaited) = stretch_places(front_leg, progress, &path, |track| {
                    self.markers.contains_key(&track)
                });
                let places = marker_places(front_leg, &path);
                let at = |index: usize| places[index.min(places.len() - 1)];
                let marker = |index: usize| Point::from(track_centre(path[at(index)].track));
                let passed = progress.marker_index;
                let (last, sensor) = sensor_past(path[at(passed)]);
                // A train that turns around has yet to cross back over the
                // marker it stopped past: its sensor is where it stood.
                OnRail {
                    stretch: connections(&path[before..=awaited]),
                    passed: Some(last.into()),
                    sensor: Some(sensor.into()),
                    awaited: (passed + 1 < places.len()).then(|| marker(passed + 1)),
                }
            }
        }
    }

    /// Where the committed legs of a train end, in order, but for the
    /// block the train is in, and each block once, as the train first comes
    /// to be in it: where the train has the symbols it will have besides
    /// its own, each with what the train does there. See
    /// [`TrainControl::leg_panels`].
    fn leg_ends(train: &TrainState) -> Vec<(LogicalBlockID, LegEnd)> {
        let legs: Vec<&RouteLeg> = train.committed_legs().collect();
        let mut seen = BTreeSet::from([train.position_block().block]);
        legs.iter()
            .enumerate()
            .filter(|(_, leg)| seen.insert(leg.target_logical_block_id().block))
            .map(|(index, leg)| {
                let then = match legs.get(index + 1) {
                    None => LegEnd::Stops,
                    Some(next) if next.facing() != leg.facing() => LegEnd::Turns,
                    Some(_) => LegEnd::Passes(
                        leg.markers
                            .last()
                            .map_or(TrainSpeed::Cruise, |marker| marker.speed),
                    ),
                };
                (leg.target_logical_block_id(), then)
            })
            .collect()
    }

    /// A train's symbol in the panel of the block it is in: see
    /// [`TrainControl::in_panel`].
    fn in_panel(&self, position: LogicalBlockID) -> Vec<Point> {
        let Some(mut line) = self.block_symbol(position.block) else {
            return Vec::new();
        };
        // From the end the sensor is toward, back along the panel.
        if PanelZone::for_position(position) == PanelZone::Last {
            line.reverse();
        }
        line.into_iter().map(Point::from).collect()
    }

    /// The control state control would begin with on this layout, given
    /// what `recorded` has: every placed train standing where it is recorded
    /// or else in its home block, and every pulse motor in the state
    /// recorded for it. It is what there is to show of control state
    /// in edit mode, and the same queries show it.
    pub fn resting_state(&self, persistent_state: &PersistentState) -> SimulationState {
        Simulation::new(self.clone(), persistent_state)
            .state()
            .clone()
    }

    /// Every canvas handle with its shape, given control state: in control
    /// mode the state that runs, in edit mode the resting one. A switch's
    /// shape is about the branch it is set to. A placed train has, above its
    /// home ring, its symbol in the panel of the block it is in, and one
    /// that drives in the panel of each block a committed leg ends in too.
    pub fn control_handles(&self, state: &SimulationState) -> Vec<HandleShape> {
        let mut handles = self.handles();
        for one in &mut handles {
            if let Handle::Switch(switch) = one.handle {
                one.shape = self.switch_shape(switch, &state.pulse_motor_states);
            }
        }
        for (&id, train) in &state.train_states {
            // Where the train is and, for one that drives, where its legs
            // end: its symbol is in each of those panels.
            let parts: Vec<ShapePart> = std::iter::once(train.position_block())
                .chain(Self::leg_ends(train).into_iter().map(|(to, _)| to))
                .filter_map(|at| {
                    let line = self.in_panel(at);
                    let layer = self
                        .blocks
                        .get(&at.block)
                        .and_then(|block| block.section.first())
                        .map_or(0, |first| first.track.cell.l);
                    (!line.is_empty()).then_some(ShapePart::Band {
                        layer,
                        line,
                        half_width: SYMBOL_HALF_WIDTH,
                    })
                })
                .collect();
            if !parts.is_empty() {
                handles.push(HandleShape {
                    handle: Handle::Symbol(id),
                    shape: Shape { parts },
                });
            }
        }
        handles
    }

    /// The layout as a renderer draws it while control runs: its switches
    /// set as control state has them and its handles as
    /// [`Layout::control_handles`] has them.
    pub fn layout_view_in_state(&self, state: &SimulationState) -> LayoutView {
        LayoutView {
            handles: self.control_handles(state),
            ..self.layout_view(&state.pulse_motor_states)
        }
    }

    /// The pick stack for `point` on `layer`, given control state and the
    /// grips that show.
    pub fn pick_handles_in_state(
        &self,
        state: &SimulationState,
        grips: &[HandleShape],
        point: Vec2,
        layer: i32,
        tolerance: f32,
    ) -> Vec<Handle> {
        let mut handles = self.control_handles(state);
        handles.extend_from_slice(grips);
        pick_handles(&handles, point, layer, tolerance)
    }

    /// Control state as a renderer draws it.
    pub fn control_view(&self, state: &SimulationState) -> ControlView {
        let mut goals = self.goals(state);
        let trains = state
            .train_states
            .iter()
            .map(|(&id, train)| TrainControl {
                goals: goals.remove(&id).unwrap_or_default(),
                ..self.train_control(id, train, state)
            })
            .collect();
        let held_pulse_motors = state.held_pulse_motor_states(self);
        let switches = self
            .branches_by_track_end()
            .into_iter()
            .filter(|(switch, _)| self.switches.contains_key(switch))
            .map(|(id, branches)| {
                let position = self.switch_position(id, &state.pulse_motor_states);
                SwitchControl {
                    id,
                    turn: position.and_then(|position| position.turn_from(id.0.track)),
                    held_by: self.switches[&id]
                        .pulse_motors()
                        .find_map(|pulse_motor| held_pulse_motors.get(&pulse_motor))
                        .map(|&(_, train)| train),
                    branches,
                    position,
                }
            })
            .collect();
        let blocks = self
            .blocks
            .iter()
            .map(|(&id, block)| BlockControl {
                id,
                held_by: block
                    .section
                    .iter()
                    .find_map(|at| state.track_locks.get(&at.track).copied()),
            })
            .collect();
        ControlView {
            trains,
            switches,
            blocks,
            notices: state.notices.iter().copied().collect(),
        }
    }

    /// Each train's places in the panels of the blocks its plan leads to:
    /// in each block every end its sensor may stop at.
    fn goals(&self, state: &SimulationState) -> BTreeMap<TrainID, Vec<Point>> {
        let mut goals: BTreeMap<TrainID, Vec<Point>> = BTreeMap::new();
        for (&train, plan) in &state.plans {
            let ways: Vec<LogicalBlockID> = plan
                .destination
                .logical_blocks()
                .filter(|&way| !self.is_passthrough_only(way))
                .collect();
            for ways in ways.chunk_by(|a, b| a.block == b.block) {
                let zones: BTreeSet<PanelZone> = ways
                    .iter()
                    .map(|&way| PanelZone::for_position(way))
                    .collect();
                for zone in zones {
                    if let Some(at) = self.panel_place(ways[0].block, zone) {
                        goals.entry(train).or_default().push(at.into());
                    }
                }
            }
        }
        goals
    }

    fn train_control(
        &self,
        id: TrainID,
        train: &TrainState,
        state: &SimulationState,
    ) -> TrainControl {
        let data = self.trains.get(&id);
        let held = self
            .connections
            .iter()
            .filter(|conn| {
                [conn.track_a, conn.track_b]
                    .iter()
                    .all(|end| state.track_locks.get(&end.track) == Some(&id))
            })
            .copied()
            .collect();
        let strategy = state.strategy_states.get(&id);
        let on_rail = self.on_rail(train);
        let (route, route_behind, route_awaited) = route(
            train,
            |end| state.track_locks.get(&end.track) == Some(&id),
            |track| self.markers.contains_key(&track),
        );
        TrainControl {
            id,
            name: data.map(|data| data.name.clone()).unwrap_or_default(),
            position: train.position_block(),
            driving: !train.is_standing(),
            leg_to: match train {
                TrainState::Driving { front_leg, .. } => Some(front_leg.target_logical_block_id()),
                TrainState::Standing(_) => None,
            },
            speed: speed(train),
            held,
            stretch: on_rail.stretch,
            passed: on_rail.passed,
            sensor: on_rail.sensor,
            awaited: on_rail.awaited,
            travels: match train {
                TrainState::Driving { front_leg, .. } => Some(front_leg.facing()),
                TrainState::Standing(_) => None,
            },
            route,
            route_behind,
            route_awaited,
            goals: Vec::new(),
            in_panel: self.in_panel(train.position_block()),
            leg_panels: Self::leg_ends(train)
                .into_iter()
                .map(|(to, then)| LegPanel {
                    line: self.in_panel(to),
                    facing: to.facing,
                    leg_end: then,
                })
                .filter(|panel| !panel.line.is_empty())
                .collect(),
            destination: state
                .plans
                .get(&id)
                .map(|plan| plan.destination.blocks.clone()),
            destination_source: state
                .plans
                .get(&id)
                .and_then(|plan| plan.layout_destination_id),
            has_strategy: data.is_some_and(|data| self.followed_strategy(data).is_some()),
            strategy_status: strategy.map(|run| run.status).unwrap_or_default(),
            dwells_until: strategy.and_then(|run| run.next_destination_due),
        }
    }
}
