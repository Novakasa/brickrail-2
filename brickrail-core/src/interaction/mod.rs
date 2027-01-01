//! What the user points at and selects: the subjects of a layout, the
//! handles the canvas shows for them, their shapes, picking, and the
//! selection context. Everything here is derived from the layout, which
//! holds no notion of a handle. See
//! `docs/design/interaction.md`.

pub mod actions;
pub mod descriptions;
pub mod fields;
pub mod link;
pub mod request;
pub mod state;
pub mod step;
pub mod world;

pub use state::{Interaction, InteractionInput, InteractionView};
pub use step::InteractionEffect;
pub use world::{ClientWorld, InteractionEnvironment};

use std::collections::BTreeSet;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::geometry::{
    ARC_TANGENT, DEAD_END_LENGTH, Point, SlotID, connection_shape, cut, rail_along, rail_line,
    track_centre,
};
use crate::layout::switch::PulseMotorStates;
use crate::layout::{Layout, LayoutChange};
use crate::primitives::{BlockDirection, BlockID, DirectedTrackID, Facing, LogicalBlockID};
use crate::primitives::{DestinationID, StrategyID, SwitchID, TrackConnectionID, TrackID, TrainID};
use crate::primitives::{HubID, PulseMotorID};

/// Something of the layout the user can select and act on, named by its
/// layout ID.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Subject {
    Block(BlockID),
    Track(TrackID),
    Connection(TrackConnectionID),
    Switch(SwitchID),
    /// A directed track with no connection at the end it heads toward.
    OpenEnd(DirectedTrackID),
    /// The marker on a track.
    Marker(TrackID),
    Train(TrainID),
    Destination(DestinationID),
    Strategy(StrategyID),
    Hub(HubID),
    PulseMotor(PulseMotorID),
    /// A slot no track touches: where track is laid from. The grid has no
    /// end, so there is no end of these.
    Slot(SlotID),
}

/// The kinds of subject.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SubjectKind {
    Block,
    Track,
    Connection,
    Switch,
    OpenEnd,
    Marker,
    Train,
    Destination,
    Strategy,
    Hub,
    PulseMotor,
    Slot,
}

impl Subject {
    pub fn kind(&self) -> SubjectKind {
        match self {
            Subject::Block(_) => SubjectKind::Block,
            Subject::Track(_) => SubjectKind::Track,
            Subject::Connection(_) => SubjectKind::Connection,
            Subject::Switch(_) => SubjectKind::Switch,
            Subject::OpenEnd(_) => SubjectKind::OpenEnd,
            Subject::Marker(_) => SubjectKind::Marker,
            Subject::Train(_) => SubjectKind::Train,
            Subject::Destination(_) => SubjectKind::Destination,
            Subject::Strategy(_) => SubjectKind::Strategy,
            Subject::Hub(_) => SubjectKind::Hub,
            Subject::PulseMotor(_) => SubjectKind::PulseMotor,
            Subject::Slot(_) => SubjectKind::Slot,
        }
    }
}

/// The kinds of canvas handle.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HandleKind {
    Block,
    Track,
    Portal,
    Switch,
    OpenEnd,
    Marker,
    Symbol,
    HomeRing,
    TrackGrip,
    Slot,
    SlotGrip,
}

/// Something the canvas shows that stands for one subject: its kind, with
/// what names the subject.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Handle {
    Block(BlockID),
    Track(TrackID),
    /// A connection between two tracks that are not adjacent.
    Portal(TrackConnectionID),
    Switch(SwitchID),
    OpenEnd(DirectedTrackID),
    Marker(TrackID),
    /// A train where it is.
    Symbol(TrainID),
    /// A train's home.
    HomeRing(TrainID),
    /// The grip of a selected track: where track is laid on from it.
    TrackGrip(TrackID),
    /// A slot no track touches.
    Slot(SlotID),
    /// The grip of a selected slot: where track is laid from it.
    SlotGrip(SlotID),
}

impl Handle {
    pub fn kind(&self) -> HandleKind {
        match self {
            Handle::Block(_) => HandleKind::Block,
            Handle::Track(_) => HandleKind::Track,
            Handle::Portal(_) => HandleKind::Portal,
            Handle::Switch(_) => HandleKind::Switch,
            Handle::OpenEnd(_) => HandleKind::OpenEnd,
            Handle::Marker(_) => HandleKind::Marker,
            Handle::Symbol(_) => HandleKind::Symbol,
            Handle::HomeRing(_) => HandleKind::HomeRing,
            Handle::TrackGrip(_) => HandleKind::TrackGrip,
            Handle::Slot(..) => HandleKind::Slot,
            Handle::SlotGrip(_) => HandleKind::SlotGrip,
        }
    }

    /// The subject the handle stands for.
    pub fn subject(&self) -> Subject {
        match *self {
            Handle::Block(block) => Subject::Block(block),
            Handle::Track(track) => Subject::Track(track),
            Handle::Portal(conn) => Subject::Connection(conn),
            Handle::Switch(switch) => Subject::Switch(switch),
            Handle::OpenEnd(end) => Subject::OpenEnd(end),
            Handle::Marker(track) => Subject::Marker(track),
            Handle::Symbol(train) | Handle::HomeRing(train) => Subject::Train(train),
            Handle::TrackGrip(track) => Subject::Track(track),
            Handle::Slot(slot) | Handle::SlotGrip(slot) => Subject::Slot(slot),
        }
    }

    /// How laying track starts from the handle, for a kind a drag lays
    /// track from: a track's grip goes on from its track, and a slot's from
    /// its slot.
    pub fn stroke_start(&self) -> Option<StrokeStart> {
        match *self {
            Handle::TrackGrip(track) => Some(StrokeStart::Track(track)),
            Handle::SlotGrip(slot) => Some(StrokeStart::Slot(slot)),
            _ => None,
        }
    }

    /// The line the handle lies along, as a direction, for a kind track is
    /// laid from by it: a track's grip along the track's chord, and a slot
    /// across the cell side it is on, the way track runs through it. It
    /// tells handles apart that share a place, as the grips of two tracks
    /// that cross do.
    pub fn lies_along(&self) -> Option<Vec2> {
        match *self {
            Handle::TrackGrip(track) => {
                let (a, b) = track.slot_positions();
                Some((b - a).normalize())
            }
            Handle::Slot(slot) | Handle::SlotGrip(slot) => Some(slot.across()),
            _ => None,
        }
    }

    /// Where the handle lies in handle order, the bottom at zero. A slot is
    /// of the grid, which all else lies on: whatever reaches over one is
    /// picked before it. A switch and an open end never share a track end,
    /// so they share a place, and so do the two handles of a train.
    pub fn order(&self) -> u8 {
        match self {
            Handle::Slot(_) => 0,
            Handle::Block(_) => 1,
            Handle::Track(_) => 2,
            Handle::Portal(_) => 3,
            Handle::Switch(_) | Handle::OpenEnd(_) => 4,
            Handle::Marker(_) => 5,
            Handle::Symbol(_) | Handle::HomeRing(_) => 6,
            Handle::TrackGrip(_) | Handle::SlotGrip(_) => 7,
        }
    }
}

/// What a drawing gesture starts from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum StrokeStart {
    /// An existing track, which the gesture goes on from.
    Track(TrackID),
    /// A slot, which the gesture has crossed already: its first track lies
    /// in whichever of the slot's two cells the pointer leaves next.
    Slot(SlotID),
}

impl StrokeStart {
    /// The existing track the gesture starts on, if it starts on one.
    pub fn track(&self) -> Option<TrackID> {
        match *self {
            StrokeStart::Track(track) => Some(track),
            StrokeStart::Slot(_) => None,
        }
    }

    /// The slots the gesture is taken to have crossed as it starts.
    pub fn crossed(&self) -> Vec<SlotID> {
        match *self {
            StrokeStart::Track(_) => Vec::new(),
            StrokeStart::Slot(slot) => vec![slot],
        }
    }
}

/// Half the width of a track's band: the rail as it is drawn.
const TRACK_HALF_WIDTH: f32 = 0.12;
/// Half the width of a block's band.
const BLOCK_HALF_WIDTH: f32 = 0.2;
/// A marker is pointed at a little beyond what a renderer draws of it.
const MARKER_RADIUS: f32 = 0.1;
/// A switch is pointed at a little beyond what a renderer draws of it, its
/// lines, and within the rail.
const SWITCH_HALF_WIDTH: f32 = 0.06;
/// How far from its slot toward its track's centre the dot of a switch lies
/// that has no line.
const SWITCH_INSET: f32 = 0.08;
/// How far to either side of its middle a switch's position line reaches along the
/// rail.
const SWITCH_REACH: f32 = 0.11;
const OPEN_END_RADIUS: f32 = 0.12;
const GRIP_RADIUS: f32 = 0.1;
pub const SLOT_RADIUS: f32 = 0.1;
const PORTAL_RADIUS: f32 = 0.14;
/// Half the width of a block's panel.
pub const PANEL_HALF_WIDTH: f32 = 0.13;
/// How far beside the rail a block's panel lies.
const PANEL_BESIDE: f32 = 0.27;
/// How long a block's panel is at most, along the rail.
const PANEL_LENGTH: f32 = 0.9;
/// How long a train's symbol is in a panel at most.
const SYMBOL_LENGTH: f32 = 0.36;
/// How much of a panel's length a train's symbol leaves free, the two ends
/// together, where the marks at the panel's ends lie.
const SYMBOL_CLEAR: f32 = 0.4;
/// How long a train's symbol is at the least, however short the panel.
const SYMBOL_SHORTEST: f32 = 0.2;
/// The radius of a train's home ring in the panel of its home block.
const HOME_RADIUS: f32 = 0.105;

/// One piece of a shape, on one layer.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ShapePart {
    /// Everything within `half_width` of a line.
    Band {
        layer: i32,
        line: Vec<Point>,
        half_width: f32,
    },
    Disc {
        layer: i32,
        centre: Point,
        radius: f32,
    },
}

impl ShapePart {
    fn layer(&self) -> i32 {
        match self {
            ShapePart::Band { layer, .. } | ShapePart::Disc { layer, .. } => *layer,
        }
    }

    /// How far `point` is from the part, nothing inside it, and how far from
    /// the line or centre the part is built around.
    fn distances(&self, point: Vec2) -> (f32, f32) {
        let (core, reach) = match self {
            ShapePart::Band {
                line, half_width, ..
            } => (distance_to_line(line, point), *half_width),
            ShapePart::Disc { centre, radius, .. } => {
                (Vec2::from(*centre).distance(point), *radius)
            }
        };
        ((core - reach).max(0.0), core)
    }
}

/// How far a point is from a line of one or more points.
fn distance_to_line(line: &[Point], point: Vec2) -> f32 {
    let to_piece = |pair: &[Point]| {
        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
        let length = (b - a).length_squared();
        if length == 0.0 {
            return point.distance(a);
        }
        let along = ((point - a).dot(b - a) / length).clamp(0.0, 1.0);
        point.distance(a + along * (b - a))
    };
    match line {
        [] => f32::INFINITY,
        [only] => point.distance(Vec2::from(*only)),
        _ => line.windows(2).map(to_piece).fold(f32::INFINITY, f32::min),
    }
}

/// The area a handle takes on the canvas, in layout coordinates: what is
/// drawn of it and what a pointer picks it by.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Shape {
    pub parts: Vec<ShapePart>,
}

impl Shape {
    /// How far `point` on `layer` is from the shape, nothing inside it, and
    /// how far from what the nearest part is built around. `None` if the
    /// shape has no part on the layer.
    fn distances(&self, point: Vec2, layer: i32) -> Option<(f32, f32)> {
        self.parts
            .iter()
            .filter(|part| part.layer() == layer)
            .map(|part| part.distances(point))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))
    }
}

/// The shape that is one disc.
fn disc(layer: i32, centre: Vec2, radius: f32) -> Shape {
    Shape {
        parts: vec![ShapePart::Disc {
            layer,
            centre: centre.into(),
            radius,
        }],
    }
}

/// A handle with its shape.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HandleShape {
    pub handle: Handle,
    pub shape: Shape,
}

/// A handle with its shape and the direction of the line it lies along, for
/// a renderer to draw it by.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OrientedHandle {
    pub handle: Handle,
    pub shape: Shape,
    pub along: Point,
}

impl OrientedHandle {
    /// A handle of a kind that lies along a line, with that line.
    pub fn from_handle_shape(HandleShape { handle, shape }: HandleShape) -> Option<OrientedHandle> {
        let along = handle.lies_along()?.into();
        Some(OrientedHandle {
            handle,
            shape,
            along,
        })
    }
}

/// The pick stack among `handles` for `point` on `layer`: every handle
/// whose shape lies within `tolerance` of the point. Those whose shape holds
/// the point come first and those the tolerance alone reaches after them,
/// each group topmost in handle order first. Handles at one place in the
/// order come nearest first.
pub fn pick_handles(
    handles: &[HandleShape],
    point: Vec2,
    layer: i32,
    tolerance: f32,
) -> Vec<Handle> {
    let mut hits: Vec<(bool, u8, f32, Handle)> = handles
        .iter()
        .filter_map(|HandleShape { handle, shape }| {
            let (outside, core) = shape.distances(point, layer)?;
            (outside <= tolerance).then_some((outside > 0.0, handle.order(), core, *handle))
        })
        .collect();
    hits.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(b.1.cmp(&a.1))
            .then(a.2.total_cmp(&b.2))
            .then(a.3.cmp(&b.3))
    });
    hits.into_iter().map(|hit| hit.3).collect()
}

/// What the user has chosen to inspect or act on.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Selection {
    Subject(Subject),
    Tracks(BTreeSet<TrackID>),
}

#[cfg(test)]
impl SelectionContext {
    fn related_subjects(&self) -> Vec<Subject> {
        self.related.iter().map(|related| related.subject).collect()
    }
}

/// What a selection means in the layout.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SelectionContext {
    /// The subjects the selection covers: a selected subject itself, or for
    /// a set of tracks those tracks, the markers and switches on them, and
    /// every block whose whole section lies in the set. Nothing the layout
    /// does not have.
    pub covered: Vec<Subject>,
    /// The section a selected set of tracks forms, if it is one chain of
    /// connected tracks.
    pub section: Option<Vec<DirectedTrackID>>,
    /// The subjects one relation away from a covered one, each with what it
    /// is to the covered subject, grouped by that.
    pub related: Vec<Related>,
}

/// What a related subject is to the subject it is related to. Every relation
/// has an inverse, which the first subject is to the related one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Relation {
    /// Part of how the track is put together: a block's tracks, the marker
    /// on a track, the switch at its end. Its own inverse.
    Structure,
    /// The block a train has its home in.
    Home,
    /// The train that has its home in a block.
    HomeOf,
    /// The strategy a train follows, its own or the default.
    Follows,
    /// A train that follows a strategy.
    FollowedBy,
    /// A block a destination names.
    Names,
    /// A destination that names a block.
    NamedBy,
    /// A destination a strategy sends trains to.
    Stop,
    /// A strategy that sends trains to a destination.
    StopOf,
    /// A hub that a part of a train or a pulse motor is bound to.
    BoundTo,
    /// A train or a pulse motor with a part bound to a hub.
    Binds,
    /// A switch a pulse motor moves.
    Moves,
    /// A pulse motor that moves a switch.
    MovedBy,
}

impl Relation {
    pub fn inverse(self) -> Self {
        match self {
            Relation::Structure => Relation::Structure,
            Relation::Home => Relation::HomeOf,
            Relation::HomeOf => Relation::Home,
            Relation::Follows => Relation::FollowedBy,
            Relation::FollowedBy => Relation::Follows,
            Relation::Names => Relation::NamedBy,
            Relation::NamedBy => Relation::Names,
            Relation::Stop => Relation::StopOf,
            Relation::StopOf => Relation::Stop,
            Relation::BoundTo => Relation::Binds,
            Relation::Binds => Relation::BoundTo,
            Relation::Moves => Relation::MovedBy,
            Relation::MovedBy => Relation::Moves,
        }
    }
}

/// A subject one relation away from another, with what it is to that one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Related {
    pub relation: Relation,
    pub subject: Subject,
}

/// The subjects a list of changes created.
pub fn created_subjects(changes: &[LayoutChange]) -> Vec<Subject> {
    let subject = |change: &LayoutChange| match change {
        LayoutChange::AddTrack(track) => Some(Subject::Track(*track)),
        LayoutChange::AddConnection(conn) if conn.is_portal() => Some(Subject::Connection(*conn)),
        LayoutChange::SetSwitch(set) if set.from.is_none() => Some(Subject::Switch(set.id)),
        LayoutChange::SetMarker(set) if set.from.is_none() => Some(Subject::Marker(set.id)),
        LayoutChange::SetBlock(set) if set.from.is_none() => Some(Subject::Block(set.id)),
        LayoutChange::SetTrain(set) if set.from.is_none() => Some(Subject::Train(set.id)),
        LayoutChange::SetDestination(set) if set.from.is_none() => {
            Some(Subject::Destination(set.id))
        }
        LayoutChange::SetStrategy(set) if set.from.is_none() => Some(Subject::Strategy(set.id)),
        LayoutChange::SetHub(set) if set.from.is_none() => Some(Subject::Hub(set.id)),
        LayoutChange::SetPulseMotor(set) if set.from.is_none() => Some(Subject::PulseMotor(set.id)),
        _ => None,
    };
    changes.iter().filter_map(subject).collect()
}

/// What one layout shows that another does not: the handles a preview
/// marks. A train's home that lies elsewhere is both removed, where it was,
/// and added.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct HandleDifference {
    /// The handles only the later layout has.
    pub added: Vec<Handle>,
    /// The handles only the earlier layout has, with the shapes they had
    /// there.
    pub removed: Vec<HandleShape>,
}

pub(crate) fn points(line: Vec<Vec2>) -> Vec<Point> {
    line.into_iter().map(Point::from).collect()
}

fn length(line: &[Vec2]) -> f32 {
    line.windows(2).map(|pair| pair[0].distance(pair[1])).sum()
}

/// Where in a block's panel a train's mark goes: at the end its sensor stops
/// at, the first or the last track of the block's section. A panel has these
/// two places and no others: the marks of the trains that share one lie
/// around one another.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum PanelZone {
    First,
    Last,
}

impl PanelZone {
    /// The zone for a train that stands in a block this way. The sensor
    /// stops at the last track travelling with the section facing forward
    /// or against it facing backward, and at the first the other two ways.
    pub(crate) fn for_position(position: LogicalBlockID) -> Self {
        if (position.direction == BlockDirection::Aligned) == (position.facing == Facing::Forward) {
            PanelZone::Last
        } else {
            PanelZone::First
        }
    }

    /// The zone's place on a panel's centreline.
    pub(crate) fn point_on_line(self, line: &[Vec2]) -> Vec2 {
        match self {
            PanelZone::First => line[0],
            PanelZone::Last => line[line.len() - 1],
        }
    }
}

/// Both ends of a track.
fn ends(track: TrackID) -> [DirectedTrackID; 2] {
    let (a, b) = track.orientation.get_cardinals();
    [a, b].map(|side| {
        track
            .get_directed_to(side)
            .expect("a track faces both its cardinals")
    })
}

/// Where the end a directed track heads toward lies: its slot.
fn end_position(end: DirectedTrackID) -> Vec2 {
    SlotID::new(end.track.cell, end.to_cardinal()).position()
}

/// Where the rail of a track end that no rail leads on from stops: a dead
/// end's length from the track's centre toward the end.
fn stub_end(end: DirectedTrackID) -> Vec2 {
    let centre = track_centre(end.track);
    centre + DEAD_END_LENGTH * (end_position(end) - centre).normalize()
}

impl Layout {
    /// The connections that leave a track end.
    fn connections_at(&self, end: DirectedTrackID) -> impl Iterator<Item = TrackConnectionID> + '_ {
        self.connections
            .iter()
            .filter(move |conn| conn.track_a == end || conn.track_b == end)
            .copied()
    }

    /// The portals among the connections.
    fn portals(&self) -> impl Iterator<Item = TrackConnectionID> + '_ {
        self.connections
            .iter()
            .filter(|conn| conn.is_portal())
            .copied()
    }

    fn is_open_end(&self, end: DirectedTrackID) -> bool {
        self.tracks.contains(&end.track) && self.connections_at(end).next().is_none()
    }

    /// The block whose section `track` lies in.
    fn block_containing_track(&self, track: TrackID) -> Option<BlockID> {
        let holds = |data: &crate::layout::block::BlockData| {
            data.section.iter().any(|directed| directed.track == track)
        };
        self.blocks
            .iter()
            .find(|(_, data)| holds(data))
            .map(|(&id, _)| id)
    }

    /// Whether the layout has what `subject` names. A connection is a
    /// subject only while it is a portal, and a slot only while no track
    /// touches it: no other has a handle.
    pub fn has_subject(&self, subject: Subject) -> bool {
        match subject {
            Subject::Block(block) => self.blocks.contains_key(&block),
            Subject::Track(track) => self.tracks.contains(&track),
            Subject::Connection(conn) => conn.is_portal() && self.connections.contains(&conn),
            Subject::Switch(switch) => self.switches.contains_key(&switch),
            Subject::OpenEnd(end) => self.is_open_end(end),
            Subject::Marker(track) => self.markers.contains_key(&track),
            Subject::Train(train) => self.trains.contains_key(&train),
            Subject::Destination(id) => self.destinations.contains_key(&id),
            Subject::Strategy(id) => self.strategies.contains_key(&id),
            Subject::Hub(id) => self.hubs.contains_key(&id),
            Subject::PulseMotor(id) => self.pulse_motors.contains_key(&id),
            Subject::Slot(slot) => self.slot_is_free(slot),
        }
    }

    /// A track's shape: a band along its rail, from its centre half way
    /// along each connection that leaves it, and along its chord toward an
    /// end that has no rail to follow.
    fn track_shape(&self, track: TrackID) -> Shape {
        let centre = track_centre(track);
        let layer = track.cell.l;
        let mut parts = Vec::new();
        for end in ends(track) {
            let before = parts.len();
            for conn in self.connections_at(end) {
                let Some(shape) = connection_shape(conn) else {
                    continue;
                };
                let mut rail = rail_line(&shape);
                if conn.track_a != end {
                    rail.reverse();
                }
                parts.push(ShapePart::Band {
                    layer,
                    line: points(cut(&rail, length(&rail) / 2.0)),
                    half_width: TRACK_HALF_WIDTH,
                });
            }
            if parts.len() == before {
                parts.push(ShapePart::Band {
                    layer,
                    line: points(vec![centre, stub_end(end)]),
                    half_width: TRACK_HALF_WIDTH,
                });
            }
        }
        Shape { parts }
    }

    /// A block's shape: a wider band along the rail of its section, from its
    /// first track's centre to its last's.
    fn block_shape(&self, block: BlockID) -> Shape {
        let Some(data) = self.blocks.get(&block) else {
            return Shape::default();
        };
        let band = |layer: i32, line: Vec<Vec2>| ShapePart::Band {
            layer,
            line: points(line),
            half_width: BLOCK_HALF_WIDTH,
        };
        let mut parts = Vec::new();
        for pair in data.section.windows(2) {
            let (from, to) = (pair[0].track, pair[1].track);
            match connection_shape(TrackConnectionID::new(pair[0], pair[1].opposite())) {
                Some(shape) => parts.push(band(from.cell.l, rail_line(&shape))),
                // A portal has no rail: the band stops at the two centres.
                None => {
                    parts.push(band(from.cell.l, vec![track_centre(from)]));
                    parts.push(band(to.cell.l, vec![track_centre(to)]));
                }
            }
        }
        Shape { parts }
    }

    /// The shape of a placed train's home ring: in the panel of its home
    /// block, at the end its sensor stops at.
    fn home_ring_shape(&self, train: TrainID) -> Option<Shape> {
        let home = self.trains.get(&train)?.home?;
        let layer = self.blocks.get(&home.block)?.section.first()?.track.cell.l;
        let centre = self.panel_place(home.block, PanelZone::for_position(home.forward()))?;
        Some(Shape {
            parts: vec![ShapePart::Disc {
                layer,
                centre: centre.into(),
                radius: HOME_RADIUS,
            }],
        })
    }

    /// The centreline of a block's panel: a line beside the middle of the
    /// block's rail, the way its section runs, as long as the rail up to
    /// `PANEL_LENGTH`. Where the rail bends under it the panel is on the
    /// outside of the bend, where there is room for it; beside straight
    /// rail it is above, or to the left of rail that runs upright. A portal
    /// in the block cuts its rail, and the panel lies along the longest
    /// piece; a block with no rail at all has none.
    pub(crate) fn block_panel(&self, block: BlockID) -> Option<Vec<Vec2>> {
        let section = &self.blocks.get(&block)?.section;
        let rail: Vec<Vec2> = rail_along(section)
            .into_iter()
            .map(|line| line.into_iter().map(Vec2::from).collect::<Vec<_>>())
            .max_by(|a, b| length(a).total_cmp(&length(b)))?;
        let whole = length(&rail);
        if rail.len() < 2 || whole < 1e-4 {
            return None;
        }
        // The middle of the rail: cut off behind, turned round, cut off
        // again.
        let span = whole.min(PANEL_LENGTH);
        let mut middle = cut(&rail, (whole + span) / 2.0);
        middle.reverse();
        let mut middle = cut(&middle, span);
        middle.reverse();
        middle.dedup_by(|a, b| a.distance(*b) < 1e-4);
        if middle.len() < 2 {
            return None;
        }
        // How far the rail turns on the way, to the left counted positive,
        // is the angle from its first piece to its last.
        let first = middle[1] - middle[0];
        let last = middle[middle.len() - 1] - middle[middle.len() - 2];
        let turn = first.perp_dot(last);
        let left = if turn.abs() < 1e-6 * first.length() * last.length() {
            let normal = first.perp();
            if normal.y.abs() > 1e-6 {
                normal.y > 0.0
            } else {
                normal.x < 0.0
            }
        } else {
            turn < 0.0
        };
        let side = if left { PANEL_BESIDE } else { -PANEL_BESIDE };
        Some(
            (0..middle.len())
                .map(|at| {
                    let from = middle[at.saturating_sub(1)];
                    let to = middle[(at + 1).min(middle.len() - 1)];
                    middle[at] + side * (to - from).normalize().perp()
                })
                .collect(),
        )
    }

    /// Where the symbol of a train in the block lies: the middle of the
    /// centreline of the block's panel, the way the panel runs.
    pub(crate) fn block_symbol(&self, block: BlockID) -> Option<Vec<Vec2>> {
        let line = self.block_panel(block)?;
        let whole = length(&line);
        let span = (whole - SYMBOL_CLEAR)
            .clamp(SYMBOL_SHORTEST, SYMBOL_LENGTH)
            .min(whole);
        // Cut off behind, turned round, cut off again, and turned back.
        let mut middle = cut(&line, (whole + span) / 2.0);
        middle.reverse();
        let mut middle = cut(&middle, span);
        middle.reverse();
        Some(middle)
    }

    /// A zone's place in a block's panel.
    pub(crate) fn panel_place(&self, block: BlockID, zone: PanelZone) -> Option<Vec2> {
        Some(zone.point_on_line(&self.block_panel(block)?))
    }

    /// Every canvas handle the layout alone gives, with its shape, in
    /// handle order from the bottom. A train's symbol is where the train
    /// is, which control state says: see [`Layout::control_handles`].
    pub fn handles(&self) -> Vec<HandleShape> {
        let mut handles: Vec<HandleShape> = Vec::new();
        let mut add = |handle: Handle, shape: Shape| handles.push(HandleShape { handle, shape });
        for &block in self.blocks.keys() {
            add(Handle::Block(block), self.block_shape(block));
        }
        for &track in &self.tracks {
            add(Handle::Track(track), self.track_shape(track));
        }
        for conn in self.portals() {
            // One part at each of the two track ends, where their rail stops.
            let parts = [conn.track_a, conn.track_b].map(|end| ShapePart::Disc {
                layer: end.track.cell.l,
                centre: stub_end(end).into(),
                radius: PORTAL_RADIUS,
            });
            let shape = Shape {
                parts: parts.into(),
            };
            add(Handle::Portal(conn), shape);
        }
        for &switch in self.switches.keys() {
            add(
                Handle::Switch(switch),
                self.switch_shape(switch, &PulseMotorStates::new()),
            );
        }
        for &track in &self.tracks {
            for end in ends(track).into_iter().filter(|&end| self.is_open_end(end)) {
                add(
                    Handle::OpenEnd(end),
                    disc(track.cell.l, stub_end(end), OPEN_END_RADIUS),
                );
            }
        }
        for &track in self.markers.keys() {
            let shape = disc(track.cell.l, track_centre(track), MARKER_RADIUS);
            add(Handle::Marker(track), shape);
        }
        for &train in self.trains.keys() {
            if let Some(shape) = self.home_ring_shape(train) {
                add(Handle::HomeRing(train), shape);
            }
        }
        handles
    }

    /// The handle of `slot`, with its shape, if no track touches the slot.
    /// The grid has no end, so these are had one at a time and are not
    /// among [`Layout::handles`].
    pub fn slot_handle(&self, slot: SlotID) -> Option<HandleShape> {
        self.slot_is_free(slot).then(|| HandleShape {
            handle: Handle::Slot(slot),
            shape: disc(slot.cell.l, slot.position(), SLOT_RADIUS),
        })
    }

    /// The grips `selection` gives, with their shapes: handles that show
    /// for what is selected and not for the layout alone. One selected
    /// track has a grip at its centre, unless it lies inside a block's
    /// section with both its ends, where no track can be laid on from it.
    pub fn grips(&self, selection: &Selection) -> Vec<HandleShape> {
        match *selection {
            Selection::Subject(Subject::Track(track)) => {
                let enclosed = self.blocks.values().any(|data| {
                    let inner = data.section.len().saturating_sub(1);
                    data.section
                        .iter()
                        .take(inner)
                        .skip(1)
                        .any(|directed| directed.track == track)
                });
                if !self.tracks.contains(&track) || enclosed {
                    return Vec::new();
                }
                vec![HandleShape {
                    handle: Handle::TrackGrip(track),
                    shape: disc(track.cell.l, track_centre(track), GRIP_RADIUS),
                }]
            }
            // A selected slot has one on itself, as large as the slot.
            Selection::Subject(Subject::Slot(slot)) if self.slot_is_free(slot) => {
                vec![HandleShape {
                    handle: Handle::SlotGrip(slot),
                    shape: disc(slot.cell.l, slot.position(), SLOT_RADIUS),
                }]
            }
            _ => Vec::new(),
        }
    }

    /// What `after` shows that this layout does not, and what this layout
    /// shows that `after` does not. Handles are told apart by their kind and
    /// what names their subject, which for all but a train's is where they
    /// sit; a home ring counts as another where its shape differs. Open ends
    /// are left out: one comes and goes with the tracks around it.
    pub fn handle_difference(&self, after: &Layout) -> HandleDifference {
        let listed = |layout: &Layout| -> Vec<HandleShape> {
            let mut handles = layout.handles();
            handles.retain(|shape| !matches!(shape.handle, Handle::OpenEnd(_)));
            handles
        };
        let (before, after) = (listed(self), listed(after));
        let missing_from = |others: &[HandleShape], one: &HandleShape| {
            !others.iter().any(|other| match one.handle {
                Handle::HomeRing(_) => other == one,
                _ => other.handle == one.handle,
            })
        };
        HandleDifference {
            added: after
                .iter()
                .filter(|one| missing_from(&before, one))
                .map(|one| one.handle)
                .collect(),
            removed: before
                .into_iter()
                .filter(|one| missing_from(&after, one))
                .collect(),
        }
    }

    /// The lines a switch is drawn by with the pulse motors in
    /// `pulse_motor_states`: its position line, and the branch line of each
    /// branch that has a rail. The position line is a short line along the
    /// rail of the branch the switch is set to, about the middle of that
    /// rail. It follows that branch, so it points the way the switch is set,
    /// and lies clear of what a renderer spreads evenly along the branch to
    /// either side of its middle. A switch without a position has no
    /// position line, and neither has one set to a branch without a rail, a
    /// portal. A branch line ends where the position line of its branch
    /// would and starts where the rails of the branches part, at the end of
    /// the straight they share, so that the branch lines have one base.
    pub(crate) fn switch_lines(
        &self,
        switch: SwitchID,
        pulse_motor_states: &PulseMotorStates,
    ) -> (Option<Vec<Vec2>>, Vec<Vec<Vec2>>) {
        let (slot, centre) = (end_position(switch.0), track_centre(switch.0.track));
        let branches = self.branches(switch);
        let position = self.switch_position(switch, pulse_motor_states);
        // The rail of each branch from the switch's track on, and how far
        // along it its middle is.
        let rails: Vec<(TrackConnectionID, Vec<Vec2>, f32)> = branches
            .iter()
            .filter_map(|&branch| {
                let mut rail = rail_line(&connection_shape(branch)?);
                if branch.track_a != switch.0 {
                    rail.reverse();
                }
                let length: f32 = rail.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
                Some((branch, rail, length / 2.0))
            })
            .collect();
        // The part of a rail between two distances along it.
        let stretch = |rail: &[Vec2], from: f32, to: f32| {
            let mut line = cut(rail, to);
            line.reverse();
            let mut line = cut(&line, to - from);
            line.reverse();
            line
        };
        // Where the rail of a branch that bends leaves the straight: up to
        // there all the rails run as one.
        let base = (centre.distance(slot) - ARC_TANGENT).max(0.0);
        let position_line = rails
            .iter()
            .find(|(branch, ..)| Some(*branch) == position)
            .map(|(_, rail, middle)| stretch(rail, middle - SWITCH_REACH, middle + SWITCH_REACH));
        let branch_lines = rails
            .iter()
            .map(|(_, rail, middle)| stretch(rail, base, middle + SWITCH_REACH))
            .collect();
        (position_line, branch_lines)
    }

    /// A switch's shape with the pulse motors in `pulse_motor_states`: a
    /// band about its position line, where it has one, and about each of its
    /// branch lines.
    /// A switch that has neither, all its branches portals, has a dot at its
    /// place.
    pub(crate) fn switch_shape(
        &self,
        switch: SwitchID,
        pulse_motor_states: &PulseMotorStates,
    ) -> Shape {
        let (slot, centre) = (end_position(switch.0), track_centre(switch.0.track));
        let layer = switch.0.track.cell.l;
        let (position_line, branch_lines) = self.switch_lines(switch, pulse_motor_states);
        let mut lines: Vec<Vec<Vec2>> = position_line.into_iter().chain(branch_lines).collect();
        if lines.is_empty() {
            lines.push(vec![
                slot + SWITCH_INSET * (centre - slot).normalize_or_zero(),
            ]);
        }
        Shape {
            parts: lines
                .into_iter()
                .map(|line| ShapePart::Band {
                    layer,
                    line: line.into_iter().map(Point::from).collect(),
                    half_width: SWITCH_HALF_WIDTH,
                })
                .collect(),
        }
    }

    /// The pick stack for `point` on `layer`: see [`pick`].
    pub fn pick_handles_at(&self, point: Vec2, layer: i32, tolerance: f32) -> Vec<Handle> {
        pick_handles(&self.handles(), point, layer, tolerance)
    }

    /// The tracks on `layer` whose centre lies in the box two corners span.
    pub fn tracks_in_box(&self, a: Vec2, b: Vec2, layer: i32) -> BTreeSet<TrackID> {
        let (low, high) = (a.min(b), a.max(b));
        let inside = |track: &&TrackID| {
            let centre = track_centre(**track);
            track.cell.l == layer && centre.cmpge(low).all() && centre.cmple(high).all()
        };
        self.tracks.iter().filter(inside).copied().collect()
    }

    /// The section a set of tracks forms: all of them as one chain of
    /// connected directed tracks, from the lesser of its two end tracks to
    /// the greater. `None` if the set is empty, names a track the layout
    /// lacks, falls into several chains, closes into a ring, or holds more
    /// than one connection at a track end.
    pub fn section_through_tracks(
        &self,
        tracks: &BTreeSet<TrackID>,
    ) -> Option<Vec<DirectedTrackID>> {
        if tracks.is_empty() || !tracks.is_subset(&self.tracks) {
            return None;
        }
        // The way on from a track end within the set: the directed track a
        // chain goes on with, heading away from the connection it came by.
        let onward = |end: DirectedTrackID| -> Result<Option<DirectedTrackID>, ()> {
            let mut within = self
                .connections_at(end)
                .map(|conn| {
                    if conn.track_a == end {
                        conn.track_b
                    } else {
                        conn.track_a
                    }
                })
                .filter(|far| far.track != end.track && tracks.contains(&far.track))
                .map(|far| far.opposite());
            match (within.next(), within.next()) {
                (next, None) => Ok(next),
                _ => Err(()),
            }
        };
        let mut starts = Vec::new();
        for &track in tracks {
            let [a, b] = ends(track);
            match (onward(a).ok()?, onward(b).ok()?) {
                (Some(_), Some(_)) => {}
                (None, Some(_)) => starts.push(b),
                (Some(_), None) => starts.push(a),
                (None, None) if tracks.len() == 1 => return Some(vec![a]),
                (None, None) => return None,
            }
        }
        // Tracks are visited in order, so the first start is the lesser end.
        let [start, _] = starts[..] else {
            return None;
        };
        let mut section = vec![start];
        while let Some(next) = onward(*section.last()?).ok()? {
            if section.len() == tracks.len() {
                return None;
            }
            section.push(next);
        }
        (section.len() == tracks.len()).then_some(section)
    }

    /// The subjects one relation away from `subject`, each with what it is
    /// to `subject`. The relations run both ways.
    fn relations(&self, subject: Subject) -> Vec<Related> {
        // Those that are part of how the track is put together, and the rest.
        let mut related = Vec::new();
        let mut named = Vec::new();
        let mut name = |relation: Relation, subject: Subject| {
            named.push(Related { relation, subject });
        };
        match subject {
            Subject::Track(track) => {
                related.extend(
                    self.markers
                        .contains_key(&track)
                        .then_some(Subject::Marker(track)),
                );
                for end in ends(track) {
                    if self.switches.contains_key(&SwitchID(end)) {
                        related.push(Subject::Switch(SwitchID(end)));
                    }
                    if self.is_open_end(end) {
                        related.push(Subject::OpenEnd(end));
                    }
                    // The portals at this end, and the switches a branch
                    // leads here from.
                    for conn in self.connections_at(end) {
                        if conn.is_portal() {
                            related.push(Subject::Connection(conn));
                        }
                        let far = if conn.track_a == end {
                            conn.track_b
                        } else {
                            conn.track_a
                        };
                        if self.switches.contains_key(&SwitchID(far)) {
                            related.push(Subject::Switch(SwitchID(far)));
                        }
                    }
                }
                related.extend(self.block_containing_track(track).map(Subject::Block));
            }
            Subject::Connection(conn) => {
                related.push(Subject::Track(conn.track_a.track));
                related.push(Subject::Track(conn.track_b.track));
            }
            Subject::Marker(track) => {
                related.push(Subject::Track(track));
                let ends_on = |id: &&BlockID| id.track_a == track || id.track_b == track;
                related.extend(
                    self.blocks
                        .keys()
                        .find(ends_on)
                        .map(|&id| Subject::Block(id)),
                );
            }
            Subject::Switch(switch) => {
                if let Some(data) = self.switches.get(&switch) {
                    for pulse_motor in data.pulse_motors() {
                        name(Relation::MovedBy, Subject::PulseMotor(pulse_motor));
                    }
                }
                related.push(Subject::Track(switch.0.track));
                for conn in self.connections_at(switch.0) {
                    let far = if conn.track_a == switch.0 {
                        conn.track_b
                    } else {
                        conn.track_a
                    };
                    related.push(Subject::Track(far.track));
                }
            }
            Subject::OpenEnd(end) => related.push(Subject::Track(end.track)),
            Subject::Block(block) => {
                if let Some(data) = self.blocks.get(&block) {
                    related.extend(
                        data.section
                            .iter()
                            .map(|directed| Subject::Track(directed.track)),
                    );
                }
                for track in [block.track_a, block.track_b] {
                    if self.markers.contains_key(&track) {
                        related.push(Subject::Marker(track));
                    }
                }
                if let Some(train) = self.train_with_home_in(block) {
                    name(Relation::HomeOf, Subject::Train(train));
                }
                for (&id, destination) in &self.destinations {
                    if destination.names_block(block) {
                        name(Relation::NamedBy, Subject::Destination(id));
                    }
                }
            }
            Subject::Train(train) => {
                let data = self.trains.get(&train);
                if let Some(home) = data.and_then(|data| data.home) {
                    name(Relation::Home, Subject::Block(home.block));
                }
                if let Some(followed) = data.and_then(|data| self.followed_strategy(data)) {
                    name(Relation::Follows, Subject::Strategy(followed));
                }
                let bindings = data.into_iter().flat_map(|data| data.hardware.bindings());
                let hubs: BTreeSet<HubID> = bindings.map(|binding| binding.hub).collect();
                for hub in hubs {
                    name(Relation::BoundTo, Subject::Hub(hub));
                }
            }
            Subject::Hub(hub) => {
                for (&train, data) in &self.trains {
                    if data.hardware.bindings().any(|binding| binding.hub == hub) {
                        name(Relation::Binds, Subject::Train(train));
                    }
                }
                for (&pulse_motor, data) in &self.pulse_motors {
                    if data.binding.is_some_and(|binding| binding.hub == hub) {
                        name(Relation::Binds, Subject::PulseMotor(pulse_motor));
                    }
                }
            }
            Subject::PulseMotor(pulse_motor) => {
                let binding = self.pulse_motors.get(&pulse_motor);
                if let Some(binding) = binding.and_then(|data| data.binding) {
                    name(Relation::BoundTo, Subject::Hub(binding.hub));
                }
                for (&switch, data) in &self.switches {
                    if data.pulse_motors().any(|held| held == pulse_motor) {
                        name(Relation::Moves, Subject::Switch(switch));
                    }
                }
            }
            Subject::Destination(id) => {
                if let Some(destination) = self.destinations.get(&id) {
                    for &block in destination.blocks.keys() {
                        name(Relation::Names, Subject::Block(block));
                    }
                }
                for (&strategy, data) in &self.strategies {
                    if data.names_destination(id) {
                        name(Relation::StopOf, Subject::Strategy(strategy));
                    }
                }
            }
            Subject::Strategy(id) => {
                if let Some(strategy) = self.strategies.get(&id) {
                    for &destination in strategy.destinations() {
                        name(Relation::Stop, Subject::Destination(destination));
                    }
                }
                for (&train, data) in &self.trains {
                    if self.followed_strategy(data) == Some(id) {
                        name(Relation::FollowedBy, Subject::Train(train));
                    }
                }
            }
            Subject::Slot(_) => {}
        }
        let structure = related.into_iter().map(|subject| Related {
            relation: Relation::Structure,
            subject,
        });
        structure.chain(named).collect()
    }

    /// What `selection` means in this layout.
    pub fn selection_context(&self, selection: &Selection) -> SelectionContext {
        let mut covered: BTreeSet<Subject> = BTreeSet::new();
        let mut section = None;
        match selection {
            Selection::Subject(subject) => {
                covered.extend(self.has_subject(*subject).then_some(*subject));
            }
            Selection::Tracks(tracks) => {
                let tracks: BTreeSet<TrackID> =
                    tracks.intersection(&self.tracks).copied().collect();
                for &track in &tracks {
                    covered.insert(Subject::Track(track));
                    covered.extend(
                        self.markers
                            .contains_key(&track)
                            .then_some(Subject::Marker(track)),
                    );
                    for end in ends(track) {
                        if self.switches.contains_key(&SwitchID(end)) {
                            covered.insert(Subject::Switch(SwitchID(end)));
                        }
                    }
                }
                for (&block, data) in &self.blocks {
                    if data
                        .section
                        .iter()
                        .all(|directed| tracks.contains(&directed.track))
                    {
                        covered.insert(Subject::Block(block));
                    }
                }
                section = self.section_through_tracks(&tracks);
            }
        }
        let related: BTreeSet<Related> = covered
            .iter()
            .flat_map(|&subject| self.relations(subject))
            .filter(|related| !covered.contains(&related.subject))
            .collect();
        SelectionContext {
            covered: covered.into_iter().collect(),
            section,
            related: related.into_iter().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    /// Whether `subject` is related back to one it is related to, by the
    /// inverse relation.
    fn related_back(layout: &Layout, related: Related, subject: Subject) -> bool {
        layout.relations(related.subject).contains(&Related {
            relation: related.relation.inverse(),
            subject,
        })
    }

    use super::*;
    use crate::geometry::GestureEnd;
    use crate::primitives::{Cardinal, CellID, Orientation};
    use crate::testing::{
        add_chain, against, aligned, ew, home, ns, oval_with_siding, straight_two_blocks, toward,
        track,
    };

    #[test]
    fn a_pick_gives_what_lies_under_the_point_topmost_first() {
        // Block `a` is tracks 0..=2 with a marker on each endpoint track.
        let fixture = straight_two_blocks();
        let layout = &fixture.layout;
        let at = |x: f32, y: f32| layout.pick_handles_at(Vec2::new(x, y), 0, 0.0);
        assert_eq!(at(4.0, 0.0), [Handle::Track(ew(4, 0))]);
        assert_eq!(
            at(1.0, 0.0),
            [Handle::Track(ew(1, 0)), Handle::Block(fixture.a)]
        );
        assert_eq!(
            at(0.0, 0.0),
            [
                Handle::Marker(ew(0, 0)),
                Handle::Track(ew(0, 0)),
                Handle::Block(fixture.a)
            ]
        );
        // Beside the rail the block's band still lies, the track's does not.
        assert_eq!(at(1.0, 0.2), [Handle::Block(fixture.a)]);
        assert_eq!(at(1.0, 0.6), []);
        // Where two tracks meet both hold the point, the nearer one first.
        assert_eq!(
            at(4.45, 0.0),
            [Handle::Track(ew(4, 0)), Handle::Track(ew(5, 0))]
        );
        // Another layer has nothing.
        assert_eq!(layout.pick_handles_at(Vec2::new(1.0, 0.0), 1, 0.5), []);
    }

    #[test]
    fn what_holds_the_point_comes_before_what_the_tolerance_reaches() {
        let fixture = straight_two_blocks();
        let layout = &fixture.layout;
        // On the track just beside its marker: the marker lies higher in
        // handle order, and is only near.
        assert_eq!(
            layout.pick_handles_at(Vec2::new(0.2, 0.0), 0, 0.1),
            [
                Handle::Track(ew(0, 0)),
                Handle::Block(fixture.a),
                Handle::Marker(ew(0, 0)),
            ]
        );
        // Off the rail both are near misses, and the marker comes first.
        let near = layout.pick_handles_at(Vec2::new(0.0, 0.35), 0, 0.3);
        assert_eq!(
            near,
            [
                Handle::Marker(ew(0, 0)),
                Handle::Track(ew(0, 0)),
                Handle::Block(fixture.a)
            ]
        );
        // With no tolerance a miss is a miss.
        assert_eq!(layout.pick_handles_at(Vec2::new(0.0, 0.35), 0, 0.0), []);
    }

    #[test]
    fn open_ends_switches_and_trains_can_be_pointed_at() {
        let fixture = straight_two_blocks();
        let west = toward(ew(0, 0), Cardinal::W);
        let stack = fixture
            .layout
            .pick_handles_at(Vec2::new(-0.25, 0.0), 0, 0.0);
        assert_eq!(stack[0], Handle::OpenEnd(west));
        assert!(stack.contains(&Handle::Track(ew(0, 0))));
        // A connected end is no open end.
        let handles = fixture.layout.handles();
        let open: Vec<Handle> = handles
            .iter()
            .map(|shape| shape.handle)
            .filter(|handle| matches!(handle, Handle::OpenEnd(_)))
            .collect();
        assert_eq!(
            open,
            [
                Handle::OpenEnd(west),
                Handle::OpenEnd(toward(ew(9, 0), Cardinal::E))
            ]
        );

        // The stem of the siding's switch heads east into two branches.
        let siding = oval_with_siding();
        let stem = toward(track(0, 0, Orientation::NE), Cardinal::E);
        assert!(siding.layout.switches.contains_key(&SwitchID(stem)));
        // Nothing moves it, so it has no position and no position line: it
        // is pointed at on its branch lines. Each branch has one, and they
        // start at one place.
        let shape = siding
            .layout
            .switch_shape(SwitchID(stem), &PulseMotorStates::new());
        let (position_line, branch_lines) = siding
            .layout
            .switch_lines(SwitchID(stem), &PulseMotorStates::new());
        assert_eq!(position_line, None);
        assert_eq!(branch_lines.len(), 2);
        assert_eq!(shape.parts.len(), 2);
        assert!(branch_lines[0][0].distance(branch_lines[1][0]) < 1e-4);
        for line in &branch_lines {
            let stack = siding.layout.pick_handles_at(line[line.len() - 1], 0, 0.0);
            assert_eq!(stack[0], Handle::Switch(SwitchID(stem)));
        }

        // A train's ring lies in the panel of its home block, at the end its
        // sensor stops at, and nowhere before the train has a home.
        let mut layout = fixture.layout.clone();
        let train = Handle::HomeRing(fixture.train);
        assert!(!layout.handles().iter().any(|shape| shape.handle == train));
        home(&mut layout, fixture.train, aligned(fixture.a));
        let handles = layout.handles();
        let shape = &handles
            .iter()
            .find(|shape| shape.handle == train)
            .unwrap()
            .shape;
        let [ShapePart::Disc { centre, .. }] = &shape.parts[..] else {
            panic!("a train's shape is one disc");
        };
        // Block a is tracks 0 to 2 heading east: its panel is above it, from
        // 0.55 to 1.45, and a train travelling with it stops at the east end.
        assert!((Vec2::from(*centre) - Vec2::new(1.45, PANEL_BESIDE)).length() < 1e-4);
        assert_eq!(layout.pick_handles_at(Vec2::from(*centre), 0, 0.0), [train]);
        home(&mut layout, fixture.train, against(fixture.a));
        let west = layout.home_ring_shape(fixture.train).unwrap();
        let [ShapePart::Disc { centre, .. }] = &west.parts[..] else {
            panic!("a train's shape is one disc");
        };
        assert!((Vec2::from(*centre) - Vec2::new(0.55, PANEL_BESIDE)).length() < 1e-4);
        let handles = layout.handles();
        // Handles come in handle order from the bottom.
        let order: Vec<u8> = handles.iter().map(|shape| shape.handle.order()).collect();
        assert!(order.is_sorted());
    }

    #[test]
    fn a_selected_track_has_a_grip_unless_a_block_encloses_it() {
        // Block `a` is tracks 0..=2: the middle one has both ends inside.
        let layout = straight_two_blocks().layout;
        let of = |track| layout.grips(&Selection::Subject(Subject::Track(track)));
        let end = of(ew(0, 0));
        assert_eq!(end.len(), 1);
        assert_eq!(end[0].handle, Handle::TrackGrip(ew(0, 0)));
        assert_eq!(end[0].handle.subject(), Subject::Track(ew(0, 0)));
        assert!(of(ew(1, 0)).is_empty());
        assert!(of(ew(0, 5)).is_empty(), "no track, no grip");
        // A set of tracks has none, even of one track.
        assert!(
            layout
                .grips(&Selection::Tracks([ew(0, 0)].into()))
                .is_empty()
        );
    }

    #[test]
    fn a_grip_is_picked_above_all_that_lies_under_it() {
        let fixture = straight_two_blocks();
        let layout = &fixture.layout;
        let state = crate::simulation::SimulationState::default();
        let selected = Selection::Subject(Subject::Track(ew(0, 0)));
        let at = track_centre(ew(0, 0));
        let stack = layout.pick_handles_in_state(&state, &layout.grips(&selected), at, 0, 0.0);
        assert_eq!(stack[0], Handle::TrackGrip(ew(0, 0)));
        assert!(stack.contains(&Handle::Marker(ew(0, 0))));
        let bare = layout.pick_handles_in_state(&state, &[], at, 0, 0.0);
        assert_eq!(bare[..], stack[1..]);
    }

    #[test]
    fn a_slot_has_a_grip_unless_a_track_touches_it() {
        let mut layout = Layout::default();
        add_chain(&mut layout, &[ew(0, 0)]);
        let cell = CellID::new(0, 0, 0);
        let north = SlotID::new(cell, Cardinal::N);
        let HandleShape { handle, shape } = layout.slot_handle(north).unwrap();
        assert_eq!(handle, Handle::Slot(north));
        assert_eq!(handle.subject(), Subject::Slot(north));
        // It lies under every other handle: what reaches over it is picked
        // before it.
        let over = HandleShape {
            handle: Handle::Marker(ew(0, 0)),
            shape: shape.clone(),
        };
        let slot = HandleShape {
            handle,
            shape: shape.clone(),
        };
        let stack = pick_handles(&[slot, over], north.position(), 0, 0.0);
        assert_eq!(stack, [Handle::Marker(ew(0, 0)), handle]);
        assert!(layout.has_subject(Subject::Slot(north)));
        assert_eq!(shape.distances(north.position(), 0), Some((0.0, 0.0)));
        // The track's two slots have none, from whichever cell they are named.
        let east = SlotID::new(cell, Cardinal::E);
        assert_eq!(layout.slot_handle(east), None);
        assert!(!layout.has_subject(Subject::Slot(east)));
        let west = SlotID::new(CellID::new(-1, 0, 0), Cardinal::E);
        assert_eq!(layout.slot_handle(west), None);
        // Of the slots in a box, the free ones.
        let free = layout.free_slots_in_box(Vec2::splat(-0.6), Vec2::splat(0.6), 0);
        let south = SlotID::new(cell, Cardinal::S);
        assert_eq!(free.len(), 2);
        assert!(free.contains(&north) && free.contains(&south));
    }

    #[test]
    fn the_slot_nearest_a_point_is_the_one_on_the_side_it_leans_to() {
        let cell = CellID::new(2, 1, 0);
        let near = |x, y| SlotID::nearest(Vec2::new(x, y), 0);
        assert_eq!(near(2.4, 1.1), SlotID::new(cell, Cardinal::E));
        assert_eq!(near(2.6, 1.1), SlotID::new(cell, Cardinal::E));
        assert_eq!(near(1.9, 0.6), SlotID::new(cell, Cardinal::S));
        assert_eq!(near(1.6, 1.0), SlotID::new(cell, Cardinal::W));
    }

    #[test]
    fn a_stroke_starts_from_a_track_or_from_a_crossed_slot() {
        let track = ew(2, 0);
        let on = Some(StrokeStart::Track(track));
        assert_eq!(Handle::TrackGrip(track).stroke_start(), on);
        let end = Handle::OpenEnd(toward(track, Cardinal::E));
        assert_eq!(end.stroke_start(), None);
        let cell = CellID::new(0, 0, 0);
        let slot = SlotID::new(cell, Cardinal::W);
        assert_eq!(Handle::Slot(slot).stroke_start(), None);
        let start = Handle::SlotGrip(slot).stroke_start().unwrap();
        assert_eq!(start, StrokeStart::Slot(slot));
        assert_eq!((start.track(), start.crossed()), (None, vec![slot]));
        assert_eq!(StrokeStart::Track(track).crossed(), []);
        assert_eq!(Handle::Track(track).stroke_start(), None);
        // From the west slot the first track lies in whichever of the
        // slot's two cells the pointer leaves next.
        // A grip lies along its track's chord, or across its slot's cell
        // side: a line, whichever way it is given.
        let along = |handle: Handle| handle.lies_along().map(Vec2::abs);
        assert_eq!(along(Handle::TrackGrip(track)), Some(Vec2::X));
        assert_eq!(along(Handle::TrackGrip(ns(0, 0))), Some(Vec2::Y));
        assert_eq!(along(Handle::Slot(slot)), Some(Vec2::X));
        assert_eq!(along(Handle::Track(track)), None);
        let through = |next: SlotID, cell: CellID| {
            let crossed = [start.crossed(), vec![next]].concat();
            let end = GestureEnd { cell, track: None };
            crate::geometry::stroke(start.track(), &crossed, &end).runs
        };
        let east = CellID::new(1, 0, 0);
        assert_eq!(through(SlotID::new(cell, Cardinal::E), east), [[ew(0, 0)]]);
        let west = CellID::new(-2, 0, 0);
        assert_eq!(
            through(SlotID::new(CellID::new(-1, 0, 0), Cardinal::W), west),
            [[ew(-1, 0)]]
        );
    }

    #[test]
    fn a_set_of_tracks_that_forms_one_chain_is_a_section() {
        let fixture = straight_two_blocks();
        let layout = &fixture.layout;
        let set = |xs: &[i32]| xs.iter().map(|&x| ew(x, 0)).collect::<BTreeSet<_>>();
        let east: Vec<_> = (3..=6).map(|x| toward(ew(x, 0), Cardinal::E)).collect();
        assert_eq!(
            layout.section_through_tracks(&set(&[5, 3, 6, 4])),
            Some(east)
        );
        assert_eq!(
            layout.section_through_tracks(&set(&[4])).map(|s| s.len()),
            Some(1)
        );
        // Two chains, an unknown track, and nothing at all are no section.
        assert_eq!(layout.section_through_tracks(&set(&[3, 4, 6])), None);
        assert_eq!(layout.section_through_tracks(&set(&[3, 40])), None);
        assert_eq!(layout.section_through_tracks(&set(&[])), None);

        let siding = oval_with_siding().layout;
        // A whole ring has no ends.
        let ring = crate::testing::oval().layout;
        assert_eq!(ring.section_through_tracks(&ring.tracks), None);
        // Both branches of a switch are more than one way on.
        let stem = track(0, 0, Orientation::NE);
        let forked = BTreeSet::from([stem, ew(1, 0), track(1, 0, Orientation::NW)]);
        assert_eq!(siding.section_through_tracks(&forked), None);
        // One branch alone is a chain, whatever a block makes of the switch.
        let through = BTreeSet::from([stem, ew(1, 0), ew(2, 0)]);
        assert_eq!(
            siding.section_through_tracks(&through).map(|s| s.len()),
            Some(3)
        );
        // What comes back is what a block's section is checked as.
        let bottom: BTreeSet<TrackID> = (2..=5).map(|x| ew(x, 0)).collect();
        let section = siding.section_through_tracks(&bottom).unwrap();
        assert!(matches!(
            siding.check_section(&section),
            Ok(_) | Err(crate::layout::SectionError::Overlaps(_))
        ));
    }

    #[test]
    fn tracks_in_a_box_are_those_whose_centre_it_holds() {
        let layout = straight_two_blocks().layout;
        let boxed = layout.tracks_in_box(Vec2::new(5.4, 0.3), Vec2::new(2.8, -0.3), 0);
        assert_eq!(boxed, BTreeSet::from([ew(3, 0), ew(4, 0), ew(5, 0)]));
        assert!(
            layout
                .tracks_in_box(Vec2::new(5.4, 0.3), Vec2::new(2.8, 0.1), 0)
                .is_empty()
        );
        assert!(
            layout
                .tracks_in_box(Vec2::new(5.4, 0.3), Vec2::new(2.8, -0.3), 1)
                .is_empty()
        );
    }

    #[test]
    fn the_context_of_a_subject_is_itself_and_what_it_is_related_to() {
        let fixture = straight_two_blocks();
        let mut layout = fixture.layout.clone();
        home(&mut layout, fixture.train, aligned(fixture.a));
        let of = |subject: Subject| layout.selection_context(&Selection::Subject(subject));

        let block = of(Subject::Block(fixture.a));
        assert_eq!(block.covered, [Subject::Block(fixture.a)]);
        assert_eq!(block.section, None);
        assert_eq!(
            block.related_subjects(),
            [
                Subject::Track(ew(0, 0)),
                Subject::Track(ew(1, 0)),
                Subject::Track(ew(2, 0)),
                Subject::Marker(ew(0, 0)),
                Subject::Marker(ew(2, 0)),
                Subject::Train(fixture.train),
            ]
        );
        assert_eq!(
            of(Subject::Train(fixture.train)).related_subjects(),
            [Subject::Block(fixture.a)]
        );
        let west = Subject::OpenEnd(toward(ew(0, 0), Cardinal::W));
        assert_eq!(
            of(Subject::Track(ew(0, 0))).related_subjects(),
            [Subject::Block(fixture.a), west, Subject::Marker(ew(0, 0))]
        );
        assert_eq!(of(west).related_subjects(), [Subject::Track(ew(0, 0))]);
        assert_eq!(
            of(Subject::Marker(ew(0, 0))).related_subjects(),
            [Subject::Block(fixture.a), Subject::Track(ew(0, 0))]
        );
        // The relations run both ways.
        for shape in layout.handles() {
            for related in layout.relations(shape.handle.subject()) {
                assert!(
                    related_back(&layout, related, shape.handle.subject()),
                    "{related:?} is not related back to {:?}",
                    shape.handle.subject()
                );
            }
        }
        // What the layout lacks covers nothing.
        assert_eq!(of(Subject::Track(ns(40, 0))), SelectionContext::default());
    }

    #[test]
    fn destinations_and_strategies_are_subjects_with_no_handle() {
        use crate::layout::destination::Destination;
        use crate::layout::strategy::{Strategy, StrategyPolicy};
        use crate::testing::{destination, strategy};
        use crate::time::Duration;
        let fixture = straight_two_blocks();
        let mut layout = fixture.layout.clone();
        let stop = destination(&mut layout, 1, Destination::for_block(fixture.b));
        let schedule = Strategy {
            name: "there".to_string(),
            policy: StrategyPolicy::Schedule {
                destinations: vec![stop],
                dwell: Duration::ZERO,
            },
        };
        let followed = strategy(&mut layout, 1, schedule);
        // The train follows the strategy as the layout's default.
        layout.default_strategy = Some(followed);
        let of = |subject: Subject| layout.selection_context(&Selection::Subject(subject));

        let (stop, followed) = (Subject::Destination(stop), Subject::Strategy(followed));
        assert_eq!(of(stop).covered, [stop]);
        assert_eq!(
            of(stop).related_subjects(),
            [Subject::Block(fixture.b), followed]
        );
        assert_eq!(
            of(followed).related_subjects(),
            [Subject::Train(fixture.train), stop]
        );
        assert!(
            of(Subject::Block(fixture.b))
                .related_subjects()
                .contains(&stop)
        );
        assert_eq!(
            of(Subject::Train(fixture.train)).related_subjects(),
            [followed]
        );
        // Each says what it is to the subject it is related to.
        let relation = |of_subject: Subject, to: Subject| {
            let found = of(of_subject).related.into_iter().find(|r| r.subject == to);
            found.map(|related| related.relation)
        };
        let train = Subject::Train(fixture.train);
        assert_eq!(relation(train, followed), Some(Relation::Follows));
        assert_eq!(relation(followed, train), Some(Relation::FollowedBy));
        assert_eq!(relation(followed, stop), Some(Relation::Stop));
        assert_eq!(relation(stop, followed), Some(Relation::StopOf));
        let block = Subject::Block(fixture.b);
        assert_eq!(relation(stop, block), Some(Relation::Names));
        assert_eq!(relation(block, stop), Some(Relation::NamedBy));
        // Neither shows on the canvas, and both relations run both ways.
        let shown = |subject: Subject| {
            layout
                .handles()
                .iter()
                .any(|shape| shape.handle.subject() == subject)
        };
        assert!(!shown(stop) && !shown(followed));
        for subject in [stop, followed] {
            for related in layout.relations(subject) {
                assert!(related_back(&layout, related, subject));
            }
        }
        // One the layout lacks is no selection.
        assert_eq!(
            of(Subject::Destination(DestinationID(9))),
            SelectionContext::default()
        );
    }

    #[test]
    fn a_switch_is_related_to_its_track_and_where_its_branches_lead() {
        let layout = oval_with_siding().layout;
        let stem = track(0, 0, Orientation::NE);
        let switch = Subject::Switch(SwitchID(toward(stem, Cardinal::E)));
        let context = layout.selection_context(&Selection::Subject(switch));
        assert_eq!(
            context.related_subjects(),
            [
                Subject::Track(stem),
                Subject::Track(ew(1, 0)),
                Subject::Track(track(1, 0, Orientation::NW)),
            ]
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
        );
        for shape in layout.handles() {
            for related in layout.relations(shape.handle.subject()) {
                assert!(related_back(&layout, related, shape.handle.subject()));
            }
        }
    }

    #[test]
    fn a_portal_is_a_handle_at_both_track_ends_it_joins() {
        use crate::editing::{LayoutCommand, LayoutEditor};
        let mut editor = LayoutEditor::new(Layout::default());
        for tracks in [vec![ew(0, 0), ew(1, 0)], vec![ew(5, 3)]] {
            editor
                .apply_command(LayoutCommand::AddTracks(tracks))
                .unwrap();
        }
        let (near, far) = (toward(ew(1, 0), Cardinal::E), toward(ew(5, 3), Cardinal::W));
        let conn = TrackConnectionID::new(near, far);
        let added = editor
            .apply_command(LayoutCommand::AddConnection(conn))
            .unwrap();
        let portal = Handle::Portal(conn);
        assert_eq!(added.created_subjects, [portal.subject()]);
        let layout = editor.layout();

        // It lies where the rail of each end stops, above the track there,
        // and the two ends are open no longer.
        let at = |x: f32, y: f32| layout.pick_handles_at(Vec2::new(x, y), 0, 0.0);
        assert_eq!(at(1.25, 0.0), [portal, Handle::Track(ew(1, 0))]);
        assert_eq!(at(4.75, 3.0), [portal, Handle::Track(ew(5, 3))]);
        assert!(!layout.has_subject(Subject::OpenEnd(near)));
        assert!(!layout.has_subject(Subject::OpenEnd(far)));
        // A continuous connection is no portal.
        let joined = ew(0, 0).get_connection_to(ew(1, 0)).unwrap();
        assert!(!layout.has_subject(Subject::Connection(joined)));

        let context = layout.selection_context(&Selection::Subject(portal.subject()));
        assert_eq!(
            context.related_subjects(),
            [Subject::Track(ew(1, 0)), Subject::Track(ew(5, 3))]
        );
        for shape in layout.handles() {
            for related in layout.relations(shape.handle.subject()) {
                assert!(related_back(layout, related, shape.handle.subject()));
            }
        }
        let order: Vec<u8> = layout.handles().iter().map(|s| s.handle.order()).collect();
        assert!(order.is_sorted());

        // Removing it takes the handle away and opens both ends again.
        let before = layout.clone();
        editor
            .apply_command(LayoutCommand::RemoveConnection(conn))
            .unwrap();
        let difference = before.handle_difference(editor.layout());
        assert_eq!(difference.added, []);
        assert_eq!(difference.removed.len(), 1);
        assert_eq!(difference.removed[0].handle, portal);
        assert!(editor.layout().has_subject(Subject::OpenEnd(near)));
    }

    #[test]
    fn the_context_of_a_set_of_tracks_covers_what_lies_wholly_in_it() {
        let fixture = straight_two_blocks();
        let layout = &fixture.layout;
        let of = |xs: &[i32]| {
            let tracks = xs.iter().map(|&x| ew(x, 0)).collect();
            layout.selection_context(&Selection::Tracks(tracks))
        };
        // All of block `a` and one track more.
        let context = of(&[0, 1, 2, 3]);
        assert_eq!(
            context.covered,
            [
                Subject::Block(fixture.a),
                Subject::Track(ew(0, 0)),
                Subject::Track(ew(1, 0)),
                Subject::Track(ew(2, 0)),
                Subject::Track(ew(3, 0)),
                Subject::Marker(ew(0, 0)),
                Subject::Marker(ew(2, 0)),
            ]
        );
        assert_eq!(context.section.as_ref().map(Vec::len), Some(4));
        assert_eq!(
            context.related_subjects(),
            [Subject::OpenEnd(toward(ew(0, 0), Cardinal::W))]
        );
        // Part of a block covers its tracks and is related to the block.
        let context = of(&[1, 2]);
        assert!(!context.covered.contains(&Subject::Block(fixture.a)));
        assert_eq!(context.related_subjects(), [Subject::Block(fixture.a)]);
        // Tracks the layout lacks drop out.
        assert_eq!(of(&[4, 40]).covered, [Subject::Track(ew(4, 0))]);
    }

    #[test]
    fn the_difference_is_what_only_one_of_two_layouts_shows() {
        use crate::editing::{LayoutCommand, resolve_command};
        let fixture = straight_two_blocks();
        let mut before = fixture.layout.clone();
        home(&mut before, fixture.train, aligned(fixture.a));
        let after = |command: LayoutCommand| {
            let changes = resolve_command(&before, &command).unwrap();
            before.preview(&changes).unwrap()
        };
        let removed = |difference: &HandleDifference| -> Vec<Handle> {
            difference.removed.iter().map(|one| one.handle).collect()
        };
        assert_eq!(
            before.handle_difference(&before),
            HandleDifference::default()
        );

        // A track laid on from an open end is all that is added: the track
        // it connects to stays the one it was, and no open end counts.
        let laid = before.handle_difference(&after(LayoutCommand::AddTracks(vec![ew(10, 0)])));
        assert_eq!(laid.added, [Handle::Track(ew(10, 0))]);
        assert_eq!(removed(&laid), []);

        // A removed track takes its block, its marker and the train there;
        // the block's other endpoint marker stays on its track.
        let gone = before.handle_difference(&after(LayoutCommand::RemoveTracks(vec![ew(0, 0)])));
        assert_eq!(gone.added, []);
        assert_eq!(
            removed(&gone),
            [
                Handle::Block(fixture.a),
                Handle::Track(ew(0, 0)),
                Handle::Marker(ew(0, 0)),
                Handle::HomeRing(fixture.train),
            ]
        );

        // A train that moves is removed where it stood and added.
        let mut data = before.trains[&fixture.train].clone();
        data.home = Some(aligned(fixture.b));
        let moved = before.handle_difference(&after(LayoutCommand::SetTrain {
            train: fixture.train,
            data: Some(data),
        }));
        assert_eq!(moved.added, [Handle::HomeRing(fixture.train)]);
        assert_eq!(removed(&moved), [Handle::HomeRing(fixture.train)]);
        let stood = before.handles();
        let stood = stood
            .iter()
            .find(|one| one.handle == Handle::HomeRing(fixture.train));
        assert_eq!(moved.removed.first(), stood);
    }

    #[test]
    fn created_subjects_are_those_a_change_sets_from_nothing() {
        use crate::editing::{LayoutCommand, LayoutEditor};
        use crate::layout::block::BlockData;
        let mut editor = LayoutEditor::new(Layout::default());
        let tracks = vec![ew(0, 0), ew(1, 0), ew(2, 0)];
        let laid = editor
            .apply_command(LayoutCommand::AddTracks(tracks.clone()))
            .unwrap();
        assert_eq!(
            laid.created_subjects,
            tracks
                .iter()
                .map(|&t| Subject::Track(t))
                .collect::<Vec<_>>()
        );
        let section = editor
            .layout()
            .section_through_tracks(&tracks.iter().copied().collect())
            .unwrap();
        let added = editor
            .apply_command(LayoutCommand::AddBlock(BlockData {
                name: "a".to_string(),
                section,
                ..Default::default()
            }))
            .unwrap();
        let block = *editor.layout().blocks.keys().next().unwrap();
        assert!(added.created_subjects.contains(&Subject::Block(block)));
        assert!(added.created_subjects.contains(&Subject::Marker(ew(0, 0))));
        // Removing creates nothing, and undoing it brings the block back.
        let removed = editor
            .apply_command(LayoutCommand::RemoveBlock(block))
            .unwrap();
        assert_eq!(removed.created_subjects, []);
        let undone = editor.apply_command(LayoutCommand::Undo).unwrap();
        assert_eq!(undone.created_subjects, [Subject::Block(block)]);
    }
}
