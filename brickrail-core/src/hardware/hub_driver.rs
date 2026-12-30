//! The hub driver: the host's half of driving one train through its hubs.
//! It sends committed legs to the train's pilot hub by the pilot hub
//! protocol, turns the hub's reports into marker hits, and computes the
//! speed of the train's motors on puppet hubs. See "Hub driver" in
//! `docs/design/drivers.md`.

use std::collections::VecDeque;

use crate::driver::{DriverLeg, target_speed};
use crate::hardware::pilot::{LegWindow, PilotProgress};
use crate::layout::hub::Binding;
use crate::layout::train::SpeedConfiguration;
use crate::primitives::{Facing, HubID};

#[derive(Clone, Debug)]
pub struct HubDriver {
    /// The hub that carries the train's sensor.
    pilot_hub: HubID,
    /// Where the train's motors on puppet hubs are plugged in.
    puppet_motor_bindings: Vec<Binding>,
    speed_configuration: SpeedConfiguration,
    leg_window: LegWindow,
    /// The legs sent in this epoch that the pilot hub has not reported as
    /// driven to their end, the one the train is on first.
    undriven_legs: VecDeque<DriverLeg>,
    /// The index of the last marker the pilot hub reported as passed on the
    /// first undriven leg.
    passed_marker_index: usize,
}

impl HubDriver {
    pub fn new(
        pilot_hub: HubID,
        puppet_motor_bindings: Vec<Binding>,
        speed_configuration: SpeedConfiguration,
    ) -> HubDriver {
        HubDriver {
            pilot_hub,
            puppet_motor_bindings,
            speed_configuration,
            leg_window: LegWindow::new(),
            undriven_legs: VecDeque::new(),
            passed_marker_index: 0,
        }
    }

    pub fn pilot_hub(&self) -> HubID {
        self.pilot_hub
    }

    pub fn puppet_motor_bindings(&self) -> &[Binding] {
        &self.puppet_motor_bindings
    }

    /// Takes what the layout now says of the train's puppet motors and
    /// speeds. What the driver has sent and heard stays.
    pub fn set_puppet_motors_and_speeds(
        &mut self,
        puppet_motor_bindings: Vec<Binding>,
        speed_configuration: SpeedConfiguration,
    ) {
        self.puppet_motor_bindings = puppet_motor_bindings;
        self.speed_configuration = speed_configuration;
    }

    /// Queues a committed leg for the pilot hub.
    pub fn append_leg(&mut self, leg: DriverLeg) {
        self.leg_window.push_leg(&leg);
        self.undriven_legs.push_back(leg);
        self.drop_driven_legs();
    }

    /// Stops the train: a new epoch, with no legs.
    pub fn stop(&mut self) {
        self.leg_window.begin_new_epoch();
        self.undriven_legs.clear();
        self.passed_marker_index = 0;
    }

    /// The pilot hub's desired state.
    pub fn pilot_desired_state(&self) -> Vec<u8> {
        self.leg_window.desired_state()
    }

    /// Takes the pilot hub's report and returns what is new in it.
    pub fn take_pilot_report(&mut self, report: &[u8]) -> PilotProgress {
        let progress = self.leg_window.take_report(report);
        for _ in 0..progress.marker_hits {
            if !self.undriven_legs.is_empty() {
                self.passed_marker_index += 1;
                self.drop_driven_legs();
            }
        }
        progress
    }

    /// A leg is driven once its last marker is passed.
    fn drop_driven_legs(&mut self) {
        while self
            .undriven_legs
            .front()
            .is_some_and(|leg| leg.markers.len() <= self.passed_marker_index + 1)
        {
            self.undriven_legs.pop_front();
            self.passed_marker_index = 0;
        }
    }

    /// The duty the train's motors on puppet hubs are to reach, in percent,
    /// forward or backward: what the pilot hub gives its own motors, by the
    /// driver's speed rule. Zero while the train stands, and after a fault
    /// or lost legs, where the pilot hub has stopped.
    pub fn puppet_motor_duty(&self) -> i8 {
        let Some(leg) = self.undriven_legs.front() else {
            return 0;
        };
        if self.leg_window.fault().is_some() || self.leg_window.has_lost_legs() {
            return 0;
        }
        let speed = target_speed(
            leg.markers[self.passed_marker_index].speed,
            leg.markers.len() - 1 - self.passed_marker_index,
            leg.facing,
            self.undriven_legs.get(1).map(|next| next.facing),
        );
        let duty = self.speed_configuration.duty_of(speed).min(100) as i8;
        match leg.facing {
            Facing::Forward => duty,
            Facing::Backward => -duty,
        }
    }
}
