//! What the user points at and selects: the elements the canvas shows of a
//! layout, their shapes, picking, and the selection context. Everything
//! here is derived from the layout, which holds no notion of an element. See
//! `docs/design/interaction.md`.

use std::collections::BTreeSet;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::geometry::{
    DEAD_END_LENGTH, Point, SlotID, connection_shape, cut, rail_along, rail_line, track_centre,
};
use crate::layout::switch::SwitchPositions;
use crate::layout::{Layout, LayoutChange};
use crate::primitives::{BlockDirection, BlockID, DirectedTrackID, Facing, LogicalBlockID};
use crate::primitives::{SwitchID, TrackConnectionID, TrackID, TrainID};

/// Something the canvas shows of the layout that the user can point at,
/// named by the layout ID of what it shows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Element {
    Block(BlockID),
    Track(TrackID),
    /// A connection between two tracks that are not adjacent.
    Portal(TrackConnectionID),
    Switch(SwitchID),
    /// A directed track with no connection at the end it heads toward.
    OpenEnd(DirectedTrackID),
    /// The marker on a track.
    Marker(TrackID),
    Train(TrainID),
}

impl Element {
    /// Where the element lies in element order, the bottom at zero. A switch
    /// and an open end never share a track end, so they share a place.
    pub fn order(&self) -> u8 {
        match self {
            Element::Block(_) => 0,
            Element::Track(_) => 1,
            Element::Portal(_) => 2,
            Element::Switch(_) | Element::OpenEnd(_) => 3,
            Element::Marker(_) => 4,
            Element::Train(_) => 5,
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
/// mark, and within the rail.
const SWITCH_HALF_WIDTH: f32 = 0.06;
/// How far from its slot toward its track's centre a switch lies whose
/// branch has no rail to lie along.
const SWITCH_INSET: f32 = 0.08;
/// How far to either side of its middle a switch's mark reaches along the
/// rail.
const SWITCH_REACH: f32 = 0.11;
const OPEN_END_RADIUS: f32 = 0.12;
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
pub enum Part {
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

impl Part {
    fn layer(&self) -> i32 {
        match self {
            Part::Band { layer, .. } | Part::Disc { layer, .. } => *layer,
        }
    }

    /// How far `point` is from the part, nothing inside it, and how far from
    /// the line or centre the part is built around.
    fn distances(&self, point: Vec2) -> (f32, f32) {
        let (core, reach) = match self {
            Part::Band {
                line, half_width, ..
            } => (distance_to_line(line, point), *half_width),
            Part::Disc { centre, radius, .. } => (Vec2::from(*centre).distance(point), *radius),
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

/// The area an element takes on the canvas, in layout coordinates: what is
/// drawn of it and what a pointer picks it by.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Shape {
    pub parts: Vec<Part>,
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

/// An element with its shape.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ElementShape {
    pub element: Element,
    pub shape: Shape,
}

/// The pick stack among `elements` for `point` on `layer`: every element
/// whose shape lies within `tolerance` of the point. Those whose shape holds
/// the point come first and those the tolerance alone reaches after them,
/// each group topmost in element order first. Elements at one place in the
/// order come nearest first.
pub fn pick(elements: &[ElementShape], point: Vec2, layer: i32, tolerance: f32) -> Vec<Element> {
    let mut hits: Vec<(bool, u8, f32, Element)> = elements
        .iter()
        .filter_map(|ElementShape { element, shape }| {
            let (outside, core) = shape.distances(point, layer)?;
            (outside <= tolerance).then_some((outside > 0.0, element.order(), core, *element))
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
pub enum Selection {
    Element(Element),
    Tracks(BTreeSet<TrackID>),
}

/// What a selection means in the layout.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct SelectionContext {
    /// The elements the selection covers: a selected element itself, or for
    /// a set of tracks those tracks, the markers and switches on them, and
    /// every block whose whole section lies in the set. Nothing the layout
    /// does not have.
    pub covered: Vec<Element>,
    /// The section a selected set of tracks forms, if it is one chain of
    /// connected tracks.
    pub section: Option<Vec<DirectedTrackID>>,
    /// The elements one relation away from a covered one.
    pub related: Vec<Element>,
}

/// The elements a list of changes created.
pub fn created(changes: &[LayoutChange]) -> Vec<Element> {
    let element = |change: &LayoutChange| match change {
        LayoutChange::AddTrack(track) => Some(Element::Track(*track)),
        LayoutChange::AddConnection(conn) if conn.is_portal() => Some(Element::Portal(*conn)),
        LayoutChange::SetSwitch(set) if set.from.is_none() => Some(Element::Switch(set.id)),
        LayoutChange::SetMarker(set) if set.from.is_none() => Some(Element::Marker(set.id)),
        LayoutChange::SetBlock(set) if set.from.is_none() => Some(Element::Block(set.id)),
        LayoutChange::SetTrain(set) if set.from.is_none() => Some(Element::Train(set.id)),
        _ => None,
    };
    changes.iter().filter_map(element).collect()
}

/// What one layout shows that another does not: the elements a preview
/// marks. A train that stands elsewhere is both removed, where it stood,
/// and added.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct ElementDifference {
    /// The elements only the later layout has.
    pub added: Vec<Element>,
    /// The elements only the earlier layout has, with the shapes they had
    /// there.
    pub removed: Vec<ElementShape>,
}

fn points(line: Vec<Vec2>) -> Vec<Point> {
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
    pub(crate) fn of(position: LogicalBlockID) -> Self {
        if (position.direction == BlockDirection::Aligned) == (position.facing == Facing::Forward) {
            PanelZone::Last
        } else {
            PanelZone::First
        }
    }

    /// The zone's place on a panel's centreline.
    pub(crate) fn on(self, line: &[Vec2]) -> Vec2 {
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

    fn is_open(&self, end: DirectedTrackID) -> bool {
        self.tracks.contains(&end.track) && self.connections_at(end).next().is_none()
    }

    /// The block whose section `track` lies in.
    fn block_of(&self, track: TrackID) -> Option<BlockID> {
        let holds = |data: &crate::layout::block::BlockData| {
            data.section.iter().any(|directed| directed.track == track)
        };
        self.blocks
            .iter()
            .find(|(_, data)| holds(data))
            .map(|(&id, _)| id)
    }

    /// Whether the layout has what `element` names.
    pub fn has_element(&self, element: Element) -> bool {
        match element {
            Element::Block(block) => self.blocks.contains_key(&block),
            Element::Track(track) => self.tracks.contains(&track),
            Element::Portal(conn) => conn.is_portal() && self.connections.contains(&conn),
            Element::Switch(switch) => self.switches.contains_key(&switch),
            Element::OpenEnd(end) => self.is_open(end),
            Element::Marker(track) => self.markers.contains_key(&track),
            Element::Train(train) => self.trains.contains_key(&train),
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
                parts.push(Part::Band {
                    layer,
                    line: points(cut(&rail, length(&rail) / 2.0)),
                    half_width: TRACK_HALF_WIDTH,
                });
            }
            if parts.len() == before {
                parts.push(Part::Band {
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
        let band = |layer: i32, line: Vec<Vec2>| Part::Band {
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

    /// A placed train's shape: its home ring in the panel of its home block,
    /// at the end its sensor stops at.
    fn train_shape(&self, train: TrainID) -> Option<Shape> {
        let home = self.trains.get(&train)?.home?;
        let layer = self.blocks.get(&home.block)?.section.first()?.track.cell.l;
        let centre = self.panel_place(home.block, PanelZone::of(home.forward()))?;
        Some(Shape {
            parts: vec![Part::Disc {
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
        Some(zone.on(&self.block_panel(block)?))
    }

    /// Every element of the layout with its shape, in element order from
    /// the bottom.
    pub fn elements(&self) -> Vec<ElementShape> {
        let disc = |layer: i32, centre: Vec2, radius: f32| Shape {
            parts: vec![Part::Disc {
                layer,
                centre: centre.into(),
                radius,
            }],
        };
        let mut elements: Vec<ElementShape> = Vec::new();
        let mut add =
            |element: Element, shape: Shape| elements.push(ElementShape { element, shape });
        for &block in self.blocks.keys() {
            add(Element::Block(block), self.block_shape(block));
        }
        for &track in &self.tracks {
            add(Element::Track(track), self.track_shape(track));
        }
        for conn in self.portals() {
            // One part at each of the two track ends, where their rail stops.
            let parts = [conn.track_a, conn.track_b].map(|end| Part::Disc {
                layer: end.track.cell.l,
                centre: stub_end(end).into(),
                radius: PORTAL_RADIUS,
            });
            let shape = Shape {
                parts: parts.into(),
            };
            add(Element::Portal(conn), shape);
        }
        for &switch in self.switches.keys() {
            add(
                Element::Switch(switch),
                self.switch_shape(switch, &SwitchPositions::new()),
            );
        }
        for &track in &self.tracks {
            for end in ends(track).into_iter().filter(|&end| self.is_open(end)) {
                add(
                    Element::OpenEnd(end),
                    disc(track.cell.l, stub_end(end), OPEN_END_RADIUS),
                );
            }
        }
        for &track in self.markers.keys() {
            let shape = disc(track.cell.l, track_centre(track), MARKER_RADIUS);
            add(Element::Marker(track), shape);
        }
        for &train in self.trains.keys() {
            if let Some(shape) = self.train_shape(train) {
                add(Element::Train(train), shape);
            }
        }
        elements
    }

    /// What `after` shows that this layout does not, and what this layout
    /// shows that `after` does not. Elements are told apart by what names
    /// them, which for all but a train is where they sit; a train counts as
    /// another where its shape differs. Open ends are left out: one comes
    /// and goes with the tracks around it and is no part of the layout.
    pub fn element_difference(&self, after: &Layout) -> ElementDifference {
        let listed = |layout: &Layout| -> Vec<ElementShape> {
            let mut elements = layout.elements();
            elements.retain(|shape| !matches!(shape.element, Element::OpenEnd(_)));
            elements
        };
        let (before, after) = (listed(self), listed(after));
        let missing_from = |others: &[ElementShape], one: &ElementShape| {
            !others.iter().any(|other| match one.element {
                Element::Train(_) => other == one,
                _ => other.element == one.element,
            })
        };
        ElementDifference {
            added: after
                .iter()
                .filter(|one| missing_from(&before, one))
                .map(|one| one.element)
                .collect(),
            removed: before
                .into_iter()
                .filter(|one| missing_from(&after, one))
                .collect(),
        }
    }

    /// A switch's shape with the switches set as `positions` has them: a
    /// band about its mark, a short line along the rail of the branch it is
    /// set to, about the middle of that rail. The mark follows that branch,
    /// so it points the way the switch is set, and lies clear of what a
    /// renderer spreads evenly along the branch to either side of its
    /// middle.
    pub(crate) fn switch_shape(&self, switch: SwitchID, positions: &SwitchPositions) -> Shape {
        let (slot, centre) = (end_position(switch.0), track_centre(switch.0.track));
        let layer = switch.0.track.cell.l;
        let position = Layout::switch_position(switch, &self.branches(switch), positions);
        let line = match position.and_then(|branch| Some((branch, connection_shape(branch)?))) {
            Some((branch, shape)) => {
                // The rail of the branch from the switch's track on, cut to
                // the mark at both ends.
                let mut rail = rail_line(&shape);
                if branch.track_a != switch.0 {
                    rail.reverse();
                }
                let length: f32 = rail.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
                let mut mark = cut(&rail, length / 2.0 + SWITCH_REACH);
                mark.reverse();
                let mut mark = cut(&mark, 2.0 * SWITCH_REACH);
                mark.reverse();
                mark
            }
            // A switch whose branch has no rail, a portal: a dot at its place.
            None => vec![slot + SWITCH_INSET * (centre - slot).normalize_or_zero()],
        };
        Shape {
            parts: vec![Part::Band {
                layer,
                line: line.into_iter().map(Point::from).collect(),
                half_width: SWITCH_HALF_WIDTH,
            }],
        }
    }

    /// The pick stack for `point` on `layer`: see [`pick`].
    pub fn pick(&self, point: Vec2, layer: i32, tolerance: f32) -> Vec<Element> {
        pick(&self.elements(), point, layer, tolerance)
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
    pub fn section_of(&self, tracks: &BTreeSet<TrackID>) -> Option<Vec<DirectedTrackID>> {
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

    /// The elements one relation away from `element`. The relations run
    /// both ways.
    fn relations(&self, element: Element) -> Vec<Element> {
        let mut related = Vec::new();
        match element {
            Element::Track(track) => {
                related.extend(
                    self.markers
                        .contains_key(&track)
                        .then_some(Element::Marker(track)),
                );
                for end in ends(track) {
                    if self.switches.contains_key(&SwitchID(end)) {
                        related.push(Element::Switch(SwitchID(end)));
                    }
                    if self.is_open(end) {
                        related.push(Element::OpenEnd(end));
                    }
                    // The portals at this end, and the switches a branch
                    // leads here from.
                    for conn in self.connections_at(end) {
                        if conn.is_portal() {
                            related.push(Element::Portal(conn));
                        }
                        let far = if conn.track_a == end {
                            conn.track_b
                        } else {
                            conn.track_a
                        };
                        if self.switches.contains_key(&SwitchID(far)) {
                            related.push(Element::Switch(SwitchID(far)));
                        }
                    }
                }
                related.extend(self.block_of(track).map(Element::Block));
            }
            Element::Portal(conn) => {
                related.push(Element::Track(conn.track_a.track));
                related.push(Element::Track(conn.track_b.track));
            }
            Element::Marker(track) => {
                related.push(Element::Track(track));
                let ends_on = |id: &&BlockID| id.track_a == track || id.track_b == track;
                related.extend(
                    self.blocks
                        .keys()
                        .find(ends_on)
                        .map(|&id| Element::Block(id)),
                );
            }
            Element::Switch(switch) => {
                related.push(Element::Track(switch.0.track));
                for conn in self.connections_at(switch.0) {
                    let far = if conn.track_a == switch.0 {
                        conn.track_b
                    } else {
                        conn.track_a
                    };
                    related.push(Element::Track(far.track));
                }
            }
            Element::OpenEnd(end) => related.push(Element::Track(end.track)),
            Element::Block(block) => {
                if let Some(data) = self.blocks.get(&block) {
                    related.extend(
                        data.section
                            .iter()
                            .map(|directed| Element::Track(directed.track)),
                    );
                }
                for track in [block.track_a, block.track_b] {
                    if self.markers.contains_key(&track) {
                        related.push(Element::Marker(track));
                    }
                }
                related.extend(self.home_of(block).map(Element::Train));
            }
            Element::Train(train) => {
                let home = self.trains.get(&train).and_then(|data| data.home);
                related.extend(home.map(|home| Element::Block(home.block)));
            }
        }
        related
    }

    /// What `selection` means in this layout.
    pub fn selection_context(&self, selection: &Selection) -> SelectionContext {
        let mut covered: BTreeSet<Element> = BTreeSet::new();
        let mut section = None;
        match selection {
            Selection::Element(element) => {
                covered.extend(self.has_element(*element).then_some(*element));
            }
            Selection::Tracks(tracks) => {
                let tracks: BTreeSet<TrackID> =
                    tracks.intersection(&self.tracks).copied().collect();
                for &track in &tracks {
                    covered.insert(Element::Track(track));
                    covered.extend(
                        self.markers
                            .contains_key(&track)
                            .then_some(Element::Marker(track)),
                    );
                    for end in ends(track) {
                        if self.switches.contains_key(&SwitchID(end)) {
                            covered.insert(Element::Switch(SwitchID(end)));
                        }
                    }
                }
                for (&block, data) in &self.blocks {
                    if data
                        .section
                        .iter()
                        .all(|directed| tracks.contains(&directed.track))
                    {
                        covered.insert(Element::Block(block));
                    }
                }
                section = self.section_of(&tracks);
            }
        }
        let related: BTreeSet<Element> = covered
            .iter()
            .flat_map(|&element| self.relations(element))
            .filter(|element| !covered.contains(element))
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
    use super::*;
    use crate::primitives::{Cardinal, Orientation};
    use crate::testing::{
        against, aligned, ew, home, ns, oval_with_siding, straight_two_blocks, toward, track,
    };

    #[test]
    fn a_pick_gives_what_lies_under_the_point_topmost_first() {
        // Block `a` is tracks 0..=2 with a marker on each endpoint track.
        let fixture = straight_two_blocks();
        let layout = &fixture.layout;
        let at = |x: f32, y: f32| layout.pick(Vec2::new(x, y), 0, 0.0);
        assert_eq!(at(4.0, 0.0), [Element::Track(ew(4, 0))]);
        assert_eq!(
            at(1.0, 0.0),
            [Element::Track(ew(1, 0)), Element::Block(fixture.a)]
        );
        assert_eq!(
            at(0.0, 0.0),
            [
                Element::Marker(ew(0, 0)),
                Element::Track(ew(0, 0)),
                Element::Block(fixture.a)
            ]
        );
        // Beside the rail the block's band still lies, the track's does not.
        assert_eq!(at(1.0, 0.2), [Element::Block(fixture.a)]);
        assert_eq!(at(1.0, 0.6), []);
        // Where two tracks meet both hold the point, the nearer one first.
        assert_eq!(
            at(4.45, 0.0),
            [Element::Track(ew(4, 0)), Element::Track(ew(5, 0))]
        );
        // Another layer has nothing.
        assert_eq!(layout.pick(Vec2::new(1.0, 0.0), 1, 0.5), []);
    }

    #[test]
    fn what_holds_the_point_comes_before_what_the_tolerance_reaches() {
        let fixture = straight_two_blocks();
        let layout = &fixture.layout;
        // On the track just beside its marker: the marker lies higher in
        // element order, and is only near.
        assert_eq!(
            layout.pick(Vec2::new(0.2, 0.0), 0, 0.1),
            [
                Element::Track(ew(0, 0)),
                Element::Block(fixture.a),
                Element::Marker(ew(0, 0)),
            ]
        );
        // Off the rail both are near misses, and the marker comes first.
        let near = layout.pick(Vec2::new(0.0, 0.35), 0, 0.3);
        assert_eq!(
            near,
            [
                Element::Marker(ew(0, 0)),
                Element::Track(ew(0, 0)),
                Element::Block(fixture.a)
            ]
        );
        // With no tolerance a miss is a miss.
        assert_eq!(layout.pick(Vec2::new(0.0, 0.35), 0, 0.0), []);
    }

    #[test]
    fn open_ends_switches_and_trains_can_be_pointed_at() {
        let fixture = straight_two_blocks();
        let west = toward(ew(0, 0), Cardinal::W);
        let stack = fixture.layout.pick(Vec2::new(-0.25, 0.0), 0, 0.0);
        assert_eq!(stack[0], Element::OpenEnd(west));
        assert!(stack.contains(&Element::Track(ew(0, 0))));
        // A connected end is no open end.
        let elements = fixture.layout.elements();
        let open: Vec<Element> = elements
            .iter()
            .map(|shape| shape.element)
            .filter(|element| matches!(element, Element::OpenEnd(_)))
            .collect();
        assert_eq!(
            open,
            [
                Element::OpenEnd(west),
                Element::OpenEnd(toward(ew(9, 0), Cardinal::E))
            ]
        );

        // The stem of the siding's switch heads east into two branches.
        let siding = oval_with_siding();
        let stem = toward(track(0, 0, Orientation::NE), Cardinal::E);
        assert!(siding.layout.switches.contains_key(&SwitchID(stem)));
        // It is pointed at on its mark, which lies along the rail of the
        // branch it is set to: here a bend that cuts the corner at the slot.
        let shape = siding
            .layout
            .switch_shape(SwitchID(stem), &SwitchPositions::new());
        let [Part::Band { line, .. }] = &shape.parts[..] else {
            panic!("one band: {shape:?}");
        };
        let stack = siding.layout.pick(Vec2::from(line[line.len() / 2]), 0, 0.0);
        assert_eq!(stack[0], Element::Switch(SwitchID(stem)));

        // A train's ring lies in the panel of its home block, at the end its
        // sensor stops at, and nowhere before the train has a home.
        let mut layout = fixture.layout.clone();
        let train = Element::Train(fixture.train);
        assert!(!layout.elements().iter().any(|shape| shape.element == train));
        home(&mut layout, fixture.train, aligned(fixture.a));
        let elements = layout.elements();
        let shape = &elements
            .iter()
            .find(|shape| shape.element == train)
            .unwrap()
            .shape;
        let [Part::Disc { centre, .. }] = &shape.parts[..] else {
            panic!("a train's shape is one disc");
        };
        // Block a is tracks 0 to 2 heading east: its panel is above it, from
        // 0.55 to 1.45, and a train travelling with it stops at the east end.
        assert!((Vec2::from(*centre) - Vec2::new(1.45, PANEL_BESIDE)).length() < 1e-4);
        assert_eq!(layout.pick(Vec2::from(*centre), 0, 0.0), [train]);
        home(&mut layout, fixture.train, against(fixture.a));
        let west = layout.train_shape(fixture.train).unwrap();
        let [Part::Disc { centre, .. }] = &west.parts[..] else {
            panic!("a train's shape is one disc");
        };
        assert!((Vec2::from(*centre) - Vec2::new(0.55, PANEL_BESIDE)).length() < 1e-4);
        let elements = layout.elements();
        // Elements come in element order from the bottom.
        let order: Vec<u8> = elements.iter().map(|shape| shape.element.order()).collect();
        assert!(order.is_sorted());
    }

    #[test]
    fn a_set_of_tracks_that_forms_one_chain_is_a_section() {
        let fixture = straight_two_blocks();
        let layout = &fixture.layout;
        let set = |xs: &[i32]| xs.iter().map(|&x| ew(x, 0)).collect::<BTreeSet<_>>();
        let east: Vec<_> = (3..=6).map(|x| toward(ew(x, 0), Cardinal::E)).collect();
        assert_eq!(layout.section_of(&set(&[5, 3, 6, 4])), Some(east));
        assert_eq!(layout.section_of(&set(&[4])).map(|s| s.len()), Some(1));
        // Two chains, an unknown track, and nothing at all are no section.
        assert_eq!(layout.section_of(&set(&[3, 4, 6])), None);
        assert_eq!(layout.section_of(&set(&[3, 40])), None);
        assert_eq!(layout.section_of(&set(&[])), None);

        let siding = oval_with_siding().layout;
        // A whole ring has no ends.
        let ring = crate::testing::oval().layout;
        assert_eq!(ring.section_of(&ring.tracks), None);
        // Both branches of a switch are more than one way on.
        let stem = track(0, 0, Orientation::NE);
        let forked = BTreeSet::from([stem, ew(1, 0), track(1, 0, Orientation::NW)]);
        assert_eq!(siding.section_of(&forked), None);
        // One branch alone is a chain, whatever a block makes of the switch.
        let through = BTreeSet::from([stem, ew(1, 0), ew(2, 0)]);
        assert_eq!(siding.section_of(&through).map(|s| s.len()), Some(3));
        // What comes back is what a block's section is checked as.
        let bottom: BTreeSet<TrackID> = (2..=5).map(|x| ew(x, 0)).collect();
        let section = siding.section_of(&bottom).unwrap();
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
    fn the_context_of_an_element_is_itself_and_what_it_is_related_to() {
        let fixture = straight_two_blocks();
        let mut layout = fixture.layout.clone();
        home(&mut layout, fixture.train, aligned(fixture.a));
        let of = |element: Element| layout.selection_context(&Selection::Element(element));

        let block = of(Element::Block(fixture.a));
        assert_eq!(block.covered, [Element::Block(fixture.a)]);
        assert_eq!(block.section, None);
        assert_eq!(
            block.related,
            [
                Element::Track(ew(0, 0)),
                Element::Track(ew(1, 0)),
                Element::Track(ew(2, 0)),
                Element::Marker(ew(0, 0)),
                Element::Marker(ew(2, 0)),
                Element::Train(fixture.train),
            ]
        );
        assert_eq!(
            of(Element::Train(fixture.train)).related,
            [Element::Block(fixture.a)]
        );
        let west = Element::OpenEnd(toward(ew(0, 0), Cardinal::W));
        assert_eq!(
            of(Element::Track(ew(0, 0))).related,
            [Element::Block(fixture.a), west, Element::Marker(ew(0, 0))]
        );
        assert_eq!(of(west).related, [Element::Track(ew(0, 0))]);
        assert_eq!(
            of(Element::Marker(ew(0, 0))).related,
            [Element::Block(fixture.a), Element::Track(ew(0, 0))]
        );
        // The relations run both ways.
        for shape in layout.elements() {
            for related in layout.relations(shape.element) {
                assert!(
                    layout.relations(related).contains(&shape.element),
                    "{related:?} is not related back to {:?}",
                    shape.element
                );
            }
        }
        // What the layout lacks covers nothing.
        assert_eq!(of(Element::Track(ns(40, 0))), SelectionContext::default());
    }

    #[test]
    fn a_switch_is_related_to_its_track_and_where_its_branches_lead() {
        let layout = oval_with_siding().layout;
        let stem = track(0, 0, Orientation::NE);
        let switch = Element::Switch(SwitchID(toward(stem, Cardinal::E)));
        let context = layout.selection_context(&Selection::Element(switch));
        assert_eq!(
            context.related,
            [
                Element::Track(stem),
                Element::Track(ew(1, 0)),
                Element::Track(track(1, 0, Orientation::NW)),
            ]
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
        );
        for shape in layout.elements() {
            for related in layout.relations(shape.element) {
                assert!(layout.relations(related).contains(&shape.element));
            }
        }
    }

    #[test]
    fn a_portal_is_an_element_at_both_track_ends_it_joins() {
        use crate::editing::{Editor, LayoutCommand};
        let mut editor = Editor::new(Layout::default());
        for tracks in [vec![ew(0, 0), ew(1, 0)], vec![ew(5, 3)]] {
            editor.command(LayoutCommand::AddTracks(tracks)).unwrap();
        }
        let (near, far) = (toward(ew(1, 0), Cardinal::E), toward(ew(5, 3), Cardinal::W));
        let conn = TrackConnectionID::new(near, far);
        let added = editor.command(LayoutCommand::AddConnection(conn)).unwrap();
        let portal = Element::Portal(conn);
        assert_eq!(added.created, [portal]);
        let layout = editor.layout();

        // It lies where the rail of each end stops, above the track there,
        // and the two ends are open no longer.
        let at = |x: f32, y: f32| layout.pick(Vec2::new(x, y), 0, 0.0);
        assert_eq!(at(1.25, 0.0), [portal, Element::Track(ew(1, 0))]);
        assert_eq!(at(4.75, 3.0), [portal, Element::Track(ew(5, 3))]);
        assert!(!layout.has_element(Element::OpenEnd(near)));
        assert!(!layout.has_element(Element::OpenEnd(far)));
        // A continuous connection is no portal.
        let joined = ew(0, 0).get_connection_to(ew(1, 0)).unwrap();
        assert!(!layout.has_element(Element::Portal(joined)));

        let context = layout.selection_context(&Selection::Element(portal));
        assert_eq!(
            context.related,
            [Element::Track(ew(1, 0)), Element::Track(ew(5, 3))]
        );
        for shape in layout.elements() {
            for related in layout.relations(shape.element) {
                assert!(layout.relations(related).contains(&shape.element));
            }
        }
        let order: Vec<u8> = layout
            .elements()
            .iter()
            .map(|s| s.element.order())
            .collect();
        assert!(order.is_sorted());

        // Removing it takes the element away and opens both ends again.
        let before = layout.clone();
        editor
            .command(LayoutCommand::RemoveConnection(conn))
            .unwrap();
        let difference = before.element_difference(editor.layout());
        assert_eq!(difference.added, []);
        assert_eq!(difference.removed.len(), 1);
        assert_eq!(difference.removed[0].element, portal);
        assert!(editor.layout().has_element(Element::OpenEnd(near)));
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
                Element::Block(fixture.a),
                Element::Track(ew(0, 0)),
                Element::Track(ew(1, 0)),
                Element::Track(ew(2, 0)),
                Element::Track(ew(3, 0)),
                Element::Marker(ew(0, 0)),
                Element::Marker(ew(2, 0)),
            ]
        );
        assert_eq!(context.section.map(|section| section.len()), Some(4));
        assert_eq!(
            context.related,
            [Element::OpenEnd(toward(ew(0, 0), Cardinal::W))]
        );
        // Part of a block covers its tracks and is related to the block.
        let context = of(&[1, 2]);
        assert!(!context.covered.contains(&Element::Block(fixture.a)));
        assert_eq!(context.related, [Element::Block(fixture.a)]);
        // Tracks the layout lacks drop out.
        assert_eq!(of(&[4, 40]).covered, [Element::Track(ew(4, 0))]);
    }

    #[test]
    fn the_difference_is_what_only_one_of_two_layouts_shows() {
        use crate::editing::{LayoutCommand, resolve};
        let fixture = straight_two_blocks();
        let mut before = fixture.layout.clone();
        home(&mut before, fixture.train, aligned(fixture.a));
        let after = |command: LayoutCommand| {
            let changes = resolve(&before, &command).unwrap();
            before.preview(&changes).unwrap()
        };
        let removed = |difference: &ElementDifference| -> Vec<Element> {
            difference.removed.iter().map(|one| one.element).collect()
        };
        assert_eq!(
            before.element_difference(&before),
            ElementDifference::default()
        );

        // A track laid on from an open end is all that is added: the track
        // it connects to stays the one it was, and no open end counts.
        let laid = before.element_difference(&after(LayoutCommand::AddTracks(vec![ew(10, 0)])));
        assert_eq!(laid.added, [Element::Track(ew(10, 0))]);
        assert_eq!(removed(&laid), []);

        // A removed track takes its block, its marker and the train there;
        // the block's other endpoint marker stays on its track.
        let gone = before.element_difference(&after(LayoutCommand::RemoveTracks(vec![ew(0, 0)])));
        assert_eq!(gone.added, []);
        assert_eq!(
            removed(&gone),
            [
                Element::Block(fixture.a),
                Element::Track(ew(0, 0)),
                Element::Marker(ew(0, 0)),
                Element::Train(fixture.train),
            ]
        );

        // A train that moves is removed where it stood and added.
        let mut data = before.trains[&fixture.train].clone();
        data.home = Some(aligned(fixture.b));
        let moved = before.element_difference(&after(LayoutCommand::SetTrain {
            train: fixture.train,
            data: Some(data),
        }));
        assert_eq!(moved.added, [Element::Train(fixture.train)]);
        assert_eq!(removed(&moved), [Element::Train(fixture.train)]);
        let stood = before.elements();
        let stood = stood
            .iter()
            .find(|one| one.element == Element::Train(fixture.train));
        assert_eq!(moved.removed.first(), stood);
    }

    #[test]
    fn created_elements_are_those_a_change_sets_from_nothing() {
        use crate::editing::{Editor, LayoutCommand};
        use crate::layout::block::BlockData;
        let mut editor = Editor::new(Layout::default());
        let tracks = vec![ew(0, 0), ew(1, 0), ew(2, 0)];
        let laid = editor
            .command(LayoutCommand::AddTracks(tracks.clone()))
            .unwrap();
        assert_eq!(
            laid.created,
            tracks
                .iter()
                .map(|&t| Element::Track(t))
                .collect::<Vec<_>>()
        );
        let section = editor
            .layout()
            .section_of(&tracks.iter().copied().collect())
            .unwrap();
        let added = editor
            .command(LayoutCommand::AddBlock(BlockData {
                name: None,
                section,
                aligned: Default::default(),
                against: Default::default(),
            }))
            .unwrap();
        let block = *editor.layout().blocks.keys().next().unwrap();
        assert!(added.created.contains(&Element::Block(block)));
        assert!(added.created.contains(&Element::Marker(ew(0, 0))));
        // Removing creates nothing, and undoing it brings the block back.
        let removed = editor.command(LayoutCommand::RemoveBlock(block)).unwrap();
        assert_eq!(removed.created, []);
        let undone = editor.command(LayoutCommand::Undo).unwrap();
        assert_eq!(undone.created, [Element::Block(block)]);
    }
}
