//! The puppet hub protocol: what the hub protocol carries for a puppet hub.
//! Its configuration says what is on each port, its desired state holds a
//! speed for each train motor and a state for each pulse motor, and its
//! report is empty. See "Puppet hub protocol" in `docs/design/hubs.md`.
//!
//! The byte layouts here are also in the puppet program,
//! `brickrail-core/hub-programs/puppet_hub.py`. Change both together.

use serde::{Deserialize, Serialize};

use crate::time::Duration;

/// The ports a hub may have, A to F.
pub const PORTS: usize = 6;

/// The longest pulse the configuration can hold.
pub const MAX_PULSE: Duration = Duration::from_millis(2550);

const KIND_TRAIN_MOTOR: u8 = 1;
const KIND_PULSE_MOTOR: u8 = 2;
const FLAG_INVERTED: u8 = 1;

/// A port of a hub, by its index: 0 for A.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Port(u8);

impl Port {
    pub fn new(index: usize) -> Option<Port> {
        (index < PORTS).then_some(Port(index as u8))
    }

    /// The port of a letter, `A` to `F`, in either case.
    pub fn from_letter(letter: char) -> Option<Port> {
        let index = (letter.to_ascii_uppercase() as usize).checked_sub('A' as usize)?;
        Port::new(index)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub fn letter(self) -> char {
        (b'A' + self.0) as char
    }
}

/// What a puppet hub has on a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PuppetDevice {
    TrainMotor {
        inverted: bool,
        /// How fast the hub lets the duty rise and fall toward the one it is
        /// given, in percent per second. Zero takes a change at once.
        acceleration: u8,
        deceleration: u8,
    },
    PulseMotor {
        inverted: bool,
        /// How long a pulse lasts, to 10 ms and at most `MAX_PULSE`.
        length: Duration,
        /// The duty of a pulse, in percent.
        strength: u8,
    },
}

/// A puppet hub's configuration: the device on each port.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PuppetConfig {
    pub ports: [Option<PuppetDevice>; PORTS],
}

impl PuppetConfig {
    pub fn with_device(mut self, port: Port, device: PuppetDevice) -> PuppetConfig {
        self.ports[port.index()] = Some(device);
        self
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = vec![];
        for device in &self.ports {
            bytes.extend_from_slice(&match *device {
                None => [0; 4],
                Some(PuppetDevice::TrainMotor {
                    inverted,
                    acceleration,
                    deceleration,
                }) => [
                    KIND_TRAIN_MOTOR,
                    flags(inverted),
                    acceleration,
                    deceleration,
                ],
                Some(PuppetDevice::PulseMotor {
                    inverted,
                    length,
                    strength,
                }) => [
                    KIND_PULSE_MOTOR,
                    flags(inverted),
                    (length.min(MAX_PULSE).as_millis() / 10) as u8,
                    strength.min(100),
                ],
            });
        }
        bytes
    }
}

fn flags(inverted: bool) -> u8 {
    if inverted { FLAG_INVERTED } else { 0 }
}

/// One of the two states of a pulse motor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PulseState {
    A,
    B,
}

/// What a puppet hub is to do on one port.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortDesiredState {
    /// A train motor that stands, or a pulse motor nobody has asked a state
    /// of, which the hub leaves alone.
    #[default]
    Nothing,
    /// The duty a train motor is to reach, in percent, forward or backward.
    Speed(i8),
    /// The state a pulse motor is to be in.
    Pulse(PulseState),
}

/// A puppet hub's desired state: the state of everything on the hub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PuppetDesiredState {
    pub ports: [PortDesiredState; PORTS],
}

impl PuppetDesiredState {
    pub fn with_port(mut self, port: Port, desired: PortDesiredState) -> PuppetDesiredState {
        self.ports[port.index()] = desired;
        self
    }

    pub fn encode(&self) -> Vec<u8> {
        self.ports
            .iter()
            .map(|desired| match *desired {
                PortDesiredState::Nothing => 0,
                PortDesiredState::Speed(duty) => duty.clamp(-100, 100) as u8,
                PortDesiredState::Pulse(PulseState::A) => 1,
                PortDesiredState::Pulse(PulseState::B) => 2,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ports_go_by_letter() {
        assert_eq!(Port::from_letter('A').unwrap().index(), 0);
        assert_eq!(Port::from_letter('f').unwrap().index(), 5);
        assert_eq!(Port::from_letter('G'), None);
        assert_eq!(Port::from_letter('1'), None);
        assert_eq!(Port::new(3).unwrap().letter(), 'D');
        assert_eq!(Port::new(6), None);
    }

    #[test]
    fn a_configuration_encodes_four_bytes_a_port() {
        let b = Port::from_letter('B').unwrap();
        let d = Port::from_letter('D').unwrap();
        let config = PuppetConfig::default()
            .with_device(
                b,
                PuppetDevice::TrainMotor {
                    inverted: true,
                    acceleration: 40,
                    deceleration: 90,
                },
            )
            .with_device(
                d,
                PuppetDevice::PulseMotor {
                    inverted: false,
                    length: Duration::from_millis(600),
                    strength: 80,
                },
            );
        let mut expected = [0u8; 24];
        expected[4..8].copy_from_slice(&[1, 1, 40, 90]);
        expected[12..16].copy_from_slice(&[2, 0, 60, 80]);
        assert_eq!(config.encode(), expected);
        assert_eq!(PuppetConfig::default().encode(), [0; 24]);
    }

    #[test]
    fn a_pulse_too_long_or_too_strong_is_capped() {
        let device = PuppetDevice::PulseMotor {
            inverted: false,
            length: Duration::from_secs(10),
            strength: 250,
        };
        let config = PuppetConfig::default().with_device(Port::new(0).unwrap(), device);
        assert_eq!(config.encode()[..4], [2, 0, 255, 100]);
    }

    #[test]
    fn a_desired_state_encodes_a_byte_a_port() {
        let port = |i| Port::new(i).unwrap();
        let desired = PuppetDesiredState::default()
            .with_port(port(0), PortDesiredState::Speed(40))
            .with_port(port(1), PortDesiredState::Speed(-40))
            .with_port(port(2), PortDesiredState::Pulse(PulseState::A))
            .with_port(port(3), PortDesiredState::Pulse(PulseState::B))
            .with_port(port(4), PortDesiredState::Speed(-128));
        assert_eq!(desired.encode(), [40, 216, 1, 2, 156, 0]);
    }
}
