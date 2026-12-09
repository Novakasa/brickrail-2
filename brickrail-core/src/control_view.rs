//! Control state as a renderer draws it: where each train is, what it
//! holds, and how the switches are set. Queries over a layout and the
//! control state that runs on it; a client asks them of its two mirrors.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use glam::Vec2;

use crate::geometry::{LayoutView, Point, connection_shape, rail_along, rail_line};
use crate::geometry::{sensor_past, track_centre};
use crate::interaction::{Element, ElementShape, Part, pick};
use crate::layout::Layout;
use crate::primitives::{BlockID, LogicalBlockID, TrackConnectionID, TrainID};
use crate::primitives::{DirectedTrackID, SwitchID};
use crate::route::RouteLeg;
use crate::simulation::{Notice, SimulationState, TrainState};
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
    /// The rail of every connection between two tracks the train holds.
    pub held: Vec<Vec<Point>>,
    /// The stretch of rail the train is in: the whole section of its block
    /// while it stands, and while it drives the rail from the last marker
    /// its sensor passed to the one whose hit comes next.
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
    /// The way a driving train has yet to go: the rail of its committed
    /// legs from the last marker it passed, each line in travel order. A
    /// connection the legs pass twice, as round a reversal loop, is in it
    /// once, the way the train passes it first.
    pub route: Vec<Vec<Point>>,
    /// The blocks the train's plan leads to, if it has one.
    pub destination: Option<Vec<BlockID>>,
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

/// How wide a train's stretch is on the rail, to either side: as wide as a
/// renderer draws it, so that it is picked by all that shows of it.
pub const STRETCH_HALF_WIDTH: f32 = 0.22;

/// Where a train is on the rail, as far as control state knows.
struct OnRail {
    stretch: Vec<Vec<Point>>,
    passed: Option<Point>,
    sensor: Option<Point>,
    awaited: Option<Point>,
}

/// A leg's sensor trajectory cut at its markers: for each marker, its place
/// in the leg's path.
fn marker_places(leg: &RouteLeg, path: &[DirectedTrackID]) -> Vec<usize> {
    let mut from = 0;
    leg.markers
        .iter()
        .map(|marker| {
            let found = path[from..]
                .iter()
                .position(|directed| directed.track == marker.track)
                .map_or(from, |offset| from + offset);
            from = found;
            found
        })
        .collect()
}

/// The way a train has yet to go: see [`TrainControl::route`]. A reversal
/// leg moves the train nowhere and adds nothing; the block it reverses in
/// keeps the direction the train came into it by.
fn route(train: &TrainState) -> Vec<Vec<Point>> {
    let TrainState::Driving {
        front,
        progress,
        queued,
    } = train
    else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    if !front.is_reversal() {
        let path = front.path();
        let places = marker_places(front, &path);
        let from = places[progress.marker_index.min(places.len() - 1)];
        paths.push(path[from..].to_vec());
    }
    paths.extend(
        queued
            .iter()
            .filter(|leg| !leg.is_reversal())
            .map(RouteLeg::path),
    );
    let mut passed = BTreeSet::new();
    let mut lines = Vec::new();
    for path in paths {
        // Each run of connections not passed before is one stretch of rail.
        let mut run: Vec<DirectedTrackID> = Vec::new();
        for pair in path.windows(2) {
            let (a, b) = (pair[0].track, pair[1].track);
            if passed.insert((a.min(b), a.max(b))) {
                if run.is_empty() {
                    run.push(pair[0]);
                }
                run.push(pair[1]);
            } else {
                lines.extend(rail_along(&std::mem::take(&mut run)));
            }
        }
        lines.extend(rail_along(&run));
    }
    lines
}

impl Layout {
    /// Where a train is on the rail: in the whole of its block, past its
    /// enter marker, while it stands, and between two markers of its leg
    /// while it drives.
    fn on_rail(&self, train: &TrainState) -> OnRail {
        match train {
            TrainState::Standing(position) => {
                let section = self
                    .blocks
                    .get(&position.block)
                    .map(|block| block.directed_section(position.direction));
                let sensor = self.standing_sensor(*position);
                OnRail {
                    stretch: section.map_or_else(Vec::new, |section| rail_along(&section)),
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
                OnRail {
                    stretch: rail_along(&path[at(passed)..=at(passed + 1)]),
                    passed: Some(last.into()),
                    sensor: Some(sensor.into()),
                    awaited: (passed + 1 < places.len()).then(|| marker(passed + 1)),
                }
            }
        }
    }

    /// Every element with its shape while control runs. A placed train's
    /// shape is its capsule beside its home block and the stretch of rail
    /// the train is in: it is pointed at by either.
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
            for line in self.on_rail(train).stretch {
                one.shape.parts.push(Part::Band {
                    layer,
                    line,
                    half_width: STRETCH_HALF_WIDTH,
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
        let trains = state
            .trains
            .iter()
            .map(|(&id, train)| self.train_control(id, train, state))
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
                    .all(|end| state.locks.get(&end.track) == Some(&id))
            })
            .filter_map(|&conn| connection_shape(conn))
            .map(|shape| rail_line(&shape).into_iter().map(Point::from).collect())
            .collect();
        let strategy = state.strategies.get(&id);
        let on_rail = self.on_rail(train);
        TrainControl {
            id,
            name: data.map(|data| data.name.clone()).unwrap_or_default(),
            position: train.position(),
            driving: !train.is_standing(),
            held,
            stretch: on_rail.stretch,
            passed: on_rail.passed,
            sensor: on_rail.sensor,
            awaited: on_rail.awaited,
            route: route(train),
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
