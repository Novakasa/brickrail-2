//! Which tracks foul each other: where two rails meet without a connection
//! joining them. See "Fouling" in `docs/design/layout.md`.

use std::collections::{BTreeMap, BTreeSet};

use super::Layout;
use crate::primitives::{Orientation, TrackID};

const ORIENTATIONS: [Orientation; 6] = [
    Orientation::NS,
    Orientation::NE,
    Orientation::NW,
    Orientation::SE,
    Orientation::SW,
    Orientation::EW,
];

/// The fouling relation of a layout: for each track, the tracks it fouls.
/// Symmetric, and a track never fouls itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fouling(BTreeMap<TrackID, BTreeSet<TrackID>>);

impl Fouling {
    /// Two tracks foul each other when they touch one slot and no
    /// connection joins them there, or when they are the two straights of
    /// one cell.
    pub fn build(layout: &Layout) -> Self {
        let mut fouling = Fouling::default();
        for &track in &layout.tracks {
            let (first, second) = track.orientation.get_cardinals();
            for side in [first, second] {
                // The slot on `side` is touched from this cell and from the
                // neighbour beyond it.
                let touching = [
                    (track.cell, side),
                    (track.cell.get_neighbor(side), side.opposite()),
                ];
                for (cell, facing) in touching {
                    for orientation in ORIENTATIONS {
                        let other = TrackID::new(cell, orientation);
                        if other == track
                            || orientation.get_direction_to(facing).is_none()
                            || !layout.tracks.contains(&other)
                        {
                            continue;
                        }
                        let joined = track
                            .get_connection_to(other)
                            .is_some_and(|connection| layout.connections.contains(&connection));
                        if !joined {
                            fouling.insert_pair(track, other);
                        }
                    }
                }
            }
            let crossing = match track.orientation {
                Orientation::NS => Some(Orientation::EW),
                Orientation::EW => Some(Orientation::NS),
                _ => None,
            };
            if let Some(orientation) = crossing {
                let other = TrackID::new(track.cell, orientation);
                if layout.tracks.contains(&other) {
                    fouling.insert_pair(track, other);
                }
            }
        }
        fouling
    }

    fn insert_pair(&mut self, a: TrackID, b: TrackID) {
        self.0.entry(a).or_default().insert(b);
        self.0.entry(b).or_default().insert(a);
    }

    /// The tracks `track` fouls.
    pub fn tracks_fouled_by(&self, track: TrackID) -> impl Iterator<Item = TrackID> + '_ {
        self.0.get(&track).into_iter().flatten().copied()
    }

    /// The tracks any of `tracks` fouls.
    pub fn tracks_fouled_by_any<'a>(
        &self,
        tracks: impl IntoIterator<Item = &'a TrackID>,
    ) -> BTreeSet<TrackID> {
        tracks
            .into_iter()
            .flat_map(|&track| self.tracks_fouled_by(track))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{add_chain, ew, ns, track};

    fn fouled(layout: &Layout, of: TrackID) -> Vec<TrackID> {
        Fouling::build(layout).tracks_fouled_by(of).collect()
    }

    #[test]
    fn connected_tracks_do_not_foul() {
        let mut layout = Layout::default();
        add_chain(&mut layout, &[ew(0, 0), ew(1, 0), ew(2, 0)]);
        assert_eq!(Fouling::build(&layout), Fouling::default());
    }

    #[test]
    fn the_two_straights_of_a_cell_foul() {
        let mut layout = Layout::default();
        add_chain(&mut layout, &[ew(0, 1), ew(1, 1), ew(2, 1)]);
        add_chain(&mut layout, &[ns(1, 0), ns(1, 1), ns(1, 2)]);
        assert_eq!(fouled(&layout, ew(1, 1)), [ns(1, 1)]);
        assert_eq!(fouled(&layout, ns(1, 1)), [ew(1, 1)]);
        assert_eq!(fouled(&layout, ew(0, 1)), []);
    }

    #[test]
    fn diagonals_that_cross_at_a_slot_foul() {
        // Two diagonal runs through the slot between (0,0) and (1,0).
        let mut layout = Layout::default();
        let (a1, a2) = (track(0, 0, Orientation::SE), track(1, 0, Orientation::NW));
        let (b1, b2) = (track(0, 0, Orientation::NE), track(1, 0, Orientation::SW));
        add_chain(&mut layout, &[a1, a2]);
        add_chain(&mut layout, &[b1, b2]);
        assert_eq!(fouled(&layout, a1), [b1, b2]);
        assert_eq!(fouled(&layout, a2), [b1, b2]);
    }

    #[test]
    fn the_branch_tracks_of_a_switch_foul_each_other_and_not_its_track() {
        let mut layout = Layout::default();
        let (stem, straight, diverging) = (ew(0, 0), ew(1, 0), track(1, 0, Orientation::NW));
        add_chain(&mut layout, &[stem, straight]);
        add_chain(&mut layout, &[stem, diverging]);
        assert_eq!(fouled(&layout, straight), [diverging]);
        assert_eq!(fouled(&layout, diverging), [straight]);
        assert_eq!(fouled(&layout, stem), []);
    }

    #[test]
    fn facing_tracks_without_a_connection_foul() {
        let mut layout = Layout::default();
        layout.add_track(ew(0, 0));
        layout.add_track(ew(1, 0));
        assert_eq!(fouled(&layout, ew(0, 0)), [ew(1, 0)]);
    }
}
