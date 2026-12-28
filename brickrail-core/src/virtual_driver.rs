//! The virtual driver: simulates travel without hardware. It receives the
//! same leg data as a hub, is advanced by its host with elapsed time, and
//! emits a marker hit whenever its position crosses the next marker.
//! See "Virtual Driver" in `docs/design/train-simulation.md`.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::driver::{DriverLeg, MarkerHit, target_speed};
use crate::primitives::{TrainID, TrainSpeed};
use crate::time::Duration;

/// Travel speed for each speed level, in cell units per second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpeedProfile {
    pub slow: f32,
    pub cruise: f32,
    pub fast: f32,
}

impl Default for SpeedProfile {
    fn default() -> Self {
        SpeedProfile {
            slow: 0.75,
            cruise: 1.5,
            fast: 3.0,
        }
    }
}

impl SpeedProfile {
    pub fn speed_of(&self, speed: TrainSpeed) -> f32 {
        match speed {
            TrainSpeed::Slow => self.slow,
            TrainSpeed::Cruise => self.cruise,
            TrainSpeed::Fast => self.fast,
        }
    }
}

/// How long a virtual train takes to turn around: the time between two
/// markers at the same place, which is how a reversal appears in a leg.
/// Without it a reversal leg would be over in the instant it began.
pub const REVERSAL_TIME: Duration = Duration::from_millis(500);

/// A virtual train: a queue of legs and a continuous position along the
/// front one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VirtualDriver {
    train: TrainID,
    speeds: SpeedProfile,
    legs: VecDeque<DriverLeg>,
    /// Index of the last marker passed on the front leg.
    marker_index: usize,
    /// Distance travelled along the front leg from its first marker.
    position: f32,
    /// Seconds spent turning around at the current position; counts only
    /// while the next marker is at the same place.
    turning: f32,
}

impl VirtualDriver {
    pub fn new(train: TrainID, speeds: SpeedProfile) -> Self {
        VirtualDriver {
            train,
            speeds,
            legs: VecDeque::new(),
            marker_index: 0,
            position: 0.0,
            turning: 0.0,
        }
    }

    pub fn train(&self) -> TrainID {
        self.train
    }

    /// Appends a committed leg to the queue. The train starts moving if it
    /// stood still.
    pub fn append_leg(&mut self, leg: DriverLeg) {
        self.legs.push_back(leg);
    }

    pub fn is_moving(&self) -> bool {
        !self.legs.is_empty()
    }

    /// Distance along the front leg from its first marker, if moving.
    pub fn position(&self) -> Option<f32> {
        self.is_moving().then_some(self.position)
    }

    pub fn queued_legs(&self) -> usize {
        self.legs.len()
    }

    /// The speed the train currently drives at, in cell units per second:
    /// its [`target_speed`], which a virtual train reaches at once.
    pub fn current_speed(&self) -> f32 {
        let Some(front) = self.legs.front() else {
            return 0.0;
        };
        self.speeds.speed_of(target_speed(
            front.markers[self.marker_index].speed,
            front.markers.len() - 1 - self.marker_index,
            front.facing,
            self.legs.get(1).map(|next| next.facing),
        ))
    }

    /// How long until the train passes its next marker: the distance at its
    /// current speed, or the rest of the turnaround when the marker is where
    /// the train already is. `None` while it stands. Appending a leg may
    /// shorten it, since a train with a next leg of its own facing does not
    /// slow for a stop.
    pub fn time_to_next_hit(&self) -> Option<Duration> {
        let front = self.legs.front()?;
        let Some(next) = front.markers.get(self.marker_index + 1) else {
            return Some(Duration::ZERO);
        };
        self.seconds_to(next.position).map(Duration::from_secs_f32)
    }

    /// Seconds until the train reaches `next_position`, the place of its
    /// next marker; `None` if it never does.
    fn seconds_to(&self, next_position: f32) -> Option<f32> {
        let distance = next_position - self.position;
        if distance <= 0.0 {
            return Some((REVERSAL_TIME.as_secs_f32() - self.turning).max(0.0));
        }
        let speed = self.current_speed();
        if speed <= 0.0 {
            return None;
        }
        Some(distance / speed)
    }

    /// Advances the train by `elapsed` and returns the markers it passed, in
    /// order. A train with no leg does not move.
    pub fn advance(&mut self, elapsed: Duration) -> Vec<MarkerHit> {
        let mut hits = Vec::new();
        let mut time_left = elapsed.as_secs_f32();
        while time_left > 0.0 {
            let Some(front) = self.legs.front() else {
                break;
            };
            let marker_count = front.markers.len();
            let Some(next_position) = front.markers.get(self.marker_index + 1).map(|m| m.position)
            else {
                self.complete_front_leg();
                continue;
            };
            let Some(time_to_next) = self.seconds_to(next_position) else {
                break;
            };
            if time_to_next > time_left {
                if next_position > self.position {
                    self.position += self.current_speed() * time_left;
                } else {
                    self.turning += time_left;
                }
                break;
            }
            time_left -= time_to_next;
            self.position = next_position;
            self.turning = 0.0;
            self.marker_index += 1;
            hits.push(MarkerHit { train: self.train });
            if self.marker_index + 1 == marker_count {
                self.complete_front_leg();
            }
        }
        hits
    }

    /// The front leg is done: continue onto the next leg or stand still.
    fn complete_front_leg(&mut self) {
        self.legs.pop_front();
        self.marker_index = 0;
        self.position = 0.0;
        self.turning = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::DriverMarker;
    use crate::primitives::{Facing, MarkerColor};

    /// Round speeds, so that the times below are easy to follow.
    fn speeds() -> SpeedProfile {
        SpeedProfile {
            slow: 0.5,
            cruise: 1.0,
            fast: 2.0,
        }
    }

    fn marker(speed: TrainSpeed, position: f32) -> DriverMarker {
        DriverMarker {
            color: MarkerColor::None,
            speed,
            position,
        }
    }

    /// Markers at 0, 5 and 7, all cruise.
    fn leg() -> DriverLeg {
        DriverLeg {
            facing: Facing::Forward,
            markers: vec![
                marker(TrainSpeed::Cruise, 0.0),
                marker(TrainSpeed::Cruise, 5.0),
                marker(TrainSpeed::Cruise, 7.0),
            ],
        }
    }

    #[test]
    fn a_driver_without_legs_stands_still() {
        let mut driver = VirtualDriver::new(TrainID(1), speeds());
        assert!(driver.advance(Duration::from_secs(10)).is_empty());
        assert!(!driver.is_moving());
    }

    #[test]
    fn hits_fall_where_distance_and_speed_say() {
        let mut driver = VirtualDriver::new(TrainID(1), speeds());
        driver.append_leg(leg());
        // Cruise at 1.0: the second-to-last marker at 5.0 is reached after 5 s.
        assert!(driver.advance(Duration::from_millis(4999)).is_empty());
        assert_eq!(driver.advance(Duration::from_millis(1)).len(), 1);
        // Stopping at the end: slow at 0.5 for the last 2 units takes 4 s.
        assert!(driver.advance(Duration::from_millis(3999)).is_empty());
        assert_eq!(driver.advance(Duration::from_millis(1)).len(), 1);
        assert!(!driver.is_moving());
    }

    #[test]
    fn a_queued_next_leg_keeps_cruise_speed_and_continues() {
        let mut driver = VirtualDriver::new(TrainID(1), speeds());
        driver.append_leg(leg());
        driver.append_leg(leg());
        // With a next leg, no slowing: 7 units at cruise, then straight on.
        let hits = driver.advance(Duration::from_secs(8));
        assert_eq!(hits.len(), 2);
        assert!(driver.is_moving());
        assert_eq!(driver.queued_legs(), 1);
        assert!((driver.position().unwrap() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_queued_next_leg_of_another_facing_slows_the_train_as_a_stop_does() {
        let mut driver = VirtualDriver::new(TrainID(1), speeds());
        driver.append_leg(leg());
        driver.append_leg(reversal());
        // Cruise to the marker at 5.0, then slow at 0.5 for the last 2 units.
        assert_eq!(driver.advance(Duration::from_secs(5)).len(), 1);
        assert!(driver.advance(Duration::from_millis(3999)).is_empty());
        assert_eq!(driver.advance(Duration::from_millis(1)).len(), 1);
        assert_eq!(driver.queued_legs(), 1);
    }

    /// A reversal: the same marker twice at distance zero.
    fn reversal() -> DriverLeg {
        DriverLeg {
            facing: Facing::Backward,
            markers: vec![
                marker(TrainSpeed::Cruise, 0.0),
                marker(TrainSpeed::Cruise, 0.0),
            ],
        }
    }

    #[test]
    fn a_reversal_leg_takes_the_reversal_time_and_stops() {
        let mut driver = VirtualDriver::new(TrainID(1), speeds());
        driver.append_leg(reversal());
        assert!(driver.is_moving());
        assert_eq!(driver.time_to_next_hit(), Some(REVERSAL_TIME));
        assert!(driver.advance(Duration::from_millis(300)).is_empty());
        assert!(driver.is_moving());
        assert_eq!(driver.position(), Some(0.0));
        assert_eq!(driver.advance(Duration::from_millis(201)).len(), 1);
        assert!(!driver.is_moving());
    }

    #[test]
    fn a_reversal_leg_followed_by_a_leg_continues_after_the_reversal_time() {
        let mut driver = VirtualDriver::new(TrainID(1), speeds());
        driver.append_leg(reversal());
        driver.append_leg(leg());
        let hits = driver.advance(REVERSAL_TIME + Duration::from_secs(1));
        assert_eq!(hits.len(), 1);
        assert!(driver.is_moving());
        assert_eq!(driver.queued_legs(), 1);
        assert!((driver.position().unwrap() - 1.0).abs() < 1e-5);
    }
}
