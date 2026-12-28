//! The link of a train being moved: from where it sets out to where the
//! pointer has it, or to where it comes to stand on the candidate under the
//! pointer.

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::geometry::{Point, track_centre};
use crate::interaction::Handle;
use crate::interaction::request::{End, TrainHandle, end_of, put_at};
use crate::interaction::world::ClientWorld;
use crate::layout::Layout;
use crate::primitives::{BlockDirection, BlockID, Facing, TrainID};

/// A train's symbol as it would lie in the panel of the block it is dragged
/// to: a line from the sensor toward the train's rear. The sensor shows over
/// a marker, which says the way round the train arrives, and not over a
/// block, which leaves that open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Stands {
    pub line: Vec<Point>,
    pub sensor: bool,
}

/// From where a moved train sets out to where the pointer has it, or to
/// where it comes to stand on the candidate under the pointer. `out` and
/// `in` are the ways the train's front points at the two, unit vectors,
/// where they are known.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CarryLink {
    pub train: TrainID,
    pub from: Point,
    pub out: Option<Point>,
    pub to: Point,
    #[serde(rename = "in")]
    pub into: Option<Point>,
    pub stands: Option<Stands>,
}

/// A place on the rail and the way a train's front points there, a unit
/// vector: from the train toward its sensor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Heading {
    pub(super) position: Vec2,
    pub(super) way: Vec2,
}

/// An end of a block as a train stands with its sensor there: the endpoint
/// marker the sensor stops on and the way the train's front points, out of
/// the block.
fn block_end(layout: &Layout, block: BlockID, end: End) -> Option<Heading> {
    let section = &layout.blocks.get(&block)?.section;
    let (last, before) = match (end, &section[..]) {
        (End::A, [first, second, ..]) => (first.track, second.track),
        (End::B, [.., second, last]) => (last.track, second.track),
        _ => return None,
    };
    // Along the track's chord, away from the track before it.
    let (a, b) = last.slot_positions();
    let centre = track_centre(last);
    let out = (b - a).dot(centre - track_centre(before)).signum();
    Some(Heading {
        position: centre,
        way: out * (b - a).normalize(),
    })
}

/// The middle of a block, along its tracks.
fn block_middle(layout: &Layout, block: BlockID) -> Option<Vec2> {
    let section = &layout.blocks.get(&block)?.section;
    let last = section.len().checked_sub(1)?;
    let centre = |at: usize| track_centre(section[at].track);
    Some((centre(last / 2) + centre(last.div_ceil(2))) / 2.0)
}

/// Where a train moved onto a candidate comes to stand. A marker is the
/// endpoint marker its sensor stops past, facing out of the block. A block,
/// which a train is sent to either way round, is its middle, with no way
/// for the front to point.
fn arrives(layout: &Layout, over: Handle) -> Option<(Vec2, Option<Vec2>)> {
    match over {
        Handle::Marker(marker) => {
            let (block, end) = end_of(layout, marker)?;
            let heading = block_end(layout, block, end)?;
            Some((heading.position, Some(heading.way)))
        }
        Handle::Block(block) => Some((block_middle(layout, block)?, None)),
        _ => None,
    }
}

/// A train's symbol as it would lie in the panel of the block it is moved
/// to, where the train is moved and not its home.
fn stands_in(layout: &Layout, over: Handle, by: TrainHandle) -> Option<Stands> {
    if by == TrainHandle::HomeRing {
        return None;
    }
    let line = |block: BlockID| -> Option<Vec<Point>> {
        let symbol = layout.block_symbol(block)?;
        Some(symbol.into_iter().map(Point::from).collect())
    };
    if let Handle::Block(block) = over {
        return Some(Stands {
            line: line(block)?,
            sensor: false,
        });
    }
    let at = put_at(layout, over)?;
    let mut line = line(at.block)?;
    // The sensor is toward the last track of the section travelling with it
    // facing forward, and toward the first travelling against it: the line
    // runs from the first.
    if (at.direction == BlockDirection::Aligned) == (at.facing == Facing::Forward) {
        line.reverse();
    }
    Some(Stands { line, sensor: true })
}

/// Where a moved train sets out from: the end of its home block it stands
/// at where its home is moved, and otherwise the marker its sensor passed
/// last; and the way its front points there.
pub(super) fn sets_out(world: &ClientWorld, train: TrainID, by: TrainHandle) -> Option<Heading> {
    let layout = world.layout;
    if by == TrainHandle::HomeRing {
        let home = layout.trains.get(&train)?.home?;
        let end = match home.direction {
            BlockDirection::Aligned => End::B,
            BlockDirection::Against => End::A,
        };
        return block_end(layout, home.block, end);
    }
    let trains = layout.control_view(world.control_state).trains;
    let placed = trains.into_iter().find(|one| one.id == train)?;
    let (passed, sensor) = (Vec2::from(placed.passed?), Vec2::from(placed.sensor?));
    // The sensor is marked past the marker the way the train travels, which
    // is the way its front points if it faces forward.
    let front = match placed.position.facing {
        Facing::Forward => 1.0,
        Facing::Backward => -1.0,
    };
    Some(Heading {
        position: passed,
        way: front * (sensor - passed).normalize(),
    })
}

/// What shows of a train being moved to somewhere on the canvas: the link
/// from where it sets out to the candidate it is over, or else to the
/// pointer, and its symbol where it would stand.
pub(super) fn link_of(
    layout: &Layout,
    (train, by): (TrainID, TrainHandle),
    from: Vec2,
    out: Option<Vec2>,
    over: Option<Handle>,
    pointer: Vec2,
) -> CarryLink {
    let to = over.and_then(|over| arrives(layout, over));
    CarryLink {
        train,
        from: from.into(),
        out: out.map(Point::from),
        to: to.map_or(pointer, |(at, _)| at).into(),
        into: to.and_then(|(_, way)| way).map(Point::from),
        stands: over.and_then(|over| stands_in(layout, over, by)),
    }
}
