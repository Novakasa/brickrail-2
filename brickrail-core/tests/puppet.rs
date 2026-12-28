//! Boundary tests of the puppet hub protocol against a fake hub: what a
//! puppet hub does with the configuration and desired state it is sent.

use brickrail_core::hardware::HubState::*;
use brickrail_core::hardware::programs::PUPPET_HUB;
use brickrail_core::hardware::puppet::{
    PortDesiredState, PuppetConfig, PuppetDesiredState, PuppetDevice,
};
use brickrail_core::primitives::{Port, PulseState};
use brickrail_core::testing::hardware::{FakeHub, HardwareHarness};
use brickrail_core::time::Duration;

const HUB: &str = "switch hub";

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn secs(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn port(letter: char) -> Port {
    Port::from_letter(letter).unwrap()
}

/// A train motor that takes a speed at once.
fn train_motor(inverted: bool) -> PuppetDevice {
    PuppetDevice::TrainMotor {
        inverted,
        acceleration: 0,
        deceleration: 0,
    }
}

fn pulse_motor() -> PuppetDevice {
    PuppetDevice::PulseMotor {
        inverted: false,
        length: ms(300),
        strength: 80,
    }
}

/// A ready puppet hub with a train motor on A, an inverted one on B and
/// pulse motors on C and D.
fn ready() -> HardwareHarness {
    let config = PuppetConfig::default()
        .with_device(port('A'), train_motor(false))
        .with_device(port('B'), train_motor(true))
        .with_device(port('C'), pulse_motor())
        .with_device(port('D'), pulse_motor());
    let mut h = HardwareHarness::with_hub(HUB, FakeHub::default());
    configure(&mut h, config);
    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(10));
    h
}

fn configure(h: &mut HardwareHarness, config: PuppetConfig) {
    let outcome = h.hardware.set_hub(h.now, HUB, &PUPPET_HUB, config.encode());
    h.carry_out_outcome(outcome);
}

fn set(h: &mut HardwareHarness, desired: PuppetDesiredState) {
    let outcome = h.hardware.set_desired_state(h.now, HUB, desired.encode());
    h.carry_out_outcome(outcome);
    h.run_for(ms(300));
}

#[test]
fn a_train_motor_runs_at_the_speed_it_is_given() {
    let mut h = ready();
    assert_eq!(h.air.hub(HUB).motor_duties, [0; 6]);

    let desired = PuppetDesiredState::default()
        .with_port(port('A'), PortDesiredState::Speed(60))
        .with_port(port('B'), PortDesiredState::Speed(60));
    set(&mut h, desired);
    assert_eq!(h.air.hub(HUB).motor_duties[..2], [60, -60], "B is inverted");

    set(
        &mut h,
        desired.with_port(port('A'), PortDesiredState::Speed(-30)),
    );
    assert_eq!(h.air.hub(HUB).motor_duties[..2], [-30, -60]);

    set(&mut h, PuppetDesiredState::default());
    assert_eq!(h.air.hub(HUB).motor_duties, [0; 6]);
    assert!(h.air.hub(HUB).pulses.is_empty());
}

#[test]
fn a_pulse_motor_is_pulsed_when_its_state_changes_and_not_otherwise() {
    let mut h = ready();
    let c = port('C').index();

    let a =
        PuppetDesiredState::default().with_port(port('C'), PortDesiredState::Pulse(PulseState::A));
    set(&mut h, a);
    assert_eq!(h.air.hub(HUB).pulses, [(c, 80)]);

    // The same state, written with every beat, pulses nothing.
    h.run_for(secs(10));
    assert_eq!(h.air.hub(HUB).pulses, [(c, 80)]);

    set(
        &mut h,
        a.with_port(port('C'), PortDesiredState::Pulse(PulseState::B)),
    );
    set(&mut h, a);
    assert_eq!(h.air.hub(HUB).pulses, [(c, 80), (c, -80), (c, 80)]);
}

#[test]
fn a_pulse_motor_nobody_asked_a_state_of_is_left_alone() {
    let mut h = ready();
    set(
        &mut h,
        PuppetDesiredState::default().with_port(port('D'), PortDesiredState::Pulse(PulseState::B)),
    );
    h.run_for(secs(5));
    assert_eq!(h.air.hub(HUB).pulses, [(port('D').index(), -80)]);
}

#[test]
fn a_program_that_restarted_pulses_every_motor_it_has_a_state_for() {
    let mut h = ready();
    let desired = PuppetDesiredState::default()
        .with_port(port('A'), PortDesiredState::Speed(50))
        .with_port(port('C'), PortDesiredState::Pulse(PulseState::A))
        .with_port(port('D'), PortDesiredState::Pulse(PulseState::B));
    set(&mut h, desired);
    h.air.hub_mut(HUB).pulses.clear();

    h.air.restart_program(h.now, HUB);
    assert_eq!(h.air.hub(HUB).motor_duties[0], 0);
    h.run_for(secs(2));

    assert_eq!(h.hub_state(HUB), Ready);
    assert_eq!(h.air.hub(HUB).pulses, [(2, 80), (3, -80)]);
    assert_eq!(h.air.hub(HUB).motor_duties[0], 50);
}

#[test]
fn nothing_moves_before_the_hub_has_its_configuration() {
    let mut h = HardwareHarness::with_hub(HUB, FakeHub::default());
    let config = PuppetConfig::default().with_device(port('A'), train_motor(false));
    configure(&mut h, config);
    let outcome = h.hardware.set_desired_state(
        h.now,
        HUB,
        PuppetDesiredState::default()
            .with_port(port('A'), PortDesiredState::Speed(70))
            .encode(),
    );
    h.carry_out_outcome(outcome);

    h.connect(HUB);
    h.run_until_state(HUB, Configuring, secs(10));
    assert_eq!(h.air.hub(HUB).motor_duties[0], 0);
    h.run_until_state(HUB, Ready, secs(5));
    assert_eq!(h.air.hub(HUB).motor_duties[0], 70);
}

#[test]
fn a_puppet_hub_that_loses_its_host_stops_its_motors() {
    let mut h = ready();
    set(
        &mut h,
        PuppetDesiredState::default().with_port(port('A'), PortDesiredState::Speed(90)),
    );
    assert_eq!(h.air.hub(HUB).motor_duties[0], 90);

    h.air.move_out_of_range(h.now, HUB);
    // The last beat it heard is at most one beat interval old.
    h.run_for(ms(1100));
    assert_eq!(
        h.air.hub(HUB).motor_duties[0],
        90,
        "the beat is not yet silent for too long"
    );
    h.run_for(ms(700));
    assert_eq!(h.air.hub(HUB).motor_duties[0], 0);
    assert!(!h.air.hub(HUB).is_program_running());
}

#[test]
fn a_part_moved_to_another_port_is_taken_in_place() {
    let mut h = ready();
    set(
        &mut h,
        PuppetDesiredState::default().with_port(port('A'), PortDesiredState::Speed(40)),
    );

    // The motor on A is now a pulse motor: its speed is no pulse.
    let config = PuppetConfig::default().with_device(port('A'), pulse_motor());
    configure(&mut h, config);
    h.run_for(secs(1));

    assert_eq!(h.hub_state(HUB), Ready);
    assert_eq!(h.air.hub(HUB).motor_duties[0], 0);
    assert!(h.air.hub(HUB).pulses.is_empty());
}
