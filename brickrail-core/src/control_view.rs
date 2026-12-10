//! Control state as a renderer draws it: where each train is, what it
//! holds, and how the switches are set. Queries over a layout and the
//! control state that runs on it; a client asks them of its two mirrors.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use glam::Vec2;

use crate::driver::target_speed;
use crate::geometry::{LayoutView, Point, connection_shape, rail_along, rail_line};
use crate::geometry::{sensor_past, track_centre};
use crate::interaction::{Element, ElementShape, PanelZone, Part, pick};
use crate::layout::Layout;
use crate::persistent::PersistentState;
use crate::primitives::{BlockID, LogicalBlockID, TrackConnectionID, TrainID};
use crate::primitives::{DirectedTrackID, Facing, SwitchID, TrainSpeed};
use crate::route::RouteLeg;
use crate::simulation::{Notice, Simulation, SimulationState, TrainState};
use crate::time::Time;

/// A placed train in control mode. Rails are lines along the track, one or
/// several where a portal leaves a gap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrainControl {
    pub id: TrainID,
    pub name: String,
    /// The block the train last fully entered.
    pub position: LogicalBlockID,
    /// Whether the train is executing a leg.
    pub driving: bool,
    /// The speed a driving train's driver aims for, along
    /// [`TrainControl::heading`]: its [`target_speed`] as the train's legs
    /// and progress give it, not a measurement.
    pub speed: Option<TrainSpeed>,
    /// The rail of every connection between two tracks the train holds
    /// that a train can pass: a switch's branch the switch is not set to
    /// has none.
    pub held: Vec<Vec<Point>>,
    /// The stretch of rail the train is in: the whole section of its block
    /// while it stands, and while it drives the rail from the last marker
    /// its sensor passed to the one whose hit comes next. It breaks at a
    /// switch's branch the switch is not set to.
    pub stretch: Vec<Vec<Point>>,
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
    /// How many of the route's lines lie behind the marker the train passed
    /// last: the rest lead on from it.
    pub route_behind: usize,
    /// How many of the route's lines lie before the marker the train awaits
    /// next: those behind it and those of the stretch it is in.
    pub route_awaited: usize,
    /// The blocks the train's plan leads to, if it has one.
    pub destination: Option<Vec<BlockID>>,
    /// The train's places in the panels of those blocks: in each the end
    /// its sensor is to stop at, or both ends where either will do. Trains
    /// heading for the same place of a block have the same point.
    pub goals: Vec<Point>,
    /// The train's symbol in the panel of the block it is in: a line along
    /// the middle of the panel, from the train's sensor toward its rear. The
    /// sensor is toward the end of the block it stopped at, or would have.
    /// Empty where the block has no panel.
    pub in_panel: Vec<Point>,
    /// Whether the layout assigns the train a strategy.
    pub has_strategy: bool,
    /// Whether that strategy runs.
    pub strategy_running: bool,
    /// Until when the train dwells before its strategy sends it on.
    pub dwells_until: Option<Time>,
}

/// A switch in control mode: its branches and the one it is set to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwitchControl {
    pub id: SwitchID,
    pub branches: Vec<TrackConnectionID>,
    pub position: TrackConnectionID,
    /// The train holding the switch's track, which keeps it as it is set.
    pub held_by: Option<TrainID>,
}

/// Control state as a renderer draws it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ControlView {
    pub trains: Vec<TrainControl>,
    pub switches: Vec<SwitchControl>,
    pub notices: Vec<Notice>,
}

/// How wide a train's symbol is in a panel, to either side: as wide as a
/// renderer draws it, so that it is picked by all that shows of it.
pub const SYMBOL_HALF_WIDTH: f32 = 0.09;

/// Where a train is on the rail, as far as control state knows.
struct OnRail {
    stretch: Vec<Vec<Point>>,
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
        front,
        progress,
        queued,
    } = train
    else {
        return None;
    };
    let last = front.markers.len().checked_sub(1)?;
    let passed = progress.marker_index.min(last);
    Some(target_speed(
        front.markers[passed].speed,
        last - passed,
        front.facing(),
        queued.front().map(RouteLeg::facing),
    ))
}

/// The way a train goes, and how many of its lines lie behind the marker
/// the train passed last and before the one it awaits: see
/// [`TrainControl::route`]. `holds` says whether
/// the train holds a track. A reversal leg moves the train nowhere and adds
/// nothing; the block it reverses in keeps the direction the train came
/// into it by.
fn route(
    train: &TrainState,
    holds: impl Fn(DirectedTrackID) -> bool,
) -> (Vec<Vec<Point>>, usize, usize) {
    let TrainState::Driving {
        front,
        progress,
        queued,
    } = train
    else {
        return (Vec::new(), 0, 0);
    };
    let lines = |path: &[DirectedTrackID]| -> Vec<Vec<Point>> {
        path.windows(2).flat_map(rail_along).collect()
    };
    let mut paths = Vec::new();
    let (mut behind_lines, mut awaited_lines) = (0, 0);
    if !front.is_reversal() {
        let path = front.path();
        let places = marker_places(front, &path);
        let place = |index: usize| places[index.min(places.len() - 1)];
        let (from, awaited) = (
            place(progress.marker_index),
            place(progress.marker_index + 1),
        );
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
    let mut driven_into = !front.is_reversal();
    for leg in queued {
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
    fn on_rail(&self, train: &TrainState, unset: &[TrackConnectionID]) -> OnRail {
        // The rail along a path where a train can pass: it breaks at a
        // switch's branch the switch is not set to.
        let passable = |path: &[DirectedTrackID]| -> Vec<Vec<Point>> {
            path.chunk_by(|&from, &to| {
                !unset.contains(&TrackConnectionID::new(from, to.opposite()))
            })
            .flat_map(rail_along)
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
                    stretch: section.map_or_else(Vec::new, |section| passable(&section)),
                    passed: sensor.map(|(marker, _)| marker.into()),
                    sensor: sensor.map(|(_, sensor)| sensor.into()),
                    awaited: None,
                }
            }
            TrainState::Driving {
                front, progress, ..
            } => {
                let path = front.path();
                let places = marker_places(front, &path);
                let at = |index: usize| places[index.min(places.len() - 1)];
                let marker = |index: usize| Point::from(track_centre(path[at(index)].track));
                let passed = progress.marker_index;
                let (last, sensor) = sensor_past(path[at(passed)]);
                // A train that turns around has yet to cross back over the
                // marker it stopped past: its sensor is where it stood.
                OnRail {
                    stretch: passable(&path[at(passed)..=at(passed + 1)]),
                    passed: Some(last.into()),
                    sensor: Some(sensor.into()),
                    awaited: (passed + 1 < places.len()).then(|| marker(passed + 1)),
                }
            }
        }
    }

    /// A train's symbol in the panel of the block it is in: see
    /// [`TrainControl::in_panel`].
    fn in_panel(&self, position: LogicalBlockID) -> Vec<Point> {
        let Some(mut line) = self.block_symbol(position.block) else {
            return Vec::new();
        };
        // From the end the sensor is toward, back along the panel.
        if PanelZone::of(position) == PanelZone::Last {
            line.reverse();
        }
        line.into_iter().map(Point::from).collect()
    }

    /// The control state control would begin with on this layout, given
    /// what `recorded` has: every placed train standing where it is recorded
    /// or else in its home block, and every switch as it is recorded or else
    /// at its default branch. It is what there is to show of control state
    /// in edit mode, and the same queries show it.
    pub fn resting(&self, recorded: &PersistentState) -> SimulationState {
        Simulation::new(self.clone(), recorded).state().clone()
    }

    /// Every element with its shape, given control state: in control mode
    /// the state that runs, in edit mode the resting one. A placed train's
    /// shape is its home ring in the panel of its home block and its symbol
    /// in the panel of the block it is in: it is pointed at by either.
    pub fn control_elements(&self, state: &SimulationState) -> Vec<ElementShape> {
        let mut elements = self.elements();
        for one in &mut elements {
            let Element::Train(id) = one.element else {
                continue;
            };
            let Some(train) = state.train(id) else {
                continue;
            };
            let layer = self
                .blocks
                .get(&train.position().block)
                .and_then(|block| block.section.first())
                .map_or(0, |first| first.track.cell.l);
            let line = self.in_panel(train.position());
            if !line.is_empty() {
                one.shape.parts.push(Part::Band {
                    layer,
                    line,
                    half_width: SYMBOL_HALF_WIDTH,
                });
            }
        }
        elements
    }

    /// The layout as a renderer draws it while control runs: its switches
    /// set as control state has them and its elements as
    /// [`Layout::control_elements`] has them.
    pub fn view_in(&self, state: &SimulationState) -> LayoutView {
        LayoutView {
            elements: self.control_elements(state),
            ..self.view(&state.switches)
        }
    }

    /// The pick stack for `point` on `layer` while control runs.
    pub fn pick_in(
        &self,
        state: &SimulationState,
        point: Vec2,
        layer: i32,
        tolerance: f32,
    ) -> Vec<Element> {
        pick(&self.control_elements(state), point, layer, tolerance)
    }

    /// Control state as a renderer draws it.
    pub fn control_view(&self, state: &SimulationState) -> ControlView {
        let unset = self.unset_branches(&state.switches);
        let mut goals = self.goals(state);
        let trains = state
            .trains
            .iter()
            .map(|(&id, train)| TrainControl {
                goals: goals.remove(&id).unwrap_or_default(),
                ..self.train_control(id, train, state, &unset)
            })
            .collect();
        let switches = self
            .branches_by_end()
            .into_iter()
            .filter(|(switch, _)| self.switches.contains_key(switch))
            .filter_map(|(id, branches)| {
                let position = Layout::switch_position(id, &branches, &state.switches)?;
                Some(SwitchControl {
                    id,
                    held_by: state.locks.get(&id.0.track).copied(),
                    branches,
                    position,
                })
            })
            .collect();
        ControlView {
            trains,
            switches,
            notices: state.notices.iter().copied().collect(),
        }
    }

    /// Each train's places in the panels of the blocks its plan leads to:
    /// in each block every end its sensor may stop at.
    fn goals(&self, state: &SimulationState) -> BTreeMap<TrainID, Vec<Point>> {
        let mut goals: BTreeMap<TrainID, Vec<Point>> = BTreeMap::new();
        for (&train, plan) in &state.plans {
            let ways: Vec<LogicalBlockID> = plan.destination.blocks.iter().copied().collect();
            for ways in ways.chunk_by(|a, b| a.block == b.block) {
                let zones: BTreeSet<PanelZone> =
                    ways.iter().map(|&way| PanelZone::of(way)).collect();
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
        unset: &[TrackConnectionID],
    ) -> TrainControl {
        let data = self.trains.get(&id);
        let held = self
            .connections
            .iter()
            .filter(|conn| {
                [conn.track_a, conn.track_b]
                    .iter()
                    .all(|end| state.locks.get(&end.track) == Some(&id))
            })
            .filter(|conn| !unset.contains(conn))
            .filter_map(|&conn| connection_shape(conn))
            .map(|shape| rail_line(&shape).into_iter().map(Point::from).collect())
            .collect();
        let strategy = state.strategies.get(&id);
        let on_rail = self.on_rail(train, unset);
        let (route, route_behind, route_awaited) =
            route(train, |end| state.locks.get(&end.track) == Some(&id));
        TrainControl {
            id,
            name: data.map(|data| data.name.clone()).unwrap_or_default(),
            position: train.position(),
            driving: !train.is_standing(),
            speed: speed(train),
            held,
            stretch: on_rail.stretch,
            passed: on_rail.passed,
            sensor: on_rail.sensor,
            awaited: on_rail.awaited,
            travels: match train {
                TrainState::Driving { front, .. } => Some(front.facing()),
                TrainState::Standing(_) => None,
            },
            route,
            route_behind,
            route_awaited,
            goals: Vec::new(),
            in_panel: self.in_panel(train.position()),
            destination: state.plans.get(&id).map(|plan| {
                let mut blocks: Vec<BlockID> =
                    plan.destination.blocks.iter().map(|b| b.block).collect();
                blocks.dedup();
                blocks
            }),
            has_strategy: data.is_some_and(|data| data.strategy.is_some()),
            strategy_running: strategy.is_some_and(|run| run.running),
            dwells_until: strategy.and_then(|run| run.due),
        }
    }
}
