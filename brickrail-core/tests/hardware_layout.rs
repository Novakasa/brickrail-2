//! Boundary tests of the hardware component against a layout: what each hub
//! runs by what is bound to it, how the component follows the layout as it
//! changes, and how the bound hardware is made ready.

use brickrail_core::hardware::pilot::{PilotConfig, PilotDevice};
use brickrail_core::hardware::puppet::{PuppetConfig, PuppetDevice};
use brickrail_core::hardware::setup::{COLORS_TOLD_BY_DEFAULT, HubConfig, hub_setups_of_layout};
use brickrail_core::hardware::{HubFailure, HubFailureReason, HubState, HubStatus};
use brickrail_core::layout::Layout;
use brickrail_core::layout::hub::{Binding, HubData, PulseMotorData};
use brickrail_core::layout::train::{MarkerRecognition, TrainData, TrainMotor, assumed_hue};
use brickrail_core::primitives::{HubID, MarkerColor, Port, PulseMotorID, TrainID};
use brickrail_core::testing::hardware::{FakeHub, HardwareHarness};
use brickrail_core::time::Duration;

use HubState::*;

const TRAIN_HUB: HubID = HubID(1);
const SWITCH_HUB: HubID = HubID(2);
const SPARE_HUB: HubID = HubID(3);

fn secs(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn binding(hub: HubID, letter: char) -> Binding {
    Binding {
        hub,
        port: Port::from_letter(letter).unwrap(),
    }
}

fn hub(layout: &mut Layout, hub: HubID, name: &str) {
    let name = name.to_string();
    layout.hubs.insert(hub, HubData { name });
}

fn pulse_motor(layout: &mut Layout, id: u32, binding: Option<Binding>) {
    let data = PulseMotorData {
        name: format!("pulse motor {id}"),
        binding,
        inverted: id == 2,
        pulse_length: Duration::from_millis(200),
        pulse_strength: 80,
    };
    layout.pulse_motors.insert(PulseMotorID(id), data);
}

/// A train with its sensor and a motor on the train hub and an inverted
/// motor on the switch hub, a pulse motor on the switch hub, one that is
/// bound to nothing, and a spare hub.
fn layout() -> Layout {
    let mut layout = Layout::default();
    hub(&mut layout, TRAIN_HUB, "train hub");
    hub(&mut layout, SWITCH_HUB, "switch hub");
    hub(&mut layout, SPARE_HUB, "spare hub");
    let mut train = TrainData {
        name: "red".to_string(),
        ..TrainData::default()
    };
    train.hardware.sensor_binding = Some(binding(TRAIN_HUB, 'B'));
    train.hardware.motors = vec![
        TrainMotor {
            binding: Some(binding(TRAIN_HUB, 'A')),
            inverted: false,
        },
        TrainMotor {
            binding: Some(binding(SWITCH_HUB, 'C')),
            inverted: true,
        },
        TrainMotor {
            binding: None,
            inverted: false,
        },
    ];
    train.hardware.speed_configuration.acceleration = 25;
    train.hardware.marker_recognition = MarkerRecognition::default().with_color(MarkerColor::Red);
    layout.trains.insert(TrainID(1), train);
    pulse_motor(&mut layout, 1, Some(binding(SWITCH_HUB, 'A')));
    pulse_motor(&mut layout, 2, None);
    layout.validate().expect("a valid layout");
    layout
}

/// A harness with the layout's three hubs on the air and in the component.
fn harness(layout: &Layout) -> HardwareHarness {
    let mut h = HardwareHarness::new();
    for data in layout.hubs.values() {
        h.air.add_hub(&data.name, FakeHub::default());
    }
    h.set_layout(layout);
    h
}

#[test]
fn the_hub_of_a_trains_sensor_is_a_pilot_hub_with_that_trains_configuration() {
    let layout = layout();
    let setups = hub_setups_of_layout(&layout);
    let train = &layout.trains[&TrainID(1)].hardware;

    let setup = &setups[&TRAIN_HUB];
    assert_eq!(setup.hub_name, "train hub");
    assert!(setup.has_binding);
    let expected = PilotConfig {
        speeds: train.speed_configuration,
        recognition: train.marker_recognition.clone(),
        ..PilotConfig::default()
    }
    .with_device(
        binding(TRAIN_HUB, 'A').port,
        PilotDevice::TrainMotor { inverted: false },
    )
    .with_device(binding(TRAIN_HUB, 'B').port, PilotDevice::Sensor);
    assert_eq!(setup.config, HubConfig::Pilot(expected));
}

#[test]
fn a_pilot_hub_whose_train_names_no_colour_tells_the_colours_told_by_default() {
    let mut layout = layout();
    let train = &mut layout.trains.get_mut(&TrainID(1)).unwrap().hardware;
    train.marker_recognition = MarkerRecognition {
        chroma_threshold: 2000,
        ..MarkerRecognition::default()
    };

    let setups = hub_setups_of_layout(&layout);
    let HubConfig::Pilot(config) = &setups[&TRAIN_HUB].config else {
        panic!("the train hub is a pilot hub");
    };
    assert_eq!(config.recognition.chroma_threshold, 2000);
    let colors: Vec<MarkerColor> = config.recognition.colors.iter().map(|c| c.0).collect();
    assert_eq!(colors, COLORS_TOLD_BY_DEFAULT);
    assert_eq!(
        config.recognition.colors[0].1,
        assumed_hue(MarkerColor::Red).unwrap()
    );
}

#[test]
fn every_other_hub_is_a_puppet_hub_with_the_motors_bound_to_it() {
    let setups = hub_setups_of_layout(&layout());

    let expected = PuppetConfig::default()
        .with_device(
            binding(SWITCH_HUB, 'A').port,
            PuppetDevice::PulseMotor {
                inverted: false,
                length: Duration::from_millis(200),
                strength: 80,
            },
        )
        .with_device(
            binding(SWITCH_HUB, 'C').port,
            PuppetDevice::TrainMotor {
                inverted: true,
                acceleration: 25,
                deceleration: 90,
            },
        );
    assert_eq!(setups[&SWITCH_HUB].config, HubConfig::Puppet(expected));
    assert!(setups[&SWITCH_HUB].has_binding);

    let spare = &setups[&SPARE_HUB];
    assert_eq!(spare.config, HubConfig::Puppet(PuppetConfig::default()));
    assert!(!spare.has_binding);
}

#[test]
fn a_hub_gets_the_configuration_of_its_bindings() {
    let layout = layout();
    let mut h = harness(&layout);
    h.connect("switch hub");
    h.run_until_state("switch hub", Ready, secs(10));

    let expected = hub_setups_of_layout(&layout)[&SWITCH_HUB].config.encode();
    let config = h.air.hub("switch hub").config().unwrap();
    assert_eq!(config[..expected.len()], expected);
}

#[test]
fn making_bound_hardware_ready_connects_the_hubs_with_a_binding() {
    let mut h = harness(&layout());
    assert!(!h.hardware.is_bound_hardware_ready());

    h.make_bound_hardware_ready();
    h.run_for(secs(15));

    assert_eq!(h.hub_state("train hub"), Ready);
    assert_eq!(h.hub_state("switch hub"), Ready);
    assert_eq!(h.hub_state("spare hub"), Disconnected);
    assert!(h.hardware.is_bound_hardware_ready());
    assert_eq!(h.mirror, h.hardware.mirror());
}

#[test]
fn a_layout_that_binds_nothing_has_its_bound_hardware_ready() {
    let mut layout = Layout::default();
    hub(&mut layout, SPARE_HUB, "spare hub");
    let h = harness(&layout);
    assert!(h.hardware.is_bound_hardware_ready());
}

#[test]
fn a_hub_that_fails_while_made_ready_is_not_tried_again() {
    let mut h = harness(&layout());
    h.air.hub_mut("switch hub").ignores_config = true;

    h.make_bound_hardware_ready();
    h.run_for(secs(60));

    assert_eq!(h.hub_state("train hub"), Ready);
    let failed = HubStatus {
        state: Disconnected,
        failure: Some(HubFailure {
            hub_state_when_failed: HubState::Configuring,
            reason: HubFailureReason::ConfigurationNotTaken,
        }),
    };
    assert_eq!(h.hub_status("switch hub"), failed);
    assert_eq!(h.mirror.hub_status(SWITCH_HUB), failed);
    assert!(!h.hardware.is_bound_hardware_ready());

    // The user connects it.
    h.air.hub_mut("switch hub").ignores_config = false;
    h.connect("switch hub");
    h.run_for(secs(15));
    assert!(h.hardware.is_bound_hardware_ready());
}

#[test]
fn a_lost_hub_ends_the_bound_hardware_being_ready() {
    let mut h = harness(&layout());
    h.make_bound_hardware_ready();
    h.run_for(secs(15));

    h.air.power_off(h.now, "train hub");
    h.run_for(secs(5));

    assert!(!h.hardware.is_bound_hardware_ready());
    assert_eq!(h.hub_state("switch hub"), Ready, "the other hub stays");
}

#[test]
fn a_binding_changed_in_the_layout_is_configured_in_place() {
    let mut layout = layout();
    let mut h = harness(&layout);
    h.make_bound_hardware_ready();
    h.run_for(secs(15));
    h.outputs.clear();

    pulse_motor(&mut layout, 2, Some(binding(SWITCH_HUB, 'D')));
    h.set_layout(&layout);
    h.run_for(secs(2));

    assert_eq!(h.reported_states("switch hub"), [], "the hub stays ready");
    let expected = hub_setups_of_layout(&layout)[&SWITCH_HUB].config.encode();
    let config = h.air.hub("switch hub").config().unwrap();
    assert_eq!(config[..expected.len()], expected);
}

#[test]
fn a_hub_that_becomes_a_pilot_hub_is_disconnected() {
    let mut layout = Layout::default();
    hub(&mut layout, TRAIN_HUB, "train hub");
    let mut train = TrainData {
        name: "red".to_string(),
        ..TrainData::default()
    };
    train.hardware.motors = vec![TrainMotor {
        binding: Some(binding(TRAIN_HUB, 'A')),
        inverted: false,
    }];
    layout.trains.insert(TrainID(1), train);
    let mut h = harness(&layout);
    h.make_bound_hardware_ready();
    h.run_for(secs(15));
    assert_eq!(h.hub_state("train hub"), Ready);

    let train = layout.trains.get_mut(&TrainID(1)).unwrap();
    train.hardware.sensor_binding = Some(binding(TRAIN_HUB, 'B'));
    h.set_layout(&layout);
    h.run_for(secs(1));

    assert_eq!(
        h.hub_state("train hub"),
        Disconnected,
        "it ran the puppet program"
    );
    assert!(!h.hardware.is_bound_hardware_ready());
    assert!(!h.air.hub("train hub").is_connected());
}

#[test]
fn a_renamed_hub_and_a_removed_one_are_disconnected() {
    let mut layout = layout();
    let mut h = harness(&layout);
    h.air.add_hub("other hub", FakeHub::default());
    h.make_bound_hardware_ready();
    h.connect("spare hub");
    h.run_for(secs(15));

    layout.hubs.get_mut(&SWITCH_HUB).unwrap().name = "other hub".to_string();
    layout.hubs.remove(&SPARE_HUB);
    h.set_layout(&layout);
    h.run_for(secs(1));

    assert!(!h.air.hub("switch hub").is_connected());
    assert!(!h.air.hub("spare hub").is_connected());
    assert_eq!(h.hardware.hub_name(SWITCH_HUB), Some("other hub"));
    assert_eq!(h.hardware.hub_status(SPARE_HUB), None);
    assert_eq!(h.mirror, h.hardware.mirror());
    assert_eq!(h.mirror.hubs.keys().collect::<Vec<_>>(), [&TRAIN_HUB]);
}
