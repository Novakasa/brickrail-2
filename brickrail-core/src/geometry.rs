//! Geometry queries for a renderer and an editor: where tracks and
//! connections lie, which slot or track is nearest a point. Positions are in
//! cell units with cell centres on integer coordinates and north as +y. See
//! the "Grid", "Tracks" and "Connections" sections of `docs/design/layout.md`.

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::layout::Layout;
use crate::primitives::{Cardinal, CellID, Orientation, TrackConnectionID, TrackID};

pub type Point = [f32; 2];

/// How much of each chord the arc of a bending connection takes on either
/// side of the corner: a diagonal's half-chord.
const ARC_TANGENT: f32 = core::f32::consts::SQRT_2 / 4.0;

/// A slot: the middle of the side a cell shares with a neighbour. Normalized
/// to the north or east side of its cell, so one slot has one identity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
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
    // Cell sides lie on the half-integers of each axis.
    let borders = |a: f32, b: f32| {
        let (low, high) = (a.min(b), a.max(b));
        let first = (low - 0.5).floor() as i32 + 1;
        (first..)
            .map(|k| (k, k as f32 + 0.5))
            .take_while(move |&(_, border)| border < high)
            .filter(move |&(_, border)| border > low)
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

/// A track's centre: the midpoint of its chord.
pub fn track_centre(track: TrackID) -> Vec2 {
    let (a, b) = track.slot_positions();
    (a + b) / 2.0
}

/// The rail of a continuous connection, from one track's centre to the
/// other's: a line from `from` toward `corner`, a circular arc of `radius`
/// tangent to both lines, and a line on to `to`. A radius of zero is a
/// straight line through the corner.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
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
pub struct TrackView {
    pub id: TrackID,
    pub centre: Point,
    /// The two ends of the chord.
    pub ends: [Point; 2],
}

/// A connection as a renderer draws it; a portal has no shape.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct ConnectionView {
    pub id: TrackConnectionID,
    pub shape: Option<ConnectionShape>,
}

/// The layout as a renderer draws it.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct LayoutView {
    pub tracks: Vec<TrackView>,
    pub connections: Vec<ConnectionView>,
}

impl Layout {
    pub fn view(&self) -> LayoutView {
        LayoutView {
            tracks: self
                .tracks
                .iter()
                .map(|&id| {
                    let (a, b) = id.slot_positions();
                    TrackView {
                        id,
                        centre: track_centre(id).into(),
                        ends: [a.into(), b.into()],
                    }
                })
                .collect(),
            connections: self
                .connections
                .iter()
                .map(|&id| ConnectionView {
                    id,
                    shape: connection_shape(id),
                })
                .collect(),
        }
    }

    /// The track on `layer` whose centre is nearest `point`, within
    /// `max_distance`.
    pub fn nearest_track(&self, point: Vec2, layer: i32, max_distance: f32) -> Option<TrackID> {
        self.tracks
            .iter()
            .filter(|track| track.cell.l == layer)
            .map(|&track| (track, track_centre(track).distance(point)))
            .filter(|&(_, distance)| distance <= max_distance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(track, _)| track)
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
    fn a_portal_has_no_shape() {
        use crate::testing::toward;
        let portal =
            TrackConnectionID::new(toward(ew(0, 0), Cardinal::E), toward(ew(5, 5), Cardinal::W));
        assert_eq!(connection_shape(portal), None);
    }

    #[test]
    fn the_nearest_track_is_picked_within_reach() {
        let mut layout = Layout::default();
        layout.add_track(ew(0, 0));
        layout.add_track(ns(3, 0));
        assert_eq!(
            layout.nearest_track(Vec2::new(0.2, 0.1), 0, 0.5),
            Some(ew(0, 0))
        );
        assert_eq!(layout.nearest_track(Vec2::new(1.5, 0.0), 0, 0.5), None);
        assert_eq!(layout.nearest_track(Vec2::new(0.2, 0.1), 1, 0.5), None);
    }
}
