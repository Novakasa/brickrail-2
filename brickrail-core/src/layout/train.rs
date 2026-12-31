use serde::{Deserialize, Serialize};

use super::hub::Binding;
use crate::primitives::{DirectedBlockID, MarkerColor, StrategyID, TrainSpeed};

/// A train's definition in the layout: its name, the strategy assigned to
/// it, if any, its home block, if any, and the hardware that drives it. A
/// train is placed exactly while it has a home block. Where it stands and
/// what it drives are simulation state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrainData {
    pub name: String,
    pub strategy: Option<StrategyID>,
    /// The block the train stands in, and the travel direction it has
    /// there, when nothing else is known about where it is; it stands there
    /// facing forward. No two trains have their home in the same block.
    #[serde(default)]
    pub home: Option<DirectedBlockID>,
    #[serde(default)]
    pub hardware: TrainHardware,
}

/// The hardware of a train: its motors and what the speed names mean on
/// them, and its sensor and how it recognizes a marker. See "Hubs and what
/// they drive" in `docs/design/layout.md`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrainHardware {
    pub motors: Vec<TrainMotor>,
    pub speed_configuration: SpeedConfiguration,
    /// Where the train's one sensor is plugged in. The hub it names is the
    /// train's pilot hub and carries parts of this train only.
    pub sensor_binding: Option<Binding>,
    pub marker_recognition: MarkerRecognition,
}

impl TrainHardware {
    /// The binding of every part of the train that has one.
    pub fn bindings(&self) -> impl Iterator<Item = Binding> + '_ {
        let motor_bindings = self.motors.iter().filter_map(|motor| motor.binding);
        motor_bindings.chain(self.sensor_binding)
    }
}

/// One motor of a train.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct TrainMotor {
    pub binding: Option<Binding>,
    /// Whether the motor is mounted so that it turns the other way round.
    pub inverted: bool,
}

/// A train's speed configuration: what the speed names mean on its motors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SpeedConfiguration {
    /// The duty of each speed, in percent.
    pub slow: u8,
    pub cruise: u8,
    pub fast: u8,
    /// How fast the duty rises, and falls to a slower speed, in percent per
    /// second. Zero takes a change at once. A train that is to stand does so
    /// at once whatever these are.
    pub acceleration: u8,
    pub deceleration: u8,
}

impl Default for SpeedConfiguration {
    fn default() -> Self {
        SpeedConfiguration {
            slow: 40,
            cruise: 70,
            fast: 100,
            acceleration: 40,
            deceleration: 90,
        }
    }
}

impl SpeedConfiguration {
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct MarkerRecognition {
    /// Of 10000.
    pub chroma_threshold: u16,
    /// In degrees to either side.
    pub hue_window: u8,
    /// The colours the sensor tells, each with its hue in degrees.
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
