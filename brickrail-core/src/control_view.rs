//! Control state as a renderer draws it: where each train is, what it
//! holds, and how the switches are set. Queries over a layout and the
//! control state that runs on it; a client asks them of its two mirrors.

use serde::{Deserialize, Serialize};

use glam::Vec2;

use crate::geometry::{LayoutView, Point, connection_shape, rail_along, rail_line};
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
    /// Where the sensor of a driving train is: the rail from the last
    /// marker it passed to the one whose hit comes next.
    pub range: Vec<Vec<Point>>,
    /// The body of a standing train on the rail of its position block, from
    /// its sensor's end.
    pub body: Option<Vec<Point>>,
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

/// How wide a train is on the rail, to either side.
const ON_RAIL_HALF_WIDTH: f32 = 0.14;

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

impl Layout {
    /// Where a train is on the rail: its body while it stands, its sensor
    /// range while it drives.
    fn on_rail(&self, train: &TrainState) -> (Option<Vec<Point>>, Vec<Vec<Point>>) {
        match train {
            TrainState::Standing(block) => (self.standing_body(*block), Vec::new()),
            TrainState::Driving {
                front, progress, ..
            } => {
                let path = front.path();
                let places = marker_places(front, &path);
                let at = |index: usize| places[index.min(places.len() - 1)];
                let range = &path[at(progress.marker_index)..=at(progress.marker_index + 1)];
                (None, rail_along(range))
            }
        }
    }

    /// Every element with its shape while control runs. A placed train's
    /// shape is its capsule beside its home block and, where the train is,
    /// its body or its sensor range on the rail: it is pointed at by either.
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
            let (body, range) = self.on_rail(train);
            for line in body.into_iter().chain(range) {
                one.shape.parts.push(Part::Band {
                    layer,
                    line,
                    half_width: ON_RAIL_HALF_WIDTH,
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
        let (body, range) = self.on_rail(train);
        TrainControl {
            id,
            name: data.map(|data| data.name.clone()).unwrap_or_default(),
            position: train.position(),
            driving: !train.is_standing(),
            held,
            range,
            body,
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
