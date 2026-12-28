//! Boundary tests of the pilot hub protocol against a fake hub: what a
//! pilot hub does with the legs it is sent and the markers it passes, and
//! what the host's leg window makes of its reports.

use brickrail_core::driver::{DriverLeg, DriverMarker};
use brickrail_core::hardware::HubState::*;
use brickrail_core::hardware::pilot::{
    LegWindow, MarkerRecognition, PilotConfig, PilotDevice, PilotFault, PilotProgress,
};
use brickrail_core::hardware::programs::PILOT_HUB;
use brickrail_core::hardware::puppet::Port;
use brickrail_core::primitives::{Facing, MarkerColor, TrainSpeed};
use brickrail_core::testing::hardware::{FakeHub, HardwareHarness};
use brickrail_core::time::Duration;

const HUB: &str = "train hub";
// Colours by their code in the pilot hub protocol.
const RED: u8 = 1;
const BLUE: u8 = 4;
// The duties of the default speed configuration.
const SLOW: i8 = 40;
const CRUISE: i8 = 70;
const FAST: i8 = 100;

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn secs(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn port(letter: char) -> Port {
    Port::from_letter(letter).unwrap()
}

fn config() -> PilotConfig {
    PilotConfig {
        recognition: MarkerRecognition::default()
            .with_color(MarkerColor::Red)
            .with_color(MarkerColor::Blue),
        ..PilotConfig::default()
    }
    .with_device(port('A'), PilotDevice::TrainMotor { inverted: false })
    .with_device(port('B'), PilotDevice::Sensor)
}

/// A train on a ready pilot hub, with the host's leg window for it.
struct Train {
    h: HardwareHarness,
    window: LegWindow,
}

impl Train {
    fn ready() -> Train {
        Train::with(config())
    }

    fn with(config: PilotConfig) -> Train {
        let mut h = HardwareHarness::new();
        h.air.add_hub(HUB, FakeHub::default());
        let outcome = h.hardware.set_hub(h.now, HUB, &PILOT_HUB, config.encode());
        h.carry_out_outcome(outcome);
        h.connect(HUB);
        h.run_until_state(HUB, Ready, secs(10));
        Train {
            h,
            window: LegWindow::new(),
        }
    }

    /// Sends the window, lets the hub act on it, and returns what its
    /// report shows that is new.
    fn exchange(&mut self) -> PilotProgress {
        let outcome =
            self.h
                .hardware
                .set_desired_state(self.h.now, HUB, self.window.desired_state());
        self.h.carry_out_outcome(outcome);
        self.h.run_for(ms(700));
        let report = self
            .h
            .hardware
            .latest_report(HUB)
            .expect("a report")
            .to_vec();
        self.window.take_report(&report)
    }

    fn push(&mut self, leg: &DriverLeg) -> PilotProgress {
        self.window.push_leg(leg);
        self.exchange()
    }

    fn pass(&mut self, colour: u8) -> PilotProgress {
        self.h.air.pass_marker(self.h.now, HUB, colour);
        self.exchange()
    }

    fn motor_duty(&self) -> i8 {
        self.h.air.hub(HUB).motor_duties[0]
    }
}

fn leg(facing: Facing, markers: &[(MarkerColor, TrainSpeed)]) -> DriverLeg {
    DriverLeg {
        facing,
        markers: markers
            .iter()
            .map(|&(color, speed)| DriverMarker {
                color,
                speed,
                position: 0.0,
            })
            .collect(),
    }
}

/// Forward from where the train stands, past red and blue.
fn through() -> DriverLeg {
    use MarkerColor::*;
    use TrainSpeed::*;
    leg(
        Facing::Forward,
        &[(None, Cruise), (Red, Fast), (Blue, Cruise)],
    )
}

fn hits(hits: u16) -> PilotProgress {
    PilotProgress {
        marker_hits: hits,
        ..PilotProgress::default()
    }
}

#[test]
fn a_train_drives_its_leg_and_stands_at_its_end() {
    let mut t = Train::ready();
    assert_eq!(t.motor_duty(), 0);

    assert_eq!(t.push(&through()), hits(0));
    assert_eq!(
        t.window.unaccepted_leg_count(),
        0,
        "the hub accepted the leg"
    );
    assert_eq!(t.motor_duty(), CRUISE);

    assert_eq!(t.pass(RED), hits(1));
    assert_eq!(t.motor_duty(), SLOW, "one marker before the stand");

    assert_eq!(t.pass(BLUE), hits(1));
    assert_eq!(t.motor_duty(), 0);
}

#[test]
fn a_train_with_a_next_leg_drives_on_at_the_markers_speeds() {
    let mut t = Train::ready();
    t.window.push_leg(&through());
    t.push(&through());
    assert_eq!(t.window.unaccepted_leg_count(), 0);

    t.pass(RED);
    assert_eq!(t.motor_duty(), FAST);
    t.pass(BLUE);
    assert_eq!(t.motor_duty(), CRUISE, "on the second leg");
    t.pass(RED);
    assert_eq!(t.motor_duty(), SLOW);
}

#[test]
fn a_train_turns_around_for_a_leg_of_the_other_facing() {
    use MarkerColor::Blue;
    let mut t = Train::ready();
    t.window.push_leg(&through());
    t.push(&leg(
        Facing::Backward,
        &[(Blue, TrainSpeed::Cruise), (Blue, TrainSpeed::Cruise)],
    ));

    t.pass(RED);
    assert_eq!(t.motor_duty(), SLOW, "it stands before it turns around");
    t.pass(BLUE);
    assert_eq!(t.motor_duty(), -SLOW);
    assert_eq!(t.pass(BLUE), hits(1));
    assert_eq!(t.motor_duty(), 0);
}

#[test]
fn an_inverted_motor_turns_the_other_way() {
    let config = config().with_device(port('C'), PilotDevice::TrainMotor { inverted: true });
    let mut t = Train::with(config);
    t.push(&through());
    assert_eq!(t.h.air.hub(HUB).motor_duties[..3], [CRUISE, 0, -CRUISE]);
}

#[test]
fn a_leg_is_accepted_once_however_often_it_is_written() {
    let mut t = Train::ready();
    t.push(&through());
    // The window is written with every beat.
    t.h.run_for(secs(5));
    t.pass(RED);
    t.pass(BLUE);
    assert_eq!(t.motor_duty(), 0, "the leg was queued once");
}

#[test]
fn an_unexpected_marker_is_a_fault_that_stops_the_train_until_the_next_epoch() {
    let mut t = Train::ready();
    t.push(&through());

    let progress = t.pass(BLUE);
    assert_eq!(progress.fault, Some(PilotFault::UnexpectedMarker));
    assert_eq!(progress.marker_hits, 0);
    assert_eq!(t.motor_duty(), 0);
    assert_eq!(t.h.hub_state(HUB), Ready, "the program goes on running");

    // The fault stays, and no leg is accepted.
    assert_eq!(t.push(&through()), PilotProgress::default());
    assert_eq!(t.window.unaccepted_leg_count(), 1);
    assert_eq!(t.motor_duty(), 0);

    t.window.begin_new_epoch();
    assert_eq!(t.push(&through()), hits(0));
    assert_eq!(t.window.fault(), None);
    assert_eq!(t.motor_duty(), CRUISE);
}

#[test]
fn a_marker_passed_with_no_leg_is_a_fault() {
    let mut t = Train::ready();
    assert_eq!(t.pass(RED).fault, Some(PilotFault::UnexpectedMarker));
}

#[test]
fn a_new_epoch_stops_the_train_and_empties_its_queue() {
    let mut t = Train::ready();
    t.window.push_leg(&through());
    t.push(&through());
    t.pass(RED);
    assert_eq!(t.motor_duty(), FAST);

    t.window.begin_new_epoch();
    assert_eq!(t.exchange(), PilotProgress::default());
    assert_eq!(t.motor_duty(), 0);

    // Its counts begin again.
    t.push(&through());
    assert_eq!(t.pass(RED), hits(1));
}

#[test]
fn a_hub_with_no_sensor_reports_a_fault_and_drives_nothing() {
    let config =
        PilotConfig::default().with_device(port('A'), PilotDevice::TrainMotor { inverted: false });
    let mut t = Train::with(config);
    assert_eq!(t.push(&through()).fault, Some(PilotFault::NoSensor));
    assert_eq!(t.motor_duty(), 0);
    t.window.begin_new_epoch();
    assert_eq!(
        t.exchange().fault,
        Some(PilotFault::NoSensor),
        "no epoch clears it"
    );
}

#[test]
fn a_program_that_began_again_has_lost_its_legs() {
    let mut t = Train::ready();
    t.window.push_leg(&through());
    t.push(&through());
    t.pass(RED);

    t.h.air.restart_program(t.h.now, HUB);
    t.h.run_for(secs(2));
    assert_eq!(t.h.hub_state(HUB), Ready);
    let progress = t.exchange();
    assert!(progress.legs_lost);
    assert_eq!(t.motor_duty(), 0);

    // Legs are never sent a second time, and none are added.
    assert_eq!(t.push(&through()), PilotProgress::default());
    assert_eq!(t.motor_duty(), 0);

    t.window.begin_new_epoch();
    t.push(&through());
    assert_eq!(t.motor_duty(), CRUISE);
}

#[test]
fn a_pilot_hub_that_loses_its_host_stops_its_train() {
    let mut t = Train::ready();
    t.push(&through());
    assert_eq!(t.motor_duty(), CRUISE);

    t.h.air.move_out_of_range(t.h.now, HUB);
    t.h.run_for(secs(2));
    assert_eq!(t.motor_duty(), 0);
    assert!(!t.h.air.hub(HUB).is_program_running());
}

#[test]
fn more_legs_than_one_write_holds_all_arrive() {
    let mut t = Train::ready();
    for _ in 0..50 {
        t.window.push_leg(&through());
    }
    t.exchange();
    assert_eq!(
        t.window.unaccepted_leg_count(),
        14,
        "thirty-six went with the first write"
    );
    t.exchange();
    assert_eq!(t.window.unaccepted_leg_count(), 0);
}
