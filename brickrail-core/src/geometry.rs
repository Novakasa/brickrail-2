//! Geometry queries for a renderer and an editor: where tracks and
//! connections lie, which slot or track is nearest a point. Positions are in
//! cell units with cell centres on integer coordinates and north as +y. See
//! the "Grid", "Tracks" and "Connections" sections of `docs/design/layout.md`.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::interaction::{HandleShape, points};
use crate::layout::Layout;
use crate::layout::switch::PulseMotorStates;
use crate::primitives::{
    BlockID, Cardinal, CellID, DirectedBlockID, DirectedTrackID, Facing, LogicalBlockID,
    MarkerColor, Orientation, SwitchID, TrackConnectionID, TrackDirection, TrackID, TrainID,
};

pub type Point = [f32; 2];

/// How much of each chord the arc of a bending connection takes on either
/// side of the corner: a diagonal's half-chord.
pub(crate) const ARC_TANGENT: f32 = core::f32::consts::SQRT_2 / 4.0;

/// A slot: the middle of the side a cell shares with a neighbour. Normalized
/// to the north or east side of its cell, so one slot has one identity.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SlotID {
    pub cell: CellID,
    pub side: Cardinal,
}

impl SlotID {
    pub fn new(cell: CellID, side: Cardinal) -> Self {
        match side {
            Cardinal::N | Cardinal::E => SlotID { cell, side },
            Cardinal::S | Cardinal::W => SlotID {
                cell: cell.get_neighbor(side),
                side: side.opposite(),
            },
        }
    }

    pub fn position(&self) -> Vec2 {
        self.cell.get_vec2() + 0.5 * self.side.get_vec2()
    }

    /// The direction across the cell side the slot is the middle of: the
    /// way track runs through the slot.
    pub fn across(&self) -> Vec2 {
        self.side.get_vec2()
    }

    /// The slot nearest to `point` on `layer`.
    pub fn nearest(point: Vec2, layer: i32) -> Self {
        let cell = CellID::new(point.x.round() as i32, point.y.round() as i32, layer);
        let off = point - cell.get_vec2();
        let side = match (off.x.abs() > off.y.abs(), off.x > 0.0, off.y > 0.0) {
            (true, true, _) => Cardinal::E,
            (true, false, _) => Cardinal::W,
            (false, _, true) => Cardinal::N,
            (false, _, false) => Cardinal::S,
        };
        SlotID::new(cell, side)
    }

    /// The two cells this slot lies between, each with the side the slot is
    /// on.
    fn cells(&self) -> [(CellID, Cardinal); 2] {
        [
            (self.cell, self.side),
            (self.cell.get_neighbor(self.side), self.side.opposite()),
        ]
    }
}

/// The slots a straight pointer movement on `layer` crosses, in order: one
/// for every cell side the movement passes through, wherever along the side
/// it does. A pointer picks a slot by crossing its side, so a movement along
/// a row of cells picks the row's slots however far off the centres it runs.
pub fn slots_crossed(from: Vec2, to: Vec2, layer: i32) -> Vec<SlotID> {
    // Cell sides lie on the half-integers of each axis. A coordinate belongs
    // to the cell it rounds to, so a movement crosses the sides between the
    // cells its two ends round to: a pointer resting exactly on a side has
    // crossed it or not, never neither on the way in and on the way out.
    let borders = |a: f32, b: f32| {
        let (a, b) = (a.round() as i32, b.round() as i32);
        (a.min(b)..a.max(b)).map(|k| (k, k as f32 + 0.5))
    };
    let delta = to - from;
    let mut crossings: Vec<(f32, SlotID)> = Vec::new();
    for (k, border) in borders(from.x, to.x) {
        let t = (border - from.x) / delta.x;
        let row = (from.y + t * delta.y).round() as i32;
        crossings.push((t, SlotID::new(CellID::new(k, row, layer), Cardinal::E)));
    }
    for (k, border) in borders(from.y, to.y) {
        let t = (border - from.y) / delta.y;
        let column = (from.x + t * delta.x).round() as i32;
        crossings.push((t, SlotID::new(CellID::new(column, k, layer), Cardinal::N)));
    }
    crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
    crossings.into_iter().map(|(_, slot)| slot).collect()
}

/// The tracks a sequence of picked slots lays, as runs in which each track
/// connects to the one before it: every two consecutive slots of one cell
/// lay the track that joins them. A new run starts where consecutive slots
/// share no cell, and where two consecutive tracks do not connect, as when
/// the pointer leaves a cell by the side it came in through.
pub fn runs_through(slots: &[SlotID]) -> Vec<Vec<TrackID>> {
    let mut runs: Vec<Vec<TrackID>> = vec![Vec::new()];
    for pair in slots.windows(2) {
        if pair[0] == pair[1] {
            continue;
        }
        let run = runs.last_mut().expect("there is always a current run");
        match (track_joining(pair[0], pair[1]), run.last()) {
            (None, _) => runs.push(Vec::new()),
            (Some(track), None) => run.push(track),
            (Some(track), Some(&last)) if last == track => {}
            (Some(track), Some(last)) if last.get_connection_to(track).is_some() => run.push(track),
            (Some(track), Some(_)) => runs.push(vec![track]),
        }
    }
    runs.retain(|run| !run.is_empty());
    runs
}

/// The track that joins two slots, if they are different slots of one cell.
pub fn track_joining(a: SlotID, b: SlotID) -> Option<TrackID> {
    for (cell_a, side_a) in a.cells() {
        for (cell_b, side_b) in b.cells() {
            if cell_a == cell_b
                && let Some(orientation) = Orientation::from_cardinals(side_a, side_b)
            {
                return Some(TrackID::new(cell_a, orientation));
            }
        }
    }
    None
}

/// Where the pointer is in a drawing gesture: the cell it is in and the
/// existing track under it, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct GestureEnd {
    pub cell: CellID,
    pub track: Option<TrackID>,
}

/// What a drawing gesture lays.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Stroke {
    /// Runs of tracks, each track connected to the one before it.
    pub runs: Vec<Vec<TrackID>>,
    /// The existing track the gesture started on and continues from, if it
    /// does.
    pub continued: Option<TrackID>,
    /// The existing track under the pointer that the gesture runs into, if
    /// it does.
    pub joined: Option<TrackID>,
}

/// The slots a track joins.
fn slots_of(track: TrackID) -> [SlotID; 2] {
    let (a, b) = track.orientation.get_cardinals();
    [SlotID::new(track.cell, a), SlotID::new(track.cell, b)]
}

/// The existing track at an end of a gesture, with its far slot, if the
/// slot crossed next to that end is one of the track's ends.
fn reached(track: Option<TrackID>, crossed: Option<&SlotID>) -> Option<(SlotID, TrackID)> {
    let (track, &crossed) = track.zip(crossed)?;
    let [a, b] = slots_of(track);
    match crossed {
        slot if slot == a => Some((b, track)),
        slot if slot == b => Some((a, track)),
        _ => None,
    }
}

/// What a drawing gesture lays: from the existing track it started on, if it
/// started on one, over the slots it has crossed since, to where it is. A cell gets a track once two
/// of its slots are crossed, so the cells the gesture starts and ends in get
/// none of their own. The existing track under the pointer at either end
/// makes the exception: a gesture that leaves its first cell by an end of
/// the track it started on continues from that track, and one that entered
/// the cell it is in by an end of the track under the pointer runs into it,
/// each as if the gesture had laid the track. Existing tracks passed on the
/// way are nothing special.
pub fn stroke(start: Option<TrackID>, crossed: &[SlotID], end: &GestureEnd) -> Stroke {
    let continued = reached(start, crossed.first());
    let joined = reached(end.track, crossed.last());
    let slots: Vec<SlotID> = continued
        .map(|(far_end, _)| far_end)
        .into_iter()
        .chain(crossed.iter().copied())
        .chain(joined.map(|(far_end, _)| far_end))
        .collect();
    Stroke {
        runs: runs_through(&slots),
        continued: continued.map(|(_, track)| track),
        joined: joined.map(|(_, track)| track),
    }
}

/// A slot whose crossing takes a drawing gesture on.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StrokeExit {
    pub slot: SlotID,
    pub position: Point,
    /// The direction the pointer crosses the slot's side in, out of its cell.
    pub toward: Point,
    /// How near the pointer is to crossing, and so to laying the track from
    /// the slot it entered by to this one: how far across the cell toward
    /// this side it is, from nothing on the side opposite to one on the side
    /// itself. Always nothing in the cell a gesture starts in, which gets no
    /// track.
    pub progress: f32,
}

/// The slot a drawing gesture crossed into the cell its pointer is in.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StrokeEntry {
    pub slot: SlotID,
    pub position: Point,
    /// The direction the gesture goes on in from the slot: across its side,
    /// into the cell the pointer is in.
    pub toward: Point,
}

/// Where a drawing gesture is and what it can do next from the cell the
/// pointer is in, for a renderer to hint at.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StrokeGuides {
    /// The slot the cell was entered by, if it was entered by one.
    pub entered: Option<StrokeEntry>,
    /// The ways on: all of the cell's slots but the one entered by.
    pub exits: Vec<StrokeExit>,
}

/// The guides for a gesture whose pointer is at `point`, having entered the
/// cell it is in by crossing `entered`, or having started there for `None`.
pub fn stroke_guides(point: Vec2, layer: i32, entered: Option<SlotID>) -> StrokeGuides {
    let cell = CellID::new(point.x.round() as i32, point.y.round() as i32, layer);
    let sides = [Cardinal::N, Cardinal::E, Cardinal::S, Cardinal::W]
        .into_iter()
        .map(|side| (SlotID::new(cell, side), side));
    let (by, exits): (Vec<_>, Vec<_>) = sides.partition(|&(slot, _)| Some(slot) == entered);
    let entered = by.first().map(|&(slot, side)| StrokeEntry {
        slot,
        position: slot.position().into(),
        toward: (-side.get_vec2()).into(),
    });
    // How far across the cell toward a side the pointer is: nothing on the
    // side opposite, one on the side itself.
    let progress = |side: Cardinal| {
        let distance = 0.5 - (point - cell.get_vec2()).dot(side.get_vec2());
        entered.map_or(0.0, |_| 1.0 - distance.clamp(0.0, 1.0))
    };
    StrokeGuides {
        entered,
        exits: exits
            .iter()
            .map(|&(exit, side)| StrokeExit {
                slot: exit,
                position: exit.position().into(),
                toward: side.get_vec2().into(),
                progress: progress(side),
            })
            .collect(),
    }
}

/// How far from a track's chord a pointer still counts as on the track.
const TRACK_REACH: f32 = 0.25;

/// A track's centre: the midpoint of its chord.
/// The way a directed track points: along its chord, toward the end it
/// heads for.
/// The way a train heads that travels a track in a direction.
pub fn track_heading(directed: DirectedTrackID) -> Compass {
    Compass::from_direction(chord(directed))
}

fn chord(directed: DirectedTrackID) -> Vec2 {
    SlotID::new(directed.track.cell, directed.to_cardinal()).position()
        - track_centre(directed.track)
}

pub fn track_centre(track: TrackID) -> Vec2 {
    let (a, b) = track.slot_positions();
    (a + b) / 2.0
}

/// The rail of a continuous connection, from one track's centre to the
/// other's: a line from `from` toward `corner`, a circular arc of `radius`
/// tangent to both lines, and a line on to `to`. A radius of zero is a
/// straight line through the corner.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConnectionShape {
    pub from: Point,
    pub corner: Point,
    pub to: Point,
    pub radius: f32,
}

/// The shape of a connection, or `None` for a portal, which has none.
pub fn connection_shape(conn: TrackConnectionID) -> Option<ConnectionShape> {
    if conn.is_portal() {
        return None;
    }
    let from = track_centre(conn.track_a.track);
    let to = track_centre(conn.track_b.track);
    let corner = conn.track_a.track.cell.get_vec2() + 0.5 * conn.track_a.to_cardinal().get_vec2();
    let turn = (corner - from).angle_to(to - corner).abs();
    let radius = if turn < 1e-3 {
        0.0
    } else {
        ARC_TANGENT / (turn / 2.0).tan()
    };
    Some(ConnectionShape {
        from: from.into(),
        corner: corner.into(),
        to: to.into(),
        radius,
    })
}

/// A track as a renderer draws it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackView {
    pub id: TrackID,
    pub centre: Point,
    /// The two ends of the chord.
    pub ends: [Point; 2],
    /// The directions no train travels along the track: `First` is toward
    /// the first of `ends`, `Last` toward the second.
    pub prohibited_directions: Vec<TrackDirection>,
    /// The way a train points that travels along the track in each
    /// direction, along the chord: `First` and then `Last`.
    pub headings: [Compass; 2],
}

/// A connection as a renderer draws it; a portal has no shape.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ConnectionView {
    pub id: TrackConnectionID,
    pub shape: Option<ConnectionShape>,
    /// Whether a train can pass: every switch the connection is a branch of
    /// is set to it. Always so for a connection that is no switch's branch.
    pub set: bool,
}

/// How far a dead end's rail runs from its track's centre.
pub(crate) const DEAD_END_LENGTH: f32 = 0.25;

/// An end of a track with no connection, as a renderer draws it: rail from
/// the track's centre at `from` along the chord toward `slot`, to a buffer
/// stop at `to`.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DeadEnd {
    pub track: TrackID,
    pub slot: SlotID,
    pub from: Point,
    pub to: Point,
}

/// A portal as a renderer draws it: at each of the two track ends it joins,
/// rail from the track's centre along the chord to where the portal's part
/// lies.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PortalView {
    pub id: TrackConnectionID,
    pub rails: [[Point; 2]; 2],
}

/// One of the eight ways a chord of a track can point, north as +y.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Compass {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Compass {
    /// The compass point nearest the way `direction` points.
    pub fn from_direction(direction: Vec2) -> Self {
        const POINTS: [Compass; 8] = [
            Compass::E,
            Compass::NE,
            Compass::N,
            Compass::NW,
            Compass::W,
            Compass::SW,
            Compass::S,
            Compass::SE,
        ];
        let eighths = direction.y.atan2(direction.x) / core::f32::consts::FRAC_PI_4;
        POINTS[(eighths.round() as i32).rem_euclid(8) as usize]
    }
}

/// The two headings of a block as the user sees them: the way a train
/// points that stands there with each.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Headings {
    pub aligned: Compass,
    pub against: Compass,
}

/// A block as a renderer draws it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct BlockView {
    pub id: BlockID,
    pub name: String,
    /// The tracks of the section, in its stored order.
    pub tracks: Vec<TrackID>,
    /// The rail of the section, from its first track's centre to its last's:
    /// the shapes of the connections between consecutive tracks. A portal
    /// leaves a gap.
    pub rail: Vec<ConnectionShape>,
    /// The centreline of the block's panel, beside the middle of its rail
    /// the way its section runs: where the trains that have to do with the
    /// block show. A train whose sensor stops at one end of the block has
    /// its home and its goal at that end of the panel.
    pub panel: Option<Vec<Point>>,
    /// Where the symbol of a train in the block lies: the middle of the
    /// panel's centreline, the way the panel runs. A train whose sensor
    /// stops at the first track of the section has its sensor at the start
    /// of the line, one whose sensor stops at the last at its end.
    pub symbol: Option<Vec<Point>>,
    /// The way a train points that stands in the block with each heading:
    /// along the chord of the track its sensor stops on, out of the block.
    /// `None` for a block without a section, which no valid layout has.
    pub headings: Option<Headings>,
}

/// A marker as a renderer draws it, at its track's centre.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MarkerView {
    pub track: TrackID,
    pub position: Point,
    pub color: MarkerColor,
}

/// A switch as a renderer draws it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SwitchView {
    pub id: SwitchID,
    /// A short line along the branch the switch is set to. `None` while the
    /// switch has no position.
    pub position_line: Option<Vec<Point>>,
    /// A line along each branch, all from one base: the ways the switch can
    /// be set.
    pub branch_lines: Vec<Vec<Point>>,
}

/// How long a train's body is drawn, along the rail.
const TRAIN_BODY_LENGTH: f32 = 0.6;

/// How far past its marker the sensor of a standing train is drawn: a train
/// that has entered a block has its sensor beyond the enter marker.
const SENSOR_PAST_MARKER: f32 = 0.2;

/// How far past the marker it passed last a train's sensor is marked on the
/// rail: clear of the marker, so that the side it is on shows.
const SENSOR_BESIDE_MARKER: f32 = 0.3;

/// The marker on a track a train's sensor passed heading as `directed_track` does, and
/// the sensor as it is marked: a little past the marker that way.
pub(crate) fn sensor_past(directed_track: DirectedTrackID) -> (Vec2, Vec2) {
    let marker = track_centre(directed_track.track);
    let travel =
        SlotID::new(directed_track.track.cell, directed_track.to_cardinal()).position() - marker;
    (marker, marker + SENSOR_BESIDE_MARKER * travel.normalize())
}

/// How many lines stand in for the arc of a bending connection.
const ARC_STEPS: usize = 8;

/// A placed train as a renderer draws it, standing in its home block.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrainView {
    pub id: TrainID,
    pub name: String,
    pub home: DirectedBlockID,
    /// The centreline of the body along the rail, from its leading end to
    /// its trailing end. The sensor is at the leading end, just past the
    /// home block's canonical enter marker.
    pub body: Vec<Point>,
}

/// The rail of a connection as a line: its shape with the arc in steps.
pub(crate) fn rail_line(shape: &ConnectionShape) -> Vec<Vec2> {
    let (from, corner, to) = (
        Vec2::from(shape.from),
        Vec2::from(shape.corner),
        Vec2::from(shape.to),
    );
    let mut line = vec![from];
    if shape.radius > 0.0 {
        let (before, after) = ((corner - from).normalize(), (to - corner).normalize());
        let turn = before.angle_to(after);
        let start = corner - shape.radius * (turn.abs() / 2.0).tan() * before;
        let centre = start + shape.radius * turn.signum() * before.perp();
        for step in 0..=ARC_STEPS {
            let angle = turn * step as f32 / ARC_STEPS as f32;
            line.push(centre + Vec2::from_angle(angle).rotate(start - centre));
        }
    }
    // An arc that takes all of a half-chord starts or ends on a track's
    // centre, which is the point to keep.
    line.dedup_by(|a, b| a.distance(*b) < 1e-4);
    if line.len() > 1 && line[line.len() - 1].distance(to) < 1e-4 {
        line.pop();
    }
    line.push(to);
    line
}

/// The rail along a chain of directed tracks, from the first track's centre
/// to the last's: one line, or several where a portal leaves a gap.
pub(crate) fn rail_along(path: &[DirectedTrackID]) -> Vec<Vec<Point>> {
    let mut lines: Vec<Vec<Vec2>> = Vec::new();
    let mut line: Vec<Vec2> = Vec::new();
    for pair in path.windows(2) {
        let conn = TrackConnectionID::new(pair[0], pair[1].opposite());
        let Some(shape) = connection_shape(conn) else {
            lines.push(std::mem::take(&mut line));
            continue;
        };
        let mut rail = rail_line(&shape);
        if conn.track_a != pair[0] {
            rail.reverse();
        }
        let skip = usize::from(!line.is_empty());
        line.extend(rail.into_iter().skip(skip));
    }
    lines.push(line);
    lines
        .into_iter()
        .filter(|line| !line.is_empty())
        .map(|line| line.into_iter().map(Point::from).collect())
        .collect()
}

/// A line cut off `length` along it from its start.
pub(crate) fn cut(line: &[Vec2], length: f32) -> Vec<Vec2> {
    let mut left = length;
    let mut out = vec![line[0]];
    for pair in line.windows(2) {
        let step = pair[0].distance(pair[1]);
        if step >= left {
            out.push(pair[0].lerp(pair[1], left / step));
            break;
        }
        out.push(pair[1]);
        left -= step;
    }
    out
}

/// The layout as a renderer draws it.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LayoutView {
    pub tracks: Vec<TrackView>,
    pub connections: Vec<ConnectionView>,
    pub dead_ends: Vec<DeadEnd>,
    pub portals: Vec<PortalView>,
    pub blocks: Vec<BlockView>,
    pub markers: Vec<MarkerView>,
    pub switches: Vec<SwitchView>,
    /// The placed trains.
    pub trains: Vec<TrainView>,
    /// Every canvas handle with its shape, in handle order from the bottom:
    /// what is drawn of each and what a pointer picks it by.
    pub handles: Vec<HandleShape>,
}

impl Layout {
    /// The body of a train standing in `home`, as a `TrainView` has it: from
    /// the sensor just past the canonical enter marker back into the block,
    /// along its rail as far as the next portal.
    pub(crate) fn home_body(&self, home: DirectedBlockID) -> Option<Vec<Point>> {
        self.standing_body(home.forward())
    }

    /// The body of a train standing in `position`, from its sensor into the
    /// block along its rail as far as the next portal. The sensor of a train
    /// facing forward leads: it is just past the marker at the far end of
    /// its travel direction. The sensor of a train facing backward trails:
    /// it is at the marker at the near end, the body ahead of it.
    pub(crate) fn standing_body(&self, position: LogicalBlockID) -> Option<Vec<Point>> {
        let data = self.blocks.get(&position.block)?;
        // The section from the sensor's end inward, each track heading in.
        let forward = position.facing == Facing::Forward;
        let inward = data.directed_section(if forward {
            position.direction.opposite()
        } else {
            position.direction
        });
        let first = *inward.first()?;
        let marker = track_centre(first.track);
        // The chord goes on past its midpoint as it came to it.
        let onward = marker - SlotID::new(first.track.cell, first.to_cardinal()).position();
        let mut line = Vec::new();
        if forward {
            line.push(marker + SENSOR_PAST_MARKER * onward.normalize());
        }
        line.push(marker);
        let lone = line.len();
        for pair in inward.windows(2) {
            let conn = TrackConnectionID::new(pair[0], pair[1].opposite());
            let Some(shape) = connection_shape(conn) else {
                break;
            };
            let mut rail = rail_line(&shape);
            if conn.track_a != pair[0] {
                rail.reverse();
            }
            line.extend(rail.into_iter().skip(1));
        }
        if line.len() == lone {
            // No rail to follow: along the first track's own chord.
            line.push(SlotID::new(first.track.cell, first.to_cardinal()).position());
        }
        let body = cut(&line, TRAIN_BODY_LENGTH);
        Some(body.into_iter().map(Point::from).collect())
    }

    /// The marker a train standing in `position` stopped past, and its
    /// sensor, a little past that marker the way the train travels. Facing
    /// forward the sensor leads, and the marker is the one at the far end of
    /// the block; facing backward it trails, and the marker is the one at
    /// the near end, which the sensor crossed last of all the train.
    pub(crate) fn standing_sensor(&self, position: LogicalBlockID) -> Option<(Vec2, Vec2)> {
        let section = self
            .blocks
            .get(&position.block)?
            .directed_section(position.direction);
        let at = match position.facing {
            Facing::Forward => *section.last()?,
            Facing::Backward => *section.first()?,
        };
        Some(sensor_past(at))
    }

    /// The branches no switch is set to with the pulse motors in
    /// `pulse_motor_states`: every branch of a switch but the one it is set
    /// to, and every branch of a switch without a position.
    pub(crate) fn unset_branches(
        &self,
        pulse_motor_states: &PulseMotorStates,
    ) -> Vec<TrackConnectionID> {
        self.branches_by_track_end()
            .iter()
            .filter(|(switch, _)| self.switches.contains_key(switch))
            .flat_map(|(&switch, branches)| {
                let position = self.switch_position(switch, pulse_motor_states);
                branches
                    .iter()
                    .copied()
                    .filter(move |&branch| Some(branch) != position)
            })
            .collect()
    }

    /// The layout as a renderer draws it, with its switches set as the
    /// pulse motors in `pulse_motor_states` set them.
    pub fn layout_view(&self, pulse_motor_states: &PulseMotorStates) -> LayoutView {
        let unset = self.unset_branches(pulse_motor_states);
        let connected: Vec<(TrackID, Cardinal)> = self
            .connections
            .iter()
            .flat_map(|conn| [conn.track_a, conn.track_b])
            .map(|end| (end.track, end.to_cardinal()))
            .collect();
        let dead_ends = self
            .tracks
            .iter()
            .flat_map(|&track| {
                let (a, b) = track.orientation.get_cardinals();
                [(track, a), (track, b)]
            })
            .filter(|end| !connected.contains(end))
            .map(|(track, side)| {
                let from = track_centre(track);
                let slot = SlotID::new(track.cell, side);
                DeadEnd {
                    track,
                    slot,
                    from: from.into(),
                    to: (from + DEAD_END_LENGTH * (slot.position() - from).normalize()).into(),
                }
            })
            .collect();
        let portals = self
            .connections
            .iter()
            .filter(|conn| conn.is_portal())
            .map(|&id| PortalView {
                id,
                rails: [id.track_a, id.track_b].map(|end| {
                    let from = track_centre(end.track);
                    let slot = SlotID::new(end.track.cell, end.to_cardinal());
                    let to = from + DEAD_END_LENGTH * (slot.position() - from).normalize();
                    [from.into(), to.into()]
                }),
            })
            .collect();
        let blocks = self
            .blocks
            .iter()
            .map(|(&id, data)| BlockView {
                id,
                name: data.name.clone(),
                tracks: data.section.iter().map(|directed| directed.track).collect(),
                rail: data
                    .section
                    .windows(2)
                    .filter_map(|pair| {
                        connection_shape(TrackConnectionID::new(pair[0], pair[1].opposite()))
                    })
                    .collect(),
                panel: self
                    .block_panel(id)
                    .map(|line| line.into_iter().map(Point::from).collect()),
                symbol: self
                    .block_symbol(id)
                    .map(|line| line.into_iter().map(Point::from).collect()),
                headings: self.headings(id),
            })
            .collect();
        let markers = self
            .markers
            .iter()
            .map(|(&track, data)| MarkerView {
                track,
                position: track_centre(track).into(),
                color: data.color,
            })
            .collect();
        let trains = self
            .trains
            .iter()
            .filter_map(|(&id, data)| {
                let home = data.home?;
                Some(TrainView {
                    id,
                    name: data.name.clone(),
                    home,
                    body: self.home_body(home)?,
                })
            })
            .collect();
        let switches = self
            .switches
            .keys()
            .map(|&id| {
                let (position_line, branch_lines) = self.switch_lines(id, pulse_motor_states);
                SwitchView {
                    id,
                    position_line: position_line.map(points),
                    branch_lines: branch_lines.into_iter().map(points).collect(),
                }
            })
            .collect();
        LayoutView {
            handles: self.handles(),
            switches,
            dead_ends,
            portals,
            blocks,
            markers,
            trains,
            tracks: self
                .tracks
                .iter()
                .map(|&id| {
                    let (a, b) = id.slot_positions();
                    TrackView {
                        id,
                        centre: track_centre(id).into(),
                        ends: [a.into(), b.into()],
                        prohibited_directions: [TrackDirection::First, TrackDirection::Last]
                            .into_iter()
                            .filter(|&direction| {
                                self.prohibited_directions
                                    .contains(&DirectedTrackID::new(id, direction))
                            })
                            .collect(),
                        headings: [TrackDirection::First, TrackDirection::Last]
                            .map(|direction| track_heading(DirectedTrackID::new(id, direction))),
                    }
                })
                .collect(),
            connections: self
                .connections
                .iter()
                .map(|&id| ConnectionView {
                    id,
                    shape: connection_shape(id),
                    set: !unset.contains(&id),
                })
                .collect(),
        }
    }

    /// The section between two tracks: the shortest chain of connected
    /// directed tracks from `from` to `to`, the kind of list a block's
    /// section is. For one track it is that track alone. `None` if either
    /// track is missing or no chain joins them.
    pub fn section_between(&self, from: TrackID, to: TrackID) -> Option<Vec<DirectedTrackID>> {
        if !self.tracks.contains(&from) || !self.tracks.contains(&to) {
            return None;
        }
        let (first, second) = from.orientation.get_cardinals();
        let starts = [first, second].map(|side| {
            from.get_directed_to(side)
                .expect("a track faces both its cardinals")
        });
        // Breadth first over directed tracks, from both ways out of `from`:
        // a chain goes on from a track by a connection at the end it heads
        // toward, into the far track heading away from that connection.
        let branches = self.branches_by_track_end();
        let mut came_from: BTreeMap<DirectedTrackID, Option<DirectedTrackID>> =
            starts.iter().map(|&start| (start, None)).collect();
        let mut queue: VecDeque<DirectedTrackID> = starts.into();
        while let Some(directed) = queue.pop_front() {
            if directed.track == to {
                let mut section = vec![directed];
                while let Some(&Some(previous)) = came_from.get(section.last()?) {
                    section.push(previous);
                }
                section.reverse();
                return Some(section);
            }
            for conn in branches.get(&SwitchID(directed)).into_iter().flatten() {
                let far = if conn.track_a == directed {
                    conn.track_b
                } else {
                    conn.track_a
                };
                let next = far.opposite();
                if let Entry::Vacant(unseen) = came_from.entry(next) {
                    unseen.insert(Some(directed));
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// The two headings of a block as the user sees them, or `None` for a
    /// block the layout lacks or one without a section.
    pub fn headings(&self, block: BlockID) -> Option<Headings> {
        let section = &self.blocks.get(&block)?.section;
        let (first, last) = section.first().zip(section.last())?;
        Some(Headings {
            aligned: Compass::from_direction(chord(*last)),
            against: Compass::from_direction(chord(first.opposite())),
        })
    }

    /// Whether no track touches `slot`.
    pub fn slot_is_free(&self, slot: SlotID) -> bool {
        !slot.cells().into_iter().any(|(cell, side)| {
            [Cardinal::N, Cardinal::E, Cardinal::S, Cardinal::W]
                .into_iter()
                .filter(|&other| other != side)
                .filter_map(|other| Orientation::from_cardinals(side, other))
                .any(|orientation| self.tracks.contains(&TrackID::new(cell, orientation)))
        })
    }

    /// The slots no track touches on `layer`, among those in the box two
    /// corners span.
    pub fn free_slots_in_box(&self, a: Vec2, b: Vec2, layer: i32) -> Vec<SlotID> {
        let (low, high) = (a.min(b), a.max(b));
        let inside = |slot: &SlotID| {
            let at = slot.position();
            at.cmpge(low).all() && at.cmple(high).all()
        };
        let cells = |low: f32, high: f32| (low.floor() as i32 - 1)..=(high.ceil() as i32);
        cells(low.x, high.x)
            .flat_map(|x| cells(low.y, high.y).map(move |y| CellID::new(x, y, layer)))
            .flat_map(|cell| [Cardinal::N, Cardinal::E].map(|side| SlotID { cell, side }))
            .filter(inside)
            .filter(|&slot| self.slot_is_free(slot))
            .collect()
    }

    /// The end of a drawing gesture at `point`: its cell, and the track of
    /// that cell whose chord the point is on, the nearest if several are.
    pub fn gesture_end(&self, point: Vec2, layer: i32) -> GestureEnd {
        let cell = CellID::new(point.x.round() as i32, point.y.round() as i32, layer);
        let track = [
            Orientation::NS,
            Orientation::NE,
            Orientation::NW,
            Orientation::SE,
            Orientation::SW,
            Orientation::EW,
        ]
        .into_iter()
        .map(|orientation| TrackID::new(cell, orientation))
        .filter(|track| self.tracks.contains(track))
        .map(|track| {
            let (a, b) = track.slot_positions();
            let along = ((point - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            (track, point.distance(a + along * (b - a)))
        })
        .filter(|&(_, distance)| distance <= TRACK_REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(track, _)| track);
        GestureEnd { cell, track }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{ew, ns, track};

    #[test]
    fn a_slot_has_one_identity_from_either_cell() {
        let east_of_origin = SlotID::new(CellID::new(0, 0, 0), Cardinal::E);
        let west_of_next = SlotID::new(CellID::new(1, 0, 0), Cardinal::W);
        assert_eq!(east_of_origin, west_of_next);
        assert_eq!(east_of_origin.position(), Vec2::new(0.5, 0.0));
    }

    #[test]
    fn a_movement_along_a_row_crosses_its_slots_wherever_it_runs() {
        let slot = |x, y, side| SlotID::new(CellID::new(x, y, 0), side);
        // Well off the centres, near the top of the row.
        let crossed = slots_crossed(Vec2::new(-0.2, 0.4), Vec2::new(2.7, 0.45), 0);
        assert_eq!(
            crossed,
            [
                slot(0, 0, Cardinal::E),
                slot(1, 0, Cardinal::E),
                slot(3, 0, Cardinal::W)
            ]
        );
        assert_eq!(runs_through(&crossed), [vec![ew(1, 0), ew(2, 0)]]);
        // The same way back picks the same slots in reverse.
        let back = slots_crossed(Vec2::new(2.7, 0.45), Vec2::new(-0.2, 0.4), 0);
        assert_eq!(back, crossed.iter().rev().copied().collect::<Vec<_>>());
        // A movement that stops exactly on a side and goes on from there
        // crosses that side once.
        let stopped = Vec2::new(1.5, 0.0);
        let mut halves = slots_crossed(Vec2::new(-0.2, 0.0), stopped, 0);
        halves.extend(slots_crossed(stopped, Vec2::new(2.7, 0.0), 0));
        assert_eq!(
            halves,
            slots_crossed(Vec2::new(-0.2, 0.0), Vec2::new(2.7, 0.0), 0)
        );
        let mut back = slots_crossed(Vec2::new(2.7, 0.0), stopped, 0);
        back.extend(slots_crossed(stopped, Vec2::new(-0.2, 0.0), 0));
        assert_eq!(back, halves.iter().rev().copied().collect::<Vec<_>>());
        // Within one cell nothing is crossed.
        assert!(slots_crossed(Vec2::new(-0.4, 0.4), Vec2::new(0.4, -0.4), 0).is_empty());
    }

    #[test]
    fn a_movement_across_a_corner_lays_a_diagonal() {
        // From cell (0,0) east into (1,0), then north into (1,1).
        let crossed = slots_crossed(Vec2::new(0.0, 0.0), Vec2::new(1.2, 0.8), 0);
        let slots = [
            SlotID::new(CellID::new(-1, 0, 0), Cardinal::E),
            crossed[0],
            crossed[1],
            SlotID::new(CellID::new(1, 1, 0), Cardinal::N),
        ];
        assert_eq!(
            runs_through(&slots),
            [vec![ew(0, 0), track(1, 0, Orientation::NW), ns(1, 1)]]
        );
    }

    #[test]
    fn tracks_that_do_not_connect_start_a_new_run() {
        let cell = CellID::new(0, 0, 0);
        let slot = |side| SlotID::new(cell, side);
        // In by the west, out and back in by the east, out by the north: the
        // two tracks share a cell and so cannot connect.
        let bounced = [
            slot(Cardinal::W),
            slot(Cardinal::E),
            slot(Cardinal::E),
            slot(Cardinal::N),
        ];
        assert_eq!(
            runs_through(&bounced),
            [vec![ew(0, 0)], vec![track(0, 0, Orientation::NE)]]
        );
        // Slots with no cell in common break the run as well.
        let far = SlotID::new(CellID::new(5, 0, 0), Cardinal::E);
        let jumped = [slot(Cardinal::W), slot(Cardinal::E), far];
        assert_eq!(runs_through(&jumped), [vec![ew(0, 0)]]);
        // Back and forth over one track lays it once.
        let retraced = [slot(Cardinal::W), slot(Cardinal::E), slot(Cardinal::W)];
        assert_eq!(runs_through(&retraced), [vec![ew(0, 0)]]);
    }

    fn cell_end(x: i32, y: i32) -> GestureEnd {
        GestureEnd {
            cell: CellID::new(x, y, 0),
            track: None,
        }
    }

    #[test]
    fn a_gesture_lays_track_only_in_cells_it_has_crossed() {
        // From the middle of cell (0,0) to the middle of cell (3,0): the
        // cells it starts and ends in get no track.
        let crossed = slots_crossed(Vec2::new(0.1, 0.2), Vec2::new(3.0, -0.1), 0);
        let drawn = stroke(None, &crossed, &cell_end(3, 0));
        assert_eq!(drawn.runs, [vec![ew(1, 0), ew(2, 0)]]);
        assert_eq!((drawn.continued, drawn.joined), (None, None));
        // Two cells are not enough for a track.
        let crossed = slots_crossed(Vec2::new(0.1, 0.2), Vec2::new(1.0, 0.0), 0);
        assert_eq!(stroke(None, &crossed, &cell_end(1, 0)), Stroke::default());
        assert_eq!(stroke(None, &[], &cell_end(0, 0)), Stroke::default());
    }

    #[test]
    fn a_gesture_continues_the_track_it_starts_on_and_joins_the_one_it_ends_on() {
        let mut layout = Layout::default();
        let branch = track(0, 0, Orientation::NE);
        let join = track(2, 0, Orientation::NW);
        layout.add_track(branch);
        layout.add_track(join);

        // The pointer is on a track only near its chord, in its own cell.
        let start = layout.gesture_end(Vec2::new(0.2, 0.3), 0);
        assert_eq!(start.track, Some(branch));
        assert_eq!(layout.gesture_end(Vec2::new(-0.3, -0.3), 0).track, None);
        let end = layout.gesture_end(Vec2::new(1.8, 0.2), 0);
        assert_eq!(end.track, Some(join));

        // Leaving by an end of the track under the press continues from it,
        // and arriving by an end of the track under the pointer runs into it.
        let east = |x| SlotID::new(CellID::new(x, 0, 0), Cardinal::E);
        let drawn = stroke(start.track, &[east(0), east(1)], &end);
        assert_eq!(drawn.runs, [vec![branch, ew(1, 0), join]]);
        assert_eq!((drawn.continued, drawn.joined), (Some(branch), Some(join)));

        // A track the gesture only passes is nothing special: once the
        // pointer has left the cell of `join` by the east, it lays its own.
        let drawn = stroke(start.track, &[east(0), east(1), east(2)], &cell_end(3, 0));
        assert_eq!(drawn.runs, [vec![branch, ew(1, 0), ew(2, 0)]]);
        assert_eq!(drawn.joined, None);

        // By a side the track does not reach, the gesture starts and ends
        // as in empty cells.
        let south = |y| SlotID::new(CellID::new(0, y, 0), Cardinal::S);
        let drawn = stroke(start.track, &[south(0), south(-1)], &cell_end(0, -2));
        assert_eq!(drawn.runs, [vec![ns(0, -1)]]);
        assert_eq!(drawn.continued, None);
        let up = stroke(None, &[south(-1), south(0)], &start);
        assert_eq!(up.runs, [vec![ns(0, -1)]]);
        assert_eq!(up.joined, None);
    }

    #[test]
    fn guides_show_the_ways_on_and_how_far_along_each_the_pointer_is() {
        let cell = CellID::new(1, 0, 0);
        let west = SlotID::new(cell, Cardinal::W);
        let progress = |guides: &StrokeGuides| -> Vec<f32> {
            guides.exits.iter().map(|exit| exit.progress).collect()
        };
        // Where a gesture starts every side leads on, and none lays a track.
        let start = stroke_guides(Vec2::new(1.2, 0.3), 0, None);
        assert_eq!(progress(&start), [0.0; 4]);
        assert_eq!(start.entered, None);
        // Entered from the west: north, east and south lead on, and the
        // gesture goes on east from the west slot.
        let entered = stroke_guides(Vec2::new(1.0, 0.0), 0, Some(west));
        let entry = StrokeEntry {
            slot: west,
            position: [0.5, 0.0],
            toward: [1.0, 0.0],
        };
        assert_eq!(entered.entered, Some(entry));
        // From the cell on its other side the same slot leads west.
        let back = stroke_guides(Vec2::new(0.0, 0.0), 0, Some(west));
        let entry = StrokeEntry {
            slot: west,
            position: [0.5, 0.0],
            toward: [-1.0, 0.0],
        };
        assert_eq!(back.entered, Some(entry));
        let exits: Vec<(Point, Point)> = entered
            .exits
            .iter()
            .map(|exit| (exit.position, exit.toward))
            .collect();
        assert_eq!(
            exits,
            [
                ([1.0, 0.5], [0.0, 1.0]),
                ([1.5, 0.0], [1.0, 0.0]),
                ([1.0, -0.5], [0.0, -1.0])
            ]
        );
        // In the middle of the cell every side is half a cell away.
        assert_eq!(progress(&entered), [0.5, 0.5, 0.5]);
        // Toward the north side that way gains what the south loses.
        let north = stroke_guides(Vec2::new(1.0, 0.25), 0, Some(west));
        assert_eq!(progress(&north), [0.75, 0.5, 0.25]);
        // Close to a side its track is nearly whole.
        let straight = |x: f32| stroke_guides(Vec2::new(x, 0.0), 0, Some(west)).exits[1].progress;
        assert!(straight(1.49) > 0.98);
        assert!(straight(0.51) < 0.02);
    }

    #[test]
    fn two_slots_of_one_cell_join_into_its_track() {
        let cell = CellID::new(1, 0, 0);
        let west = SlotID::new(cell, Cardinal::W);
        let east = SlotID::new(cell, Cardinal::E);
        let north = SlotID::new(cell, Cardinal::N);
        assert_eq!(track_joining(west, east), Some(ew(1, 0)));
        assert_eq!(track_joining(east, west), Some(ew(1, 0)));
        assert_eq!(
            track_joining(west, north),
            Some(track(1, 0, Orientation::NW))
        );
        assert_eq!(track_joining(west, west), None);
        let far = SlotID::new(CellID::new(3, 0, 0), Cardinal::E);
        assert_eq!(track_joining(west, far), None);
    }

    #[test]
    fn track_ends_with_no_connection_are_dead_ends() {
        let mut layout = Layout::default();
        let diagonal = track(1, 0, Orientation::NW);
        layout.add_track(ew(0, 0));
        layout.add_track(diagonal);
        layout
            .add_connection(ew(0, 0).get_connection_to(diagonal).unwrap())
            .unwrap();

        // The two ends that meet are connected; the outer two are not, and
        // each runs a quarter cell from its track's centre toward its slot.
        let dead_ends = layout.layout_view(&PulseMotorStates::new()).dead_ends;
        assert_eq!(dead_ends.len(), 2);
        assert!(dead_ends.contains(&DeadEnd {
            track: ew(0, 0),
            slot: SlotID::new(CellID::new(0, 0, 0), Cardinal::W),
            from: [0.0, 0.0],
            to: [-0.25, 0.0],
        }));
        let along = DEAD_END_LENGTH / core::f32::consts::SQRT_2;
        let north = dead_ends
            .iter()
            .find(|end| end.from == [0.75, 0.25])
            .unwrap();
        assert!((Vec2::from(north.to) - Vec2::new(0.75 + along, 0.25 + along)).length() < 1e-5);
    }

    #[test]
    fn the_section_between_two_tracks_is_the_shortest_chain_in_that_order() {
        use crate::testing::{oval_with_siding, straight_two_blocks, toward};
        let layout = straight_two_blocks().layout;
        let east: Vec<_> = (2..=5).map(|x| toward(ew(x, 0), Cardinal::E)).collect();
        assert_eq!(layout.section_between(ew(2, 0), ew(5, 0)), Some(east));
        let west: Vec<_> = (2..=5)
            .rev()
            .map(|x| toward(ew(x, 0), Cardinal::W))
            .collect();
        assert_eq!(layout.section_between(ew(5, 0), ew(2, 0)), Some(west));
        assert_eq!(
            layout.section_between(ew(4, 0), ew(4, 0)).map(|s| s.len()),
            Some(1)
        );
        assert_eq!(layout.section_between(ew(4, 0), ns(40, 0)), None);

        // Around a ring the shorter way wins, and what comes back is a
        // section a block can be made of.
        let layout = oval_with_siding().layout;
        let stem = track(0, 0, Orientation::NE);
        let section = layout.section_between(ew(2, 1), stem).unwrap();
        let tracks: Vec<TrackID> = section.iter().map(|directed| directed.track).collect();
        assert_eq!(
            tracks,
            [
                ew(2, 1),
                track(1, 1, Orientation::SE),
                track(1, 0, Orientation::NW),
                stem
            ]
        );
        // A chain never turns back at a switch: from the siding to the
        // other branch it goes all the way round.
        let round = layout.section_between(ew(2, 1), ew(1, 0)).unwrap();
        assert!(round.len() > 10);
        // Both are chains, though no block's section: each crosses a switch.
        for chain in [&round, &section] {
            assert!(matches!(
                layout.check_section(chain),
                Err(crate::layout::SectionError::CrossesSwitch(_))
            ));
        }
        // The lone straight has no chain to anything.
        let mut layout = layout;
        layout.add_track(ns(40, 0));
        assert_eq!(layout.section_between(ew(2, 1), ns(40, 0)), None);
    }

    #[test]
    fn the_view_shows_blocks_along_their_rail_and_markers_at_centres() {
        let fixture = crate::testing::straight_two_blocks();
        let view = fixture.layout.layout_view(&PulseMotorStates::new());
        assert_eq!(view.blocks.len(), 2);
        for block in &view.blocks {
            assert_eq!(block.rail.len(), block.tracks.len() - 1);
            // Its section runs east: a train heading with it points east.
            let headings = block.headings.unwrap();
            assert_eq!(
                (headings.aligned, headings.against),
                (Compass::E, Compass::W)
            );
            for end in [block.id.track_a, block.id.track_b] {
                assert!(view.markers.iter().any(|marker| marker.track == end
                    && marker.position == <[f32; 2]>::from(track_centre(end))));
            }
        }
    }

    #[test]
    fn a_placed_train_lies_in_its_home_block_with_its_sensor_on_the_enter_marker() {
        use crate::testing::{against, aligned};
        // Block `a` is tracks 0..=2, stored eastbound.
        let fixture = crate::testing::straight_two_blocks();
        let view = fixture.layout.layout_view(&PulseMotorStates::new());
        assert_eq!(view.trains, vec![]);
        let (west, east, length) = (0.0, 2.0, TRAIN_BODY_LENGTH);
        // The leading end and the trailing end of the body, on y = 0: the
        // leading end is past the enter marker the way the train travels.
        let past = SENSOR_PAST_MARKER;
        let cases = [
            (aligned(fixture.a), east + past, east + past - length),
            (against(fixture.a), west - past, west - past + length),
        ];
        for (home, leading, trailing) in cases {
            let mut layout = fixture.layout.clone();
            crate::testing::home(&mut layout, fixture.train, home);
            let view = layout.layout_view(&PulseMotorStates::new());
            let [train] = &view.trains[..] else {
                panic!("one train is placed");
            };
            assert_eq!((train.id, train.home), (fixture.train, home));
            let (first, last) = (train.body[0], train.body[train.body.len() - 1]);
            assert!((Vec2::from(last) - Vec2::new(trailing, 0.0)).length() < 1e-4);
            assert!((Vec2::from(first) - Vec2::new(leading, 0.0)).length() < 1e-4);
            // The sensor's end is just past the enter marker.
            let marker = layout.enter_marker_track(home.forward()).unwrap().track();
            let from_marker = Vec2::from(first).distance(track_centre(marker));
            assert!((from_marker - past).abs() < 1e-4);
        }
    }

    #[test]
    fn a_train_on_a_diagonal_has_its_sensor_past_the_marker_along_the_track() {
        use crate::testing::{add_chain, aligned, block, home, toward, train};
        // East along a straight, then south-east down a diagonal.
        let mut layout = Layout::default();
        let diagonal = track(1, 0, Orientation::SW);
        add_chain(&mut layout, &[ew(0, 0), diagonal]);
        let section = vec![toward(ew(0, 0), Cardinal::E), toward(diagonal, Cardinal::S)];
        let id = block(&mut layout, "a", section);
        let placed = train(&mut layout, 1, "red");
        home(&mut layout, placed, aligned(id));
        let body = &layout.layout_view(&PulseMotorStates::new()).trains[0].body;
        let past = Vec2::from(body[0]) - track_centre(diagonal);
        let along = Vec2::new(1.0, -1.0).normalize();
        assert!((past - SENSOR_PAST_MARKER * along).length() < 1e-4);
        assert_eq!(body[1], <[f32; 2]>::from(track_centre(diagonal)));
    }

    #[test]
    fn the_rail_as_a_line_follows_the_arc() {
        let quarter = connection_shape(
            track(0, 0, Orientation::NE)
                .get_connection_to(track(1, 0, Orientation::NW))
                .unwrap(),
        )
        .unwrap();
        let line = rail_line(&quarter);
        let (from, to) = (Vec2::from(quarter.from), Vec2::from(quarter.to));
        assert_eq!((line[0], line[line.len() - 1]), (from, to));
        let length: f32 = line.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
        let arc = core::f32::consts::FRAC_PI_2 * quarter.radius;
        assert!(length <= arc && length > 0.99 * arc);
        let short = cut(&line, 0.2);
        let length: f32 = short.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
        assert_eq!(short[0], from);
        assert!((length - 0.2).abs() < 1e-4);
    }

    #[test]
    fn a_switch_sets_one_of_its_branches() {
        // A straight that goes on east or turns off north-east, and beyond
        // the straight branch a plain connection.
        let mut layout = Layout::default();
        let straight = ew(1, 0);
        let diverging = track(1, 0, Orientation::NW);
        for track in [ew(0, 0), straight, diverging, ew(2, 0)] {
            layout.add_track(track);
        }
        let on = ew(0, 0).get_connection_to(straight).unwrap();
        let off = ew(0, 0).get_connection_to(diverging).unwrap();
        let plain = straight.get_connection_to(ew(2, 0)).unwrap();
        for conn in [on, off, plain] {
            layout.add_connection(conn).unwrap();
        }
        let switch = SwitchID(crate::testing::toward(ew(0, 0), Cardinal::E));
        assert_eq!(layout.switches.keys().collect::<Vec<_>>(), [&switch]);

        use crate::primitives::PulseState;
        crate::testing::pulse_motor_for_each_switch(&mut layout);
        let pulse_motor = layout.switches[&switch].pulse_motor_slots[0].unwrap();

        let set_in = |layout: &Layout, pulse_motor_states: &PulseMotorStates| {
            let view = layout.layout_view(pulse_motor_states);
            let set = view.connections.iter().filter(|conn| conn.set);
            set.map(|conn| conn.id).collect::<Vec<TrackConnectionID>>()
        };
        let set = |pulse_motor_states: &PulseMotorStates| set_in(&layout, pulse_motor_states);
        // While its pulse motor is unknown a switch is set to no branch.
        let first = layout.branches(switch)[0];
        let other = if first == on { off } else { on };
        let mut pulse_motor_states = PulseMotorStates::new();
        assert!(!set(&pulse_motor_states).contains(&first));
        assert!(!set(&pulse_motor_states).contains(&other));
        assert!(set(&pulse_motor_states).contains(&plain));
        pulse_motor_states.insert(pulse_motor, PulseState::A);
        assert!(set(&pulse_motor_states).contains(&first));
        assert!(!set(&pulse_motor_states).contains(&other));
        pulse_motor_states.insert(pulse_motor, PulseState::B);
        assert!(set(&pulse_motor_states).contains(&other));
        assert!(!set(&pulse_motor_states).contains(&first));
        // A switch without a pulse motor slot is set to no branch either.
        let mut without_slot = layout.clone();
        without_slot.switches.insert(switch, Default::default());
        assert!(!set_in(&without_slot, &pulse_motor_states).contains(&first));
        assert!(!set_in(&without_slot, &pulse_motor_states).contains(&other));
    }

    #[test]
    fn straight_on_is_a_line_and_a_turn_is_an_arc() {
        let straight = connection_shape(ew(0, 0).get_connection_to(ew(1, 0)).unwrap()).unwrap();
        assert_eq!(straight.radius, 0.0);
        assert_eq!(straight.from, [0.0, 0.0]);
        assert_eq!(straight.to, [1.0, 0.0]);

        // A straight into a diagonal turns 45 degrees.
        let eighth = connection_shape(
            ew(0, 0)
                .get_connection_to(track(1, 0, Orientation::NW))
                .unwrap(),
        )
        .unwrap();
        let expected = ARC_TANGENT / (core::f32::consts::FRAC_PI_8).tan();
        assert!((eighth.radius - expected).abs() < 1e-4);

        // Two diagonals around a corner turn 90 degrees: the arc is all of
        // both half-chords.
        let quarter = connection_shape(
            track(0, 0, Orientation::NE)
                .get_connection_to(track(1, 0, Orientation::NW))
                .unwrap(),
        )
        .unwrap();
        assert!((quarter.radius - ARC_TANGENT).abs() < 1e-4);
        assert_eq!(quarter.corner, [0.5, 0.0]);
    }

    #[test]
    fn a_track_heads_along_its_chord_in_each_direction() {
        // A diagonal between the north and east sides of its cell runs
        // north-west to south-east, whichever side each direction leads to.
        let diagonal = track(0, 0, Orientation::NE);
        let mut layout = Layout::default();
        layout.add_track(ew(1, 0));
        layout.add_track(diagonal);
        let view = layout.layout_view(&PulseMotorStates::new());
        let headings = |id| view.tracks.iter().find(|t| t.id == id).unwrap().headings;
        let toward = |cardinal| {
            let directed = crate::testing::toward(diagonal, cardinal);
            headings(diagonal)[(directed.direction == TrackDirection::Last) as usize]
        };
        assert_eq!(toward(Cardinal::N), Compass::NW);
        assert_eq!(toward(Cardinal::E), Compass::SE);
        let straight = headings(ew(1, 0));
        assert!(straight == [Compass::E, Compass::W] || straight == [Compass::W, Compass::E]);
    }

    #[test]
    fn a_portal_has_no_shape() {
        use crate::testing::toward;
        let portal =
            TrackConnectionID::new(toward(ew(0, 0), Cardinal::E), toward(ew(5, 5), Cardinal::W));
        assert_eq!(connection_shape(portal), None);
    }
}

#[cfg(test)]
mod compass_tests {
    use super::*;

    #[test]
    fn a_direction_has_the_compass_point_nearest_it() {
        assert_eq!(Compass::from_direction(Vec2::new(0.0, 0.5)), Compass::N);
        assert_eq!(Compass::from_direction(Vec2::new(0.5, -0.5)), Compass::SE);
        assert_eq!(Compass::from_direction(Vec2::new(-0.5, 0.0)), Compass::W);
        assert_eq!(Compass::from_direction(Vec2::new(-0.5, -0.5)), Compass::SW);
        // The chord of a bend runs diagonally.
        let bend = TrackID::new(CellID::new(0, 0, 0), Orientation::NE);
        let (a, b) = bend.slot_positions();
        assert!(matches!(
            Compass::from_direction(b - a),
            Compass::SE | Compass::NW
        ));
    }
}
