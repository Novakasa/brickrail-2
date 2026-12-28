use core::fmt;
use std::str::FromStr;

use glam::Vec2;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Hash, PartialEq, PartialOrd, Ord, Eq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CellID {
    pub x: i32,
    pub y: i32,
    pub l: i32,
}

impl CellID {
    pub fn new(x: i32, y: i32, l: i32) -> Self {
        Self { x, y, l }
    }

    pub fn get_neighbor(&self, cardinal: Cardinal) -> Self {
        Self {
            x: self.x + cardinal.dx(),
            y: self.y + cardinal.dy(),
            l: self.l,
        }
    }

    pub fn cardinal_to(&self, other: &Self) -> Option<Cardinal> {
        Cardinal::from_deltas(other.x - self.x, other.y - self.y)
    }

    pub fn get_vec2(&self) -> Vec2 {
        Vec2::new(self.x as f32, self.y as f32)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Cardinal {
    N,
    S,
    E,
    W,
}

impl Cardinal {
    pub fn opposite(&self) -> Self {
        match self {
            Cardinal::N => Cardinal::S,
            Cardinal::S => Cardinal::N,
            Cardinal::E => Cardinal::W,
            Cardinal::W => Cardinal::E,
        }
    }

    pub fn dx(&self) -> i32 {
        match self {
            Cardinal::E => 1,
            Cardinal::W => -1,
            _ => 0,
        }
    }

    pub fn dy(&self) -> i32 {
        match self {
            Cardinal::N => 1,
            Cardinal::S => -1,
            _ => 0,
        }
    }

    pub fn get_vec2(&self) -> Vec2 {
        Vec2::new(self.dx() as f32, self.dy() as f32)
    }

    pub fn from_deltas(dx: i32, dy: i32) -> Option<Self> {
        match (dx, dy) {
            (0, 1) => Some(Cardinal::N),
            (0, -1) => Some(Cardinal::S),
            (1, 0) => Some(Cardinal::E),
            (-1, 0) => Some(Cardinal::W),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Hash, PartialEq, PartialOrd, Ord, Eq, Debug, Serialize, Deserialize)]
pub enum Orientation {
    NS,
    NE,
    NW,
    SE,
    SW,
    EW,
}

impl Orientation {
    pub fn get_cardinals(&self) -> (Cardinal, Cardinal) {
        match self {
            Orientation::NS => (Cardinal::N, Cardinal::S),
            Orientation::NE => (Cardinal::N, Cardinal::E),
            Orientation::NW => (Cardinal::N, Cardinal::W),
            Orientation::SE => (Cardinal::S, Cardinal::E),
            Orientation::SW => (Cardinal::S, Cardinal::W),
            Orientation::EW => (Cardinal::E, Cardinal::W),
        }
    }

    /// The orientation joining the slots on two sides of a cell, if the sides
    /// differ.
    pub fn from_cardinals(a: Cardinal, b: Cardinal) -> Option<Self> {
        [Self::NS, Self::NE, Self::NW, Self::SE, Self::SW, Self::EW]
            .into_iter()
            .find(|orientation| {
                let cardinals = orientation.get_cardinals();
                cardinals == (a, b) || cardinals == (b, a)
            })
    }

    /// Returns which direction (First/Last) faces the given cardinal, if any.
    pub fn get_direction_to(&self, cardinal: Cardinal) -> Option<TrackDirection> {
        let (card1, card2) = self.get_cardinals();
        if cardinal == card1 {
            return Some(TrackDirection::First);
        }
        if cardinal == card2 {
            return Some(TrackDirection::Last);
        }
        None
    }

    pub fn get_name(&self) -> &'static str {
        match self {
            Self::EW => "EW",
            Self::NE => "NE",
            Self::NS => "NS",
            Self::NW => "NW",
            Self::SE => "SE",
            Self::SW => "SW",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "EW" => Some(Self::EW),
            "NE" => Some(Self::NE),
            "NS" => Some(Self::NS),
            "NW" => Some(Self::NW),
            "SE" => Some(Self::SE),
            "SW" => Some(Self::SW),
            _ => None,
        }
    }

    /// Length of a track of this orientation in cell units: a straight spans
    /// the cell, a curve is a quarter circle of radius one half.
    pub fn length(&self) -> f32 {
        match self {
            Self::NS | Self::EW => 1.0,
            _ => core::f32::consts::FRAC_PI_4,
        }
    }

    pub fn get_unicode_arrow(&self) -> &'static str {
        match self {
            Self::EW => "\u{2194}",
            Self::NE => "\u{2921}",
            Self::NS => "\u{2195}",
            Self::NW => "\u{2922}",
            Self::SE => "\u{2922}",
            Self::SW => "\u{2921}",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TrackDirection {
    First,
    Last,
}

impl TrackDirection {
    pub fn opposite(&self) -> Self {
        match self {
            TrackDirection::First => TrackDirection::Last,
            TrackDirection::Last => TrackDirection::First,
        }
    }
}

/// Identifies a track segment by its grid cell and orientation.
#[derive(Clone, Copy, Hash, PartialEq, PartialOrd, Ord, Eq)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "string"))]
pub struct TrackID {
    pub cell: CellID,
    pub orientation: Orientation,
}

impl TrackID {
    pub fn new(cell: CellID, orientation: Orientation) -> Self {
        Self { cell, orientation }
    }

    /// Slot positions (unscaled) — endpoints at cell center ± 0.5 in cardinal directions.
    pub fn slot_positions(&self) -> (Vec2, Vec2) {
        let (c1, c2) = self.orientation.get_cardinals();
        let center = self.cell.get_vec2();
        (center + 0.5 * c1.get_vec2(), center + 0.5 * c2.get_vec2())
    }

    /// The track's text form, `<x>,<y>,<layer>|<orientation>`: how it is
    /// stored and sent.
    pub fn get_name(&self) -> String {
        format!(
            "{},{},{}|{}",
            self.cell.x,
            self.cell.y,
            self.cell.l,
            self.orientation.get_name()
        )
    }

    /// Reads a text form, which must be exactly what `get_name` writes.
    pub fn from_name(name: &str) -> Option<Self> {
        let (cell, orientation) = name.split_once('|')?;
        let mut cell_parts = cell.split(',');
        let x = cell_parts.next()?.parse::<i32>().ok()?;
        let y = cell_parts.next()?.parse::<i32>().ok()?;
        let l = cell_parts.next()?.parse::<i32>().ok()?;
        if cell_parts.next().is_some() {
            return None;
        }
        let orientation = Orientation::from_name(orientation)?;
        Some(Self {
            cell: CellID { x, y, l },
            orientation,
        })
    }
}

impl fmt::Debug for TrackID {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "T({}|{})",
            self.get_name(),
            self.orientation.get_unicode_arrow()
        )
    }
}

impl fmt::Display for TrackID {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.get_name())
    }
}

impl FromStr for TrackID {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_name(s).ok_or_else(|| format!("invalid track id: {s}"))
    }
}

impl TrackID {
    /// Returns this track directed toward the given cardinal, if the orientation faces it.
    pub fn get_directed_to(&self, cardinal: Cardinal) -> Option<DirectedTrackID> {
        Some(DirectedTrackID {
            track: *self,
            direction: self.orientation.get_direction_to(cardinal)?,
        })
    }

    /// Returns the connection between this track and another, if they are in adjacent cells
    /// and both have orientations facing the shared edge.
    /// Both directed tracks in the result point toward each other across the shared edge.
    pub fn get_connection_to(&self, other: TrackID) -> Option<TrackConnectionID> {
        let cardinal = self.cell.cardinal_to(&other.cell)?;
        let track_a = self.get_directed_to(cardinal)?;
        let track_b = other.get_directed_to(cardinal.opposite())?;
        Some(TrackConnectionID::new(track_a, track_b))
    }
}

impl Serialize for TrackID {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for TrackID {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::from_str(&s).map_err(serde::de::Error::custom)
    }
}

/// A track with a travel direction. The direction indicates which cardinal end
/// the travel is heading toward (First = first cardinal of orientation, Last = second).
#[derive(Clone, Copy, Hash, PartialEq, PartialOrd, Ord, Eq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DirectedTrackID {
    pub track: TrackID,
    pub direction: TrackDirection,
}

impl DirectedTrackID {
    pub fn new(track: TrackID, direction: TrackDirection) -> Self {
        Self { track, direction }
    }

    /// The cardinal direction this directed track is heading toward.
    pub fn to_cardinal(&self) -> Cardinal {
        let (card1, card2) = self.track.orientation.get_cardinals();
        match self.direction {
            TrackDirection::First => card1,
            TrackDirection::Last => card2,
        }
    }

    /// The cardinal direction this directed track is coming from.
    pub fn from_cardinal(&self) -> Cardinal {
        self.to_cardinal().opposite()
    }

    pub fn opposite(&self) -> Self {
        Self {
            track: self.track,
            direction: self.direction.opposite(),
        }
    }
}

/// Where a branch of a switch leads from the shared slot: what the branch is
/// named by. See "Switches" in `docs/design/layout.md`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Turn {
    Straight,
    Left,
    Right,
}

/// Identifies a physical connection between two tracks at a shared cell edge.
/// Both directed tracks point toward each other across the shared edge.
/// Normalized: track_a < track_b to avoid duplicate connections.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrackConnectionID {
    pub track_a: DirectedTrackID,
    pub track_b: DirectedTrackID,
}

impl TrackConnectionID {
    /// Creates a normalized connection ID (track_a <= track_b).
    pub fn new(a: DirectedTrackID, b: DirectedTrackID) -> Self {
        if a.track <= b.track {
            Self {
                track_a: a,
                track_b: b,
            }
        } else {
            Self {
                track_a: b,
                track_b: a,
            }
        }
    }

    /// Returns the other directed track in this connection.
    pub fn other(&self, track: TrackID) -> Option<DirectedTrackID> {
        if self.track_a.track == track {
            Some(self.track_b)
        } else if self.track_b.track == track {
            Some(self.track_a)
        } else {
            None
        }
    }

    /// Where the connection leads a train that comes to it from `from`: the
    /// way the track beyond bends, seen along the train's travel.
    pub fn turn_from(&self, from: TrackID) -> Option<Turn> {
        let onto = self.other(from)?;
        let travel = onto.from_cardinal().get_vec2();
        let leads = onto.opposite().to_cardinal().get_vec2();
        let bend = travel.perp_dot(leads);
        Some(if bend > 0.0 {
            Turn::Left
        } else if bend < 0.0 {
            Turn::Right
        } else {
            Turn::Straight
        })
    }

    /// A connection is continuous (non-portal) if the two tracks are in adjacent cells
    /// and both face the shared edge. Portal connections link tracks that aren't
    /// spatially adjacent.
    pub fn is_continuous(&self) -> bool {
        let Some(cardinal) = self
            .track_a
            .track
            .cell
            .cardinal_to(&self.track_b.track.cell)
        else {
            return false;
        };
        self.track_a.to_cardinal() == cardinal && self.track_b.to_cardinal() == cardinal.opposite()
    }

    pub fn is_portal(&self) -> bool {
        !self.is_continuous()
    }
}

/// Color of a physical marker tile. Used by the train's color sensor for
/// detection and validation. `None` acts as a wildcard (any color matches).
#[derive(
    Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum MarkerColor {
    #[default]
    None,
    Red,
    Yellow,
    Green,
    Blue,
    Cyan,
    White,
    Black,
}

/// Identifies a block by the endpoint tracks of its section. Normalized: track_a <= track_b.
/// Serializes as a string, `<track_a>..<track_b>`, so it can key a map.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "string"))]
pub struct BlockID {
    pub track_a: TrackID,
    pub track_b: TrackID,
}

impl BlockID {
    /// Creates a normalized block ID (track_a <= track_b).
    pub fn new(a: TrackID, b: TrackID) -> Self {
        if a <= b {
            Self {
                track_a: a,
                track_b: b,
            }
        } else {
            Self {
                track_a: b,
                track_b: a,
            }
        }
    }
}

impl fmt::Display for BlockID {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}..{}", self.track_a, self.track_b)
    }
}

impl FromStr for BlockID {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (a, b) = s
            .split_once("..")
            .ok_or_else(|| format!("invalid block id: {s}"))?;
        Ok(BlockID::new(a.parse()?, b.parse()?))
    }
}

impl Serialize for BlockID {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for BlockID {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::from_str(&s).map_err(serde::de::Error::custom)
    }
}

/// Identifies a switch by the track end its branches leave from: the track
/// directed toward that end. Serializes as a string, `<track>><cardinal>`,
/// so it can key a map.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "string"))]
pub struct SwitchID(pub DirectedTrackID);

impl fmt::Display for SwitchID {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}>{:?}", self.0.track, self.0.to_cardinal())
    }
}

impl FromStr for SwitchID {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = || format!("invalid switch id: {s}");
        let (track, cardinal) = s.rsplit_once('>').ok_or_else(invalid)?;
        let cardinal = match cardinal {
            "N" => Cardinal::N,
            "S" => Cardinal::S,
            "E" => Cardinal::E,
            "W" => Cardinal::W,
            _ => return Err(invalid()),
        };
        let track: TrackID = track.parse()?;
        track
            .get_directed_to(cardinal)
            .map(SwitchID)
            .ok_or_else(invalid)
    }
}

impl Serialize for SwitchID {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for SwitchID {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::from_str(&s).map_err(serde::de::Error::custom)
    }
}

/// Travel direction through a block relative to its stored section direction.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum BlockDirection {
    /// Traveling in the same direction as the block's `Vec<DirectedTrackID>`.
    Aligned,
    /// Traveling opposite to the block's stored section direction.
    Against,
}

impl BlockDirection {
    pub fn opposite(&self) -> Self {
        match self {
            BlockDirection::Aligned => BlockDirection::Against,
            BlockDirection::Against => BlockDirection::Aligned,
        }
    }
}

/// A block with a travel direction: a train's home.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DirectedBlockID {
    pub block: BlockID,
    pub direction: BlockDirection,
}

impl DirectedBlockID {
    /// The logical block of a train that travels this way facing forward.
    pub fn forward(&self) -> LogicalBlockID {
        LogicalBlockID {
            block: self.block,
            direction: self.direction,
            facing: Facing::Forward,
        }
    }
}

/// A block with travel direction and facing resolved. Used as input to pathfinding.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LogicalBlockID {
    pub block: BlockID,
    pub direction: BlockDirection,
    pub facing: Facing,
}

impl LogicalBlockID {
    /// The heading of a train standing here: the direction through the
    /// block it would travel facing forward. A reversal keeps it.
    pub fn heading(&self) -> BlockDirection {
        match self.facing {
            Facing::Forward => self.direction,
            Facing::Backward => self.direction.opposite(),
        }
    }
}

/// Discrete speed level for trains.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum TrainSpeed {
    Slow,
    Cruise,
    Fast,
}

/// Whether a train's sensor is on the leading or trailing side relative to travel direction.
#[derive(
    Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Facing {
    #[default]
    Forward,
    Backward,
}

impl Facing {
    pub fn opposite(&self) -> Self {
        match self {
            Facing::Forward => Facing::Backward,
            Facing::Backward => Facing::Forward,
        }
    }
}

/// A track with travel direction and train facing resolved.
/// This is the node type for the logical graph used in pathfinding.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct LogicalTrackID {
    pub directed: DirectedTrackID,
    pub facing: Facing,
}

impl LogicalTrackID {
    pub fn new(directed: DirectedTrackID, facing: Facing) -> Self {
        Self { directed, facing }
    }

    /// Returns the same physical track with opposite direction and facing.
    /// Represents the train flipping its motor direction.
    pub fn reversed(&self) -> Self {
        Self {
            directed: self.directed.opposite(),
            facing: self.facing.opposite(),
        }
    }

    pub fn track(&self) -> TrackID {
        self.directed.track
    }
}

/// Numeric train identifier. Human-readable name is stored in `TrainData`.
#[derive(
    Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrainID(pub u32);

/// Numeric identifier of a destination defined in the layout.
#[derive(
    Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DestinationID(pub u32);

/// Numeric identifier of a strategy defined in the layout.
#[derive(
    Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StrategyID(pub u32);

/// Numeric identifier of a hub defined in the layout. Its name, which is its
/// Bluetooth name, is stored in `HubData`.
#[derive(
    Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubID(pub u32);

/// Numeric identifier of a pulse motor defined in the layout.
#[derive(
    Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PulseMotorID(pub u32);

/// A port of a hub, by its letter.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Port {
    A,
    B,
    C,
    D,
    E,
    F,
}

impl Port {
    /// Every port a hub may have, in order.
    pub const ALL: [Port; 6] = [Port::A, Port::B, Port::C, Port::D, Port::E, Port::F];

    /// The port with this index: 0 is A.
    pub fn new(index: usize) -> Option<Port> {
        Port::ALL.get(index).copied()
    }

    /// The port of a letter, `A` to `F`, in either case.
    pub fn from_letter(letter: char) -> Option<Port> {
        let index = (letter.to_ascii_uppercase() as usize).checked_sub('A' as usize)?;
        Port::new(index)
    }

    /// The port's index: 0 for A.
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn letter(self) -> char {
        (b'A' + self as u8) as char
    }
}

/// One of the two states of a pulse motor.
#[derive(Clone, Copy, Hash, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum PulseState {
    A,
    B,
}

impl PulseState {
    pub fn opposite(self) -> PulseState {
        match self {
            PulseState::A => PulseState::B,
            PulseState::B => PulseState::A,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_id_round_trip() {
        let track = TrackID::new(CellID::new(33, 30, -53), Orientation::NE);
        assert_eq!(track, TrackID::from_name(&track.get_name()).unwrap());
    }

    #[test]
    fn ids_have_plain_text_forms() {
        let a = TrackID::new(CellID::new(3, -2, 1), Orientation::SW);
        let b = TrackID::new(CellID::new(0, 0, 0), Orientation::EW);
        assert_eq!(a.to_string(), "3,-2,1|SW");
        assert_eq!(BlockID::new(a, b).to_string(), "0,0,0|EW..3,-2,1|SW");
        let switch = SwitchID(b.get_directed_to(Cardinal::E).unwrap());
        assert_eq!(switch.to_string(), "0,0,0|EW>E");
        assert_eq!(switch, switch.to_string().parse().unwrap());
    }

    #[test]
    fn malformed_ids_are_errors() {
        for text in [
            "",
            "T",
            "0,0|EW",
            "0,0,0,0|EW",
            "0,0,0|XY",
            "0,0,0|EW|x",
            "a,0,0|EW",
        ] {
            assert!(text.parse::<TrackID>().is_err(), "{text:?}");
        }
        assert!("0,0,0|EW".parse::<BlockID>().is_err());
        assert!("0,0,0|EW..".parse::<BlockID>().is_err());
        assert!("0,0,0|EW>N".parse::<SwitchID>().is_err());
        assert!(">E".parse::<SwitchID>().is_err());
    }

    #[test]
    fn block_id_round_trips_through_its_string_form() {
        let a = TrackID::new(CellID::new(3, -2, 1), Orientation::SW);
        let b = TrackID::new(CellID::new(0, 0, 0), Orientation::EW);
        let id = BlockID::new(a, b);
        assert_eq!(id, id.to_string().parse().unwrap());
    }

    #[test]
    fn switch_id_round_trips_through_its_string_form() {
        let track = TrackID::new(CellID::new(3, -2, 1), Orientation::SW);
        for cardinal in [Cardinal::S, Cardinal::W] {
            let id = SwitchID(track.get_directed_to(cardinal).unwrap());
            assert_eq!(id, id.to_string().parse().unwrap());
        }
        // A track has no end at a side it does not reach.
        let north = format!("{track}>N");
        assert!(north.parse::<SwitchID>().is_err());
    }

    #[test]
    fn adjacent_tracks_connect() {
        let t1 = TrackID::new(CellID::new(0, 0, 0), Orientation::EW);
        let t2 = TrackID::new(CellID::new(1, 0, 0), Orientation::EW);
        let conn = t1.get_connection_to(t2).expect("should connect");
        // t1 points east (Last for EW), t2 points west (First for EW, but actually Last..?)
        // EW cardinals are (E, W). t1 directed toward E = First direction.
        // t2 directed toward W (opposite of E) = Last direction.
        assert_eq!(conn.track_a.track, t1);
        assert_eq!(conn.track_b.track, t2);
    }

    #[test]
    fn non_adjacent_tracks_no_connection() {
        let t1 = TrackID::new(CellID::new(0, 0, 0), Orientation::EW);
        let t2 = TrackID::new(CellID::new(2, 0, 0), Orientation::EW);
        assert!(t1.get_connection_to(t2).is_none());
    }

    #[test]
    fn incompatible_orientation_no_connection() {
        // NS track can't connect eastward
        let t1 = TrackID::new(CellID::new(0, 0, 0), Orientation::NS);
        let t2 = TrackID::new(CellID::new(1, 0, 0), Orientation::EW);
        assert!(t1.get_connection_to(t2).is_none());
    }

    #[test]
    fn connection_id_normalized() {
        let t1 = TrackID::new(CellID::new(0, 0, 0), Orientation::EW);
        let t2 = TrackID::new(CellID::new(1, 0, 0), Orientation::EW);
        let conn_a = t1.get_connection_to(t2).unwrap();
        let conn_b = t2.get_connection_to(t1).unwrap();
        assert_eq!(conn_a, conn_b);
    }

    #[test]
    fn adjacent_connection_is_continuous() {
        let t1 = TrackID::new(CellID::new(0, 0, 0), Orientation::EW);
        let t2 = TrackID::new(CellID::new(1, 0, 0), Orientation::EW);
        let conn = t1.get_connection_to(t2).unwrap();
        assert!(conn.is_continuous());
        assert!(!conn.is_portal());
    }

    #[test]
    fn portal_connection_is_not_continuous() {
        // Manually construct a connection between non-adjacent tracks (a portal)
        let t1 = DirectedTrackID::new(
            TrackID::new(CellID::new(0, 0, 0), Orientation::EW),
            TrackDirection::First,
        );
        let t2 = DirectedTrackID::new(
            TrackID::new(CellID::new(5, 5, 0), Orientation::EW),
            TrackDirection::Last,
        );
        let conn = TrackConnectionID::new(t1, t2);
        assert!(!conn.is_continuous());
        assert!(conn.is_portal());
    }
}
