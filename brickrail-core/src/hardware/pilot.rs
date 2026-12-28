//! The pilot hub protocol: what the hub protocol carries for a pilot hub.
//! Its configuration says what is on each port, what the speed names mean
//! and how the sensor recognizes a marker; its desired state is an epoch
//! and a window of legs; its report counts the legs accepted and the
//! markers passed. See "Pilot hub protocol" in `docs/design/drivers.md`.
//!
//! The byte layouts here are also in the pilot hub program,
//! `brickrail-core/hub-programs/pilot_hub.py` and `legs.py`. Change both
//! together.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::driver::DriverLeg;
use crate::hardware::link::DESIRED_SIZE;
use crate::hardware::puppet::{PORTS, Port};
use crate::primitives::{Facing, MarkerColor, TrainSpeed};

const KIND_TRAIN_MOTOR: u8 = 1;
const KIND_SENSOR: u8 = 3;
const FLAG_INVERTED: u8 = 1;
const FLAG_CAPTURE: u8 = 1;

/// The most markers a leg can have on the hub.
pub const MAX_MARKERS: usize = 127;

/// What a pilot hub has on a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PilotDevice {
    TrainMotor { inverted: bool },
    Sensor,
}

/// What the speed names mean on a train's motors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PilotSpeeds {
    /// The duty of each speed, in percent.
    pub slow: u8,
    pub cruise: u8,
    pub fast: u8,
    /// How fast the duty rises and falls, in percent per second. Zero takes
    /// a change at once.
    pub acceleration: u8,
    pub deceleration: u8,
}

impl Default for PilotSpeeds {
    fn default() -> Self {
        PilotSpeeds {
            slow: 40,
            cruise: 70,
            fast: 100,
            acceleration: 40,
            deceleration: 90,
        }
    }
}

impl PilotSpeeds {
    pub fn duty_of(&self, speed: TrainSpeed) -> u8 {
        match speed {
            TrainSpeed::Slow => self.slow,
            TrainSpeed::Cruise => self.cruise,
            TrainSpeed::Fast => self.fast,
        }
    }
}

/// How the sensor recognizes a marker: a sample shows one when its chroma,
/// saturation times value, reaches the threshold and its hue is within the
/// window of a colour's hue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerRecognition {
    /// Of 10000.
    pub chroma_threshold: u16,
    /// In degrees to either side.
    pub hue_window: u8,
    /// The colours the layout uses, each with its hue in degrees.
    pub colors: Vec<(MarkerColor, u16)>,
}

impl Default for MarkerRecognition {
    fn default() -> Self {
        MarkerRecognition {
            chroma_threshold: 3500,
            hue_window: 30,
            colors: vec![],
        }
    }
}

impl MarkerRecognition {
    /// Adds a colour with the hue assumed for it. A colour that hue cannot
    /// tell, such as white, is left out.
    pub fn with_color(mut self, color: MarkerColor) -> MarkerRecognition {
        if let Some(hue) = assumed_hue(color) {
            self.colors.retain(|(known, _)| *known != color);
            self.colors.push((color, hue));
        }
        self
    }
}

/// The hue a marker colour is taken to have until it is measured.
pub fn assumed_hue(color: MarkerColor) -> Option<u16> {
    match color {
        MarkerColor::Red => Some(359),
        MarkerColor::Yellow => Some(51),
        MarkerColor::Green => Some(133),
        MarkerColor::Blue => Some(219),
        MarkerColor::Cyan => Some(180),
        MarkerColor::None | MarkerColor::White | MarkerColor::Black => None,
    }
}

fn color_code(color: MarkerColor) -> u8 {
    match color {
        MarkerColor::None => 0,
        MarkerColor::Red => 1,
        MarkerColor::Yellow => 2,
        MarkerColor::Green => 3,
        MarkerColor::Blue => 4,
        MarkerColor::Cyan => 5,
        MarkerColor::White => 6,
        MarkerColor::Black => 7,
    }
}

fn speed_code(speed: TrainSpeed) -> u8 {
    match speed {
        TrainSpeed::Slow => 0,
        TrainSpeed::Cruise => 1,
        TrainSpeed::Fast => 2,
    }
}

/// A pilot hub's configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PilotConfig {
    pub ports: [Option<PilotDevice>; PORTS],
    pub speeds: PilotSpeeds,
    pub recognition: MarkerRecognition,
    /// Whether the hub prints the samples around every marker it passes.
    pub capture: bool,
}

impl PilotConfig {
    pub fn with_device(mut self, port: Port, device: PilotDevice) -> PilotConfig {
        self.ports[port.index()] = Some(device);
        self
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = vec![];
        for device in &self.ports {
            bytes.extend_from_slice(&match *device {
                None => [0; 4],
                Some(PilotDevice::TrainMotor { inverted }) => {
                    [KIND_TRAIN_MOTOR, u8::from(inverted) * FLAG_INVERTED, 0, 0]
                }
                Some(PilotDevice::Sensor) => [KIND_SENSOR, 0, 0, 0],
            });
        }
        let speeds = &self.speeds;
        bytes.extend_from_slice(&[
            speeds.slow.min(100),
            speeds.cruise.min(100),
            speeds.fast.min(100),
            speeds.acceleration,
            speeds.deceleration,
            u8::from(self.capture) * FLAG_CAPTURE,
        ]);
        let recognition = &self.recognition;
        bytes.extend_from_slice(&recognition.chroma_threshold.to_le_bytes());
        bytes.push(recognition.hue_window);
        bytes.push(recognition.colors.len() as u8);
        for (color, hue) in &recognition.colors {
            bytes.push(color_code(*color));
            bytes.extend_from_slice(&hue.to_le_bytes());
        }
        bytes
    }
}

/// A leg as the hub takes it: its count of markers, with the top bit set for
/// facing backward, and a byte for each marker.
pub fn encode_leg(leg: &DriverLeg) -> Vec<u8> {
    let markers = &leg.markers[..leg.markers.len().min(MAX_MARKERS)];
    let backward = u8::from(leg.facing == Facing::Backward);
    let mut bytes = vec![markers.len() as u8 | backward << 7];
    bytes.extend(
        markers
            .iter()
            .map(|marker| speed_code(marker.speed) << 4 | color_code(marker.color)),
    );
    bytes
}

/// What a pilot hub raises when it meets something it should not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PilotFault {
    /// A marker of another colour than the next one's, or a marker with no
    /// leg to drive.
    UnexpectedMarker,
    /// The hub found no sensor on the port it was told.
    NoSensor,
    /// A fault this build of the core has no name for.
    Other(u8),
}

/// A pilot hub's report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PilotReport {
    pub epoch: u8,
    pub accepted_legs: u16,
    pub passed_markers: u16,
    pub fault: Option<PilotFault>,
}

impl PilotReport {
    pub fn decode(bytes: &[u8]) -> Option<PilotReport> {
        let &[epoch, a0, a1, m0, m1, fault, ..] = bytes else {
            return None;
        };
        Some(PilotReport {
            epoch,
            accepted_legs: u16::from_le_bytes([a0, a1]),
            passed_markers: u16::from_le_bytes([m0, m1]),
            fault: match fault {
                0 => None,
                1 => Some(PilotFault::UnexpectedMarker),
                2 => Some(PilotFault::NoSensor),
                other => Some(PilotFault::Other(other)),
            },
        })
    }
}

/// What a report showed that the one before it did not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PilotProgress {
    /// How many more markers the train has passed.
    pub marker_hits: u16,
    /// The fault, when the hub has just raised it.
    pub fault: Option<PilotFault>,
    /// The hub's program began again and has lost its legs.
    pub legs_lost: bool,
}

/// The host's half of the pilot hub protocol for one train: the epoch, the
/// legs the hub has not yet reported as accepted, and what the hub has
/// reported so far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LegWindow {
    epoch: u8,
    /// The legs the hub has reported as accepted in this epoch, which is
    /// also the sequence number of the window's first leg.
    accepted_legs: u16,
    passed_markers: u16,
    unaccepted_legs: VecDeque<Vec<u8>>,
    fault: Option<PilotFault>,
    legs_lost: bool,
}

impl LegWindow {
    pub fn new() -> LegWindow {
        LegWindow::default()
    }

    /// Adds a committed leg. A leg is sent once: after the hub lost its
    /// legs, nothing is added until the next epoch.
    pub fn push_leg(&mut self, leg: &DriverLeg) {
        if !self.legs_lost {
            self.unaccepted_legs.push_back(encode_leg(leg));
        }
    }

    /// Stops the train: a new epoch, with no legs.
    pub fn begin_new_epoch(&mut self) {
        *self = LegWindow {
            epoch: self.epoch.wrapping_add(1),
            ..LegWindow::default()
        };
    }

    pub fn epoch(&self) -> u8 {
        self.epoch
    }

    /// The legs not yet reported as accepted.
    pub fn unaccepted_leg_count(&self) -> usize {
        self.unaccepted_legs.len()
    }

    pub fn fault(&self) -> Option<PilotFault> {
        self.fault
    }

    /// The desired state: the epoch and as many of the window's legs as one
    /// write holds, the earliest first.
    pub fn desired_state(&self) -> Vec<u8> {
        let mut bytes = vec![self.epoch];
        bytes.extend_from_slice(&self.accepted_legs.to_le_bytes());
        bytes.push(0);
        for leg in &self.unaccepted_legs {
            if bytes.len() + leg.len() > DESIRED_SIZE - 1 || bytes[3] == u8::MAX {
                break;
            }
            bytes.extend_from_slice(leg);
            bytes[3] += 1;
        }
        bytes
    }

    /// Takes the hub's report and returns what is new in it. A report of
    /// another epoch shows nothing.
    pub fn take_report(&mut self, bytes: &[u8]) -> PilotProgress {
        let mut progress = PilotProgress::default();
        let Some(report) = PilotReport::decode(bytes) else {
            return progress;
        };
        if report.epoch != self.epoch || self.legs_lost {
            return progress;
        }
        let newly_accepted = report.accepted_legs.wrapping_sub(self.accepted_legs);
        let marker_hits = report.passed_markers.wrapping_sub(self.passed_markers);
        if newly_accepted as usize > self.unaccepted_legs.len() || marker_hits > u16::MAX / 2 {
            // The counts fell back: the program began again.
            self.legs_lost = true;
            self.unaccepted_legs.clear();
            progress.legs_lost = true;
            return progress;
        }
        self.unaccepted_legs.drain(..newly_accepted as usize);
        self.accepted_legs = report.accepted_legs;
        self.passed_markers = report.passed_markers;
        progress.marker_hits = marker_hits;
        if report.fault != self.fault {
            self.fault = report.fault;
            progress.fault = report.fault;
        }
        progress
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::DriverMarker;

    fn marker(color: MarkerColor, speed: TrainSpeed) -> DriverMarker {
        DriverMarker {
            color,
            speed,
            position: 0.0,
        }
    }

    fn forward() -> DriverLeg {
        DriverLeg {
            facing: Facing::Forward,
            markers: vec![
                marker(MarkerColor::None, TrainSpeed::Cruise),
                marker(MarkerColor::Red, TrainSpeed::Cruise),
                marker(MarkerColor::Blue, TrainSpeed::Slow),
            ],
        }
    }

    fn backward() -> DriverLeg {
        DriverLeg {
            facing: Facing::Backward,
            markers: vec![
                marker(MarkerColor::Blue, TrainSpeed::Slow),
                marker(MarkerColor::Blue, TrainSpeed::Fast),
            ],
        }
    }

    // The same bytes are in `hub-programs/tests/test_logic.py`, which checks
    // that the hub's leg queue reads and writes exactly them.
    const GOLDEN_DESIRED: [u8; 11] = [3, 0, 0, 2, 3, 0x10, 0x11, 0x04, 0x82, 0x04, 0x24];
    const GOLDEN_REPORT: [u8; 6] = [3, 1, 0, 2, 0, 1];

    fn at_epoch(epoch: u8) -> LegWindow {
        let mut window = LegWindow::new();
        for _ in 0..epoch {
            window.begin_new_epoch();
        }
        window
    }

    #[test]
    fn the_desired_state_is_the_golden_one() {
        let mut window = at_epoch(3);
        window.push_leg(&forward());
        window.push_leg(&backward());
        assert_eq!(window.desired_state(), GOLDEN_DESIRED);
    }

    #[test]
    fn the_golden_report_is_read() {
        assert_eq!(
            PilotReport::decode(&GOLDEN_REPORT),
            Some(PilotReport {
                epoch: 3,
                accepted_legs: 1,
                passed_markers: 2,
                fault: Some(PilotFault::UnexpectedMarker),
            })
        );
        assert_eq!(PilotReport::decode(&GOLDEN_REPORT[..5]), None);
    }

    #[test]
    fn accepted_legs_leave_the_window_and_markers_count_as_hits() {
        let mut window = at_epoch(3);
        window.push_leg(&forward());
        window.push_leg(&backward());
        let progress = window.take_report(&GOLDEN_REPORT);
        assert_eq!(
            progress,
            PilotProgress {
                marker_hits: 2,
                fault: Some(PilotFault::UnexpectedMarker),
                legs_lost: false,
            }
        );
        assert_eq!(window.desired_state(), [3, 1, 0, 1, 0x82, 0x04, 0x24]);
        // The same report again shows nothing new.
        assert_eq!(window.take_report(&GOLDEN_REPORT), PilotProgress::default());
    }

    #[test]
    fn a_report_of_another_epoch_shows_nothing() {
        let mut window = at_epoch(4);
        window.push_leg(&forward());
        assert_eq!(window.take_report(&GOLDEN_REPORT), PilotProgress::default());
        assert_eq!(window.unaccepted_leg_count(), 1);
    }

    #[test]
    fn counts_that_fall_back_mean_the_legs_are_lost() {
        let mut window = at_epoch(3);
        window.push_leg(&forward());
        window.take_report(&GOLDEN_REPORT);
        let progress = window.take_report(&[3, 0, 0, 0, 0, 0]);
        assert!(progress.legs_lost);
        window.push_leg(&forward());
        assert_eq!(
            window.unaccepted_leg_count(),
            0,
            "legs are never sent a second time"
        );
        window.begin_new_epoch();
        window.push_leg(&forward());
        assert_eq!(window.desired_state()[..4], [4, 0, 0, 1]);
    }

    #[test]
    fn a_window_too_long_for_one_write_sends_its_earliest_legs() {
        let mut window = LegWindow::new();
        for _ in 0..100 {
            window.push_leg(&forward());
        }
        let desired = window.desired_state();
        assert!(desired.len() < DESIRED_SIZE);
        assert_eq!(desired[3], 36, "four bytes a leg after four of header");
    }

    #[test]
    fn a_configuration_encodes_ports_speeds_and_recognition() {
        let config = PilotConfig {
            capture: true,
            recognition: MarkerRecognition::default()
                .with_color(MarkerColor::Red)
                .with_color(MarkerColor::White)
                .with_color(MarkerColor::Blue),
            ..PilotConfig::default()
        }
        .with_device(
            Port::new(0).unwrap(),
            PilotDevice::TrainMotor { inverted: true },
        )
        .with_device(Port::new(1).unwrap(), PilotDevice::Sensor);
        let mut expected = vec![0u8; 24];
        expected[..8].copy_from_slice(&[1, 1, 0, 0, 3, 0, 0, 0]);
        expected.extend_from_slice(&[40, 70, 100, 40, 90, 1]);
        expected.extend_from_slice(&[0xac, 0x0d, 30, 2]);
        expected.extend_from_slice(&[1, 0x67, 0x01, 4, 219, 0]);
        assert_eq!(config.encode(), expected);
    }
}
