//! What each hub of a layout runs: its program and its configuration, as
//! they follow from what the layout binds to it. See "Hub programs" and
//! "Hardware state" in `docs/design/hubs.md`.

use std::collections::BTreeMap;

use crate::hardware::pilot::{PilotConfig, PilotDevice};
use crate::hardware::programs::{HubProgram, PILOT_HUB, PUPPET_HUB};
use crate::hardware::puppet::{PuppetConfig, PuppetDevice};
use crate::layout::Layout;
use crate::layout::train::MarkerRecognition;
use crate::primitives::{HubID, MarkerColor};

/// A hub's configuration, of the kind its program takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubConfig {
    Pilot(PilotConfig),
    Puppet(PuppetConfig),
}

impl HubConfig {
    pub fn program(&self) -> &'static HubProgram {
        match self {
            HubConfig::Pilot(_) => &PILOT_HUB,
            HubConfig::Puppet(_) => &PUPPET_HUB,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        match self {
            HubConfig::Pilot(config) => config.encode(),
            HubConfig::Puppet(config) => config.encode(),
        }
    }
}

/// What a hub of the layout runs and is found by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubSetup {
    /// The Bluetooth name the hub is found by.
    pub hub_name: String,
    pub config: HubConfig,
    /// Whether the layout binds a part to the hub.
    pub has_binding: bool,
}

/// The colours a pilot hub tells when its train's marker recognition names
/// none, each at the hue assumed for it. A sample shows a marker only when
/// its hue is near a colour's, so a hub that is told no colour sees no
/// marker at all.
pub const COLORS_TOLD_BY_DEFAULT: [MarkerColor; 4] = [
    MarkerColor::Red,
    MarkerColor::Yellow,
    MarkerColor::Green,
    MarkerColor::Blue,
];

/// A train's marker recognition as its pilot hub is configured with it:
/// with the colours told by default where the train names none.
fn recognition_for_pilot_hub(recognition: &MarkerRecognition) -> MarkerRecognition {
    let mut recognition = recognition.clone();
    if recognition.colors.is_empty() {
        for color in COLORS_TOLD_BY_DEFAULT {
            recognition = recognition.with_color(color);
        }
    }
    recognition
}

/// The setup of every hub of a valid layout. The hub a train's sensor is
/// bound to is a pilot hub with that train's motors, speeds and marker
/// recognition; every other hub is a puppet hub.
pub fn hub_setups_of_layout(layout: &Layout) -> BTreeMap<HubID, HubSetup> {
    let mut setups: BTreeMap<HubID, HubSetup> = layout
        .hubs
        .iter()
        .map(|(&hub, data)| {
            let setup = HubSetup {
                hub_name: data.name.clone(),
                config: HubConfig::Puppet(PuppetConfig::default()),
                has_binding: false,
            };
            (hub, setup)
        })
        .collect();

    // Pilot hubs first: a train motor's device depends on the kind of its
    // hub.
    for train in layout.trains.values() {
        let hardware = &train.hardware;
        let Some(sensor) = hardware.sensor_binding else {
            continue;
        };
        let setup = setups.get_mut(&sensor.hub).expect("a bound hub exists");
        setup.has_binding = true;
        setup.config = HubConfig::Pilot(
            PilotConfig {
                speeds: hardware.speed_configuration,
                recognition: recognition_for_pilot_hub(&hardware.marker_recognition),
                ..PilotConfig::default()
            }
            .with_device(sensor.port, PilotDevice::Sensor),
        );
    }

    for train in layout.trains.values() {
        let speeds = &train.hardware.speed_configuration;
        for motor in &train.hardware.motors {
            let Some(binding) = motor.binding else {
                continue;
            };
            let setup = setups.get_mut(&binding.hub).expect("a bound hub exists");
            setup.has_binding = true;
            let inverted = motor.inverted;
            match &mut setup.config {
                HubConfig::Pilot(config) => {
                    config.ports[binding.port.index()] = Some(PilotDevice::TrainMotor { inverted })
                }
                HubConfig::Puppet(config) => {
                    config.ports[binding.port.index()] = Some(PuppetDevice::TrainMotor {
                        inverted,
                        acceleration: speeds.acceleration,
                        deceleration: speeds.deceleration,
                    })
                }
            }
        }
    }

    for pulse_motor in layout.pulse_motors.values() {
        let Some(binding) = pulse_motor.binding else {
            continue;
        };
        let setup = setups.get_mut(&binding.hub).expect("a bound hub exists");
        setup.has_binding = true;
        let HubConfig::Puppet(config) = &mut setup.config else {
            panic!("a pulse motor is bound to a pilot hub");
        };
        config.ports[binding.port.index()] = Some(PuppetDevice::PulseMotor {
            inverted: pulse_motor.inverted,
            length: pulse_motor.pulse_length,
            strength: pulse_motor.pulse_strength,
        });
    }
    setups
}
