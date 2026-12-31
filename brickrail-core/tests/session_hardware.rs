//! The session with hubs at its boundary: transport events in, transport
//! requests and hub status changes out, against fake hubs. What a real run
//! waits for, what the hardware does as the layout changes, and how a hub
//! drives a train in a real run.

use std::collections::BTreeSet;

use brickrail_core::driver::DriverFault;
use brickrail_core::editing::LayoutCommand;
use brickrail_core::hardware::transport::TransportRequest;
use brickrail_core::hardware::{
    HardwareMirror, HubCommand, HubFailure, HubFailureReason, HubState, HubStatus,
};
use brickrail_core::layout::Layout;
use brickrail_core::layout::destination::Destination;
use brickrail_core::layout::hub::{Binding, HubData, PulseMotorData};
use brickrail_core::layout::train::TrainMotor;
use brickrail_core::persistent::PersistentState;
use brickrail_core::primitives::{
    Cardinal, HubID, LogicalBlockID, Orientation, Port, PulseMotorID, PulseState, SwitchID,
    TrackConnectionID, TrainID,
};
use brickrail_core::session::{
    RunKind, Session, SessionInput, SessionMode, SessionRejection, SessionReply, SessionUpdate,
};
use brickrail_core::simulation::{ControlCommand, ControlCommandError, EmergencyStopCause, Notice};
use brickrail_core::testing::hardware::{FakeAir, FakeHub};
use brickrail_core::testing::*;
use brickrail_core::time::{Duration, Time};

const TRAIN_HUB: HubID = HubID(1);
const SWITCH_HUB: HubID = HubID(2);
const PULSE_MOTOR: PulseMotorID = PulseMotorID(1);

const BEGIN: SessionInput = SessionInput::BeginControl;
const VIRTUAL_RUN: SessionMode = SessionMode::Control {
    run: RunKind::Virtual,
    ends_once_trains_stand: false,
};
const REAL_RUN: SessionMode = SessionMode::Control {
    run: RunKind::Real,
    ends_once_trains_stand: false,
};
const READY: HubStatus = HubStatus {
    state: HubState::Ready,
    failure: None,
};

fn secs(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

fn binding(hub: HubID, letter: char) -> Binding {
    Binding {
        hub,
        port: Port::from_letter(letter).unwrap(),
    }
}

fn pulse_motor(binding: Option<Binding>) -> PulseMotorData {
    PulseMotorData {
        name: "points".to_string(),
        binding,
        inverted: false,
        pulse_length: Duration::from_millis(200),
        pulse_strength: 80,
    }
}

/// The straight with its train at home, the train's sensor and motor on a
/// train hub and a pulse motor on a switch hub.
fn layout() -> Layout {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    let mut layout = f.layout;
    for (hub, name) in [(TRAIN_HUB, "train hub"), (SWITCH_HUB, "switch hub")] {
        let name = name.to_string();
        layout.hubs.insert(hub, HubData { name });
    }
    let hardware = &mut layout.trains.get_mut(&f.train).unwrap().hardware;
    hardware.sensor_binding = Some(binding(TRAIN_HUB, 'B'));
    hardware.motors = vec![TrainMotor {
        binding: Some(binding(TRAIN_HUB, 'A')),
        inverted: false,
    }];
    let points = pulse_motor(Some(binding(SWITCH_HUB, 'A')));
    layout.pulse_motors.insert(PULSE_MOTOR, points);
    layout.validate().expect("a valid layout");
    layout
}

/// An in-memory host with a transport: a session, and fake hubs that its
/// transport requests reach and whose events come back.
struct Table {
    session: Session,
    air: FakeAir,
    now: Time,
    wake_at: Option<Time>,
    updates: Vec<SessionUpdate>,
    /// A hardware mirror that took every hub status change.
    mirror: HardwareMirror,
    downloaded_hub_names: Vec<String>,
}

impl Table {
    /// The layout open in edit mode, with each of its hubs on the air.
    fn new(layout: Layout) -> Table {
        Table::with_persistent_state(layout, PersistentState::default())
    }

    /// The layout open in edit mode with what an earlier run left, and
    /// each of its hubs on the air.
    fn with_persistent_state(layout: Layout, persistent_state: PersistentState) -> Table {
        let mut air = FakeAir::default();
        for data in layout.hubs.values() {
            air.add_hub(&data.name, FakeHub::default());
        }
        let session = Session::new(layout, persistent_state).with_transport(BTreeSet::new());
        Table {
            session,
            air,
            now: Time::ZERO,
            wake_at: None,
            updates: vec![],
            mirror: HardwareMirror::default(),
            downloaded_hub_names: vec![],
        }
    }

    fn send(&mut self, input: SessionInput) -> Result<SessionReply, SessionRejection> {
        let outcome = self.session.handle_input(self.now, input);
        for request in outcome.transport_requests {
            self.air.handle_request(self.now, request);
        }
        for update in &outcome.updates {
            if let SessionUpdate::HardwareStateChanged(change) = update {
                self.mirror.apply_change(change);
            }
        }
        self.updates.extend(outcome.updates);
        self.downloaded_hub_names
            .extend(outcome.downloaded_hub_names);
        self.wake_at = outcome.wake_at;
        outcome.reply
    }

    /// Lets time pass, delivering everything that falls within it at its
    /// own instant.
    fn run_for(&mut self, duration: Duration) {
        let end = self.now + duration;
        loop {
            let next = [self.wake_at, self.air.next_event_time()]
                .into_iter()
                .flatten()
                .min();
            let Some(next) = next.filter(|next| *next <= end) else {
                break;
            };
            self.now = self.now.max(next);
            let events = self.air.advance_to_time(self.now);
            if events.is_empty() {
                self.send(SessionInput::AdvanceTime).unwrap();
            }
            for event in events {
                self.send(SessionInput::Transport(event)).unwrap();
            }
        }
        self.now = end;
    }

    fn hub_status(&self, hub: HubID) -> HubStatus {
        self.mirror.hub_status(hub)
    }
}

#[test]
fn a_host_without_a_transport_reaches_no_hub_and_begins_no_real_run() {
    let mut session = Session::new(layout(), PersistentState::default());
    let connect = SessionInput::HubCommand(HubCommand::Connect { hub: TRAIN_HUB });
    let outcome = session.handle_input(Time::ZERO, connect);
    assert_eq!(outcome.reply, Err(SessionRejection::NoTransport));
    assert!(outcome.transport_requests.is_empty());
    assert_eq!(session.mode(), SessionMode::Edit);

    // Its runs are virtual, whatever persistent state has.
    assert!(!session.persistent_state().layout_is_virtual_only);
    let outcome = session.handle_input(Time::ZERO, BEGIN);
    assert_eq!(outcome.reply, Ok(SessionReply::Done));
    assert!(outcome.transport_requests.is_empty());
    assert_eq!(session.mode(), VIRTUAL_RUN);
    assert!(!session.persistent_state().layout_is_virtual_only);
}

#[test]
fn a_hub_command_connects_a_hub_in_edit_mode() {
    let mut t = Table::new(layout());
    t.send(SessionInput::HubCommand(HubCommand::Connect {
        hub: SWITCH_HUB,
    }))
    .unwrap();
    t.run_for(secs(15));

    assert_eq!(t.hub_status(SWITCH_HUB), READY);
    assert_eq!(t.hub_status(TRAIN_HUB), HubStatus::DISCONNECTED);
    assert_eq!(t.session.snapshot().hardware_state, t.mirror);
    assert_eq!(t.downloaded_hub_names, ["switch hub"]);
    assert_eq!(t.session.mode(), SessionMode::Edit);
}

#[test]
fn a_real_run_with_nothing_bound_begins_at_once() {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    let mut t = Table::new(f.layout);

    t.send(BEGIN).unwrap();
    assert_eq!(t.session.mode(), REAL_RUN);
    assert!(t.air.requests.is_empty());
}

#[test]
fn a_real_run_waits_in_connecting_mode_until_the_bound_hardware_is_ready() {
    let mut t = Table::new(layout());

    t.send(BEGIN).unwrap();
    assert_eq!(t.updates[0], SessionUpdate::ConnectingBegan);
    assert_eq!(t.session.mode(), SessionMode::Connecting);
    assert_eq!(t.session.snapshot().control_state, None);
    let connecting = HubStatus {
        state: HubState::Scanning,
        failure: None,
    };
    assert_eq!(t.hub_status(TRAIN_HUB), connecting);
    assert_eq!(t.hub_status(SWITCH_HUB), connecting);
    let looked_for: Vec<_> = t.air.requests.iter().map(|(_, r)| r.clone()).collect();
    let find = |hub: &str| TransportRequest::Find {
        hub: hub.to_string(),
    };
    assert_eq!(looked_for, [find("train hub"), find("switch hub")]);

    // Control begins by itself.
    t.run_for(secs(15));
    assert_eq!(t.session.mode(), REAL_RUN);
    assert_eq!(t.hub_status(TRAIN_HUB), READY);
    assert_eq!(t.hub_status(SWITCH_HUB), READY);
    let state = t.session.simulation().unwrap().state().clone();
    let began = SessionUpdate::ControlBegan {
        run: RunKind::Real,
        state: Box::new(state),
    };
    assert_eq!(t.updates.last(), Some(&began));
}

#[test]
fn a_real_run_begins_at_once_when_the_bound_hardware_is_ready() {
    let mut t = Table::new(layout());
    for hub in [TRAIN_HUB, SWITCH_HUB] {
        t.send(SessionInput::HubCommand(HubCommand::Connect { hub }))
            .unwrap();
    }
    t.run_for(secs(15));
    t.updates.clear();

    t.send(BEGIN).unwrap();
    assert_eq!(t.session.mode(), REAL_RUN);
    assert!(matches!(
        t.updates[..],
        [SessionUpdate::ControlBegan { .. }]
    ));
}

#[test]
fn a_virtual_run_waits_for_no_hardware() {
    let mut t = Table::new(layout());
    t.send(SessionInput::SetLayoutVirtualOnly(true)).unwrap();
    let persistent_state = t.session.persistent_state();
    assert!(persistent_state.layout_is_virtual_only);
    let changed = SessionUpdate::PersistentStateChanged(persistent_state);
    assert_eq!(t.updates, [changed]);

    t.send(BEGIN).unwrap();
    assert_eq!(t.session.mode(), VIRTUAL_RUN);
    assert!(t.air.requests.is_empty());

    // The run leaves it as it is, and it is set in edit mode only.
    let real_again = SessionInput::SetLayoutVirtualOnly(false);
    assert_eq!(t.send(real_again), Err(SessionRejection::NotInEditMode));
    t.send(SessionInput::EndControl).unwrap();
    assert!(t.session.persistent_state().layout_is_virtual_only);
}

#[test]
fn connecting_mode_takes_no_edit_and_ends_with_the_command_that_ends_control() {
    let mut t = Table::new(layout());
    t.send(BEGIN).unwrap();
    let persistent_state = t.session.persistent_state();
    t.updates.clear();

    let edit = SessionInput::LayoutCommand(LayoutCommand::Undo);
    for input in [edit, BEGIN] {
        assert_eq!(t.send(input), Err(SessionRejection::InConnectingMode));
    }
    assert_eq!(t.updates, []);

    t.send(SessionInput::EndControl).unwrap();
    assert_eq!(t.updates, [SessionUpdate::ConnectingEnded]);
    assert_eq!(t.session.mode(), SessionMode::Edit);
    assert_eq!(t.session.persistent_state(), persistent_state);

    // The hubs go on to ready, and that begins nothing.
    t.run_for(secs(15));
    assert_eq!(t.hub_status(TRAIN_HUB), READY);
    assert_eq!(t.session.mode(), SessionMode::Edit);
}

#[test]
fn a_hub_that_fails_keeps_the_session_connecting_until_the_user_connects_it() {
    let mut t = Table::new(layout());
    t.air.hub_mut("switch hub").ignores_config = true;

    t.send(BEGIN).unwrap();
    t.run_for(secs(60));
    assert_eq!(t.session.mode(), SessionMode::Connecting);
    assert_eq!(t.hub_status(TRAIN_HUB), READY);
    let failed = HubStatus {
        state: HubState::Disconnected,
        failure: Some(HubFailure {
            hub_state_when_failed: HubState::Configuring,
            reason: HubFailureReason::ConfigurationNotTaken,
        }),
    };
    assert_eq!(t.hub_status(SWITCH_HUB), failed);

    t.air.hub_mut("switch hub").ignores_config = false;
    t.send(SessionInput::HubCommand(HubCommand::Connect {
        hub: SWITCH_HUB,
    }))
    .unwrap();
    t.run_for(secs(15));
    assert_eq!(t.session.mode(), REAL_RUN);
}

#[test]
fn hubs_stay_connected_when_control_ends() {
    let mut t = Table::new(layout());
    t.send(BEGIN).unwrap();
    t.run_for(secs(15));

    t.send(SessionInput::EndControl).unwrap();
    t.run_for(secs(5));
    assert_eq!(t.session.mode(), SessionMode::Edit);
    assert_eq!(t.hub_status(TRAIN_HUB), READY);
    assert_eq!(t.hub_status(SWITCH_HUB), READY);
}

#[test]
fn an_edit_of_a_binding_reaches_the_hub() {
    let mut t = Table::new(layout());
    t.send(SessionInput::HubCommand(HubCommand::Connect {
        hub: SWITCH_HUB,
    }))
    .unwrap();
    t.run_for(secs(15));
    let config_before = t.air.hub("switch hub").config().unwrap().to_vec();
    t.updates.clear();

    let moved = LayoutCommand::SetPulseMotor {
        pulse_motor: PULSE_MOTOR,
        data: Some(pulse_motor(Some(binding(SWITCH_HUB, 'D')))),
    };
    t.send(SessionInput::LayoutCommand(moved)).unwrap();
    t.run_for(secs(2));

    assert_ne!(t.air.hub("switch hub").config().unwrap(), config_before);
    assert_eq!(t.hub_status(SWITCH_HUB), READY, "configured in place");
    let hub_status_changes = t
        .updates
        .iter()
        .filter(|update| matches!(update, SessionUpdate::HardwareStateChanged(_)));
    assert_eq!(hub_status_changes.count(), 0);
}

#[test]
fn a_discovery_tells_of_the_hubs_that_advertise_and_ends_by_itself() {
    let mut t = Table::new(layout());
    t.air.add_hub("Stray hub", FakeHub::default());
    t.send(SessionInput::HubCommand(HubCommand::DiscoverHubs))
        .expect("a discovery");
    assert!(t.mirror.discovery.is_under_way);
    t.run_for(Duration::from_secs(5));
    assert!(t.mirror.discovery.is_under_way);
    let discovered = &t.mirror.discovery.discovered_hub_names;
    assert!(discovered.contains("Stray hub"), "{discovered:?}");
    assert!(discovered.contains("train hub"), "the layout's hubs too");

    t.run_for(Duration::from_secs(6));
    assert!(!t.mirror.discovery.is_under_way);
    assert_eq!(t.mirror, t.session.snapshot().hardware_state);

    // Another discovery adds to what is known and forgets nothing.
    t.air.move_out_of_range(t.now, "Stray hub");
    t.air.add_hub("Late hub", FakeHub::default());
    t.send(SessionInput::HubCommand(HubCommand::DiscoverHubs))
        .expect("a discovery");
    t.run_for(Duration::from_secs(5));
    let discovered = &t.mirror.discovery.discovered_hub_names;
    assert!(discovered.contains("Stray hub") && discovered.contains("Late hub"));
    assert_eq!(t.mirror, t.session.snapshot().hardware_state);
}

const TRAIN: TrainID = TrainID(1);
const TRAIN_HUB_NAME: &str = "train hub";
const SWITCH_HUB_NAME: &str = "switch hub";

impl Table {
    /// The layout in a real run, its bound hardware ready.
    fn in_real_run(layout: Layout) -> Table {
        let mut t = Table::new(layout);
        t.send(BEGIN).unwrap();
        t.run_for(secs(15));
        assert_eq!(t.session.mode(), REAL_RUN);
        t.updates.clear();
        t
    }

    /// Gives the train block `b` of the straight for a destination.
    fn send_train_to_far_block(&mut self) {
        let destination = Destination::for_block(straight_two_blocks().b);
        let command = ControlCommand::SetDestination {
            train: TRAIN,
            destination,
        };
        self.send(SessionInput::ControlCommand(command)).unwrap();
        self.run_for(secs(1));
    }

    /// The sensor on the train hub passes a marker, and the hub reports it.
    fn pass_marker(&mut self) {
        self.air.pass_marker(self.now, TRAIN_HUB_NAME, 1);
        self.run_for(secs(1));
    }

    fn train_stands(&self) -> bool {
        let state = self.session.simulation().expect("control runs").state();
        state.train_state(TRAIN).unwrap().is_standing()
    }

    /// Passes markers until the train has come to a stand.
    fn pass_markers_until_the_train_stands(&mut self) {
        for _ in 0..20 {
            if self.train_stands() {
                return;
            }
            self.pass_marker();
        }
        panic!("the train never came to a stand");
    }

    fn recorded_block(&self) -> LogicalBlockID {
        self.session.persistent_state().trains[&TRAIN]
    }

    /// The duty of the motor on a port of a hub.
    fn motor_duty(&self, hub_name: &str, letter: char) -> i8 {
        self.air.hub(hub_name).motor_duties[Port::from_letter(letter).unwrap().index()]
    }
}

#[test]
fn a_hub_drives_the_train_whose_sensor_is_bound() {
    let mut t = Table::in_real_run(layout());
    assert_eq!(t.motor_duty(TRAIN_HUB_NAME, 'A'), 0);

    t.send_train_to_far_block();
    assert!(t.session.virtual_driver(TRAIN).is_none());
    assert!(t.motor_duty(TRAIN_HUB_NAME, 'A') > 0);

    // The train is where its hub says, however long it takes.
    t.run_for(secs(60));
    assert!(!t.train_stands());
    assert_eq!(t.recorded_block(), aligned_forward(straight_two_blocks().a));

    t.pass_markers_until_the_train_stands();
    assert_eq!(t.recorded_block(), aligned_forward(straight_two_blocks().b));
    assert_eq!(t.motor_duty(TRAIN_HUB_NAME, 'A'), 0);
    assert_eq!(t.session.mode(), REAL_RUN);
}

#[test]
fn a_train_whose_sensor_is_not_bound_is_driven_virtually_in_a_real_run() {
    let mut layout = layout();
    layout
        .trains
        .get_mut(&TRAIN)
        .unwrap()
        .hardware
        .sensor_binding = None;
    let mut t = Table::in_real_run(layout);

    t.send_train_to_far_block();
    assert!(t.session.virtual_driver(TRAIN).is_some());
    t.run_for(secs(60));
    assert!(t.train_stands());
    assert_eq!(t.recorded_block(), aligned_forward(straight_two_blocks().b));
    assert_eq!(t.air.hub(TRAIN_HUB_NAME).motor_duties, [0; 6]);
}

#[test]
fn a_virtual_run_drives_no_hub() {
    let mut t = Table::new(layout());
    for hub in [TRAIN_HUB, SWITCH_HUB] {
        t.send(SessionInput::HubCommand(HubCommand::Connect { hub }))
            .unwrap();
    }
    t.run_for(secs(15));
    t.send(SessionInput::SetLayoutVirtualOnly(true)).unwrap();
    t.send(BEGIN).unwrap();

    t.send_train_to_far_block();
    assert!(t.session.virtual_driver(TRAIN).is_some());
    assert_eq!(t.air.hub(TRAIN_HUB_NAME).motor_duties, [0; 6]);
    t.run_for(secs(60));
    assert!(t.train_stands());
}

#[test]
fn a_motor_on_a_puppet_hub_runs_as_the_pilot_hub_drives() {
    let mut layout = layout();
    let hardware = &mut layout.trains.get_mut(&TRAIN).unwrap().hardware;
    hardware.motors.push(TrainMotor {
        binding: Some(binding(SWITCH_HUB, 'C')),
        inverted: true,
    });
    layout.validate().expect("a valid layout");
    let mut t = Table::in_real_run(layout);

    t.send_train_to_far_block();
    let pilot_duty = t.motor_duty(TRAIN_HUB_NAME, 'A');
    assert!(pilot_duty > 0);
    assert_eq!(t.motor_duty(SWITCH_HUB_NAME, 'C'), -pilot_duty);

    // Marker for marker, to the stand.
    for _ in 0..20 {
        if t.train_stands() {
            break;
        }
        t.pass_marker();
        let pilot_duty = t.motor_duty(TRAIN_HUB_NAME, 'A');
        assert_eq!(t.motor_duty(SWITCH_HUB_NAME, 'C'), -pilot_duty);
    }
    assert!(t.train_stands());
    assert_eq!(t.motor_duty(SWITCH_HUB_NAME, 'C'), 0);
}

const ENDING_REAL_RUN: SessionMode = SessionMode::Control {
    run: RunKind::Real,
    ends_once_trains_stand: true,
};

#[test]
fn ending_control_while_a_hub_drives_a_train_stops_the_trains_and_ends_once_they_stand() {
    let mut t = Table::in_real_run(layout());
    t.send_train_to_far_block();
    t.updates.clear();

    assert_eq!(t.send(SessionInput::EndControl), Ok(SessionReply::Done));
    assert_eq!(t.session.mode(), ENDING_REAL_RUN);
    assert!(
        t.updates
            .contains(&SessionUpdate::ControlEndsOnceTrainsStand(true))
    );
    assert!(t.session.simulation().unwrap().plan(TRAIN).is_none());
    assert!(
        t.motor_duty(TRAIN_HUB_NAME, 'A') > 0,
        "the leg is driven on"
    );

    // Nothing sends a train on, and asking again changes nothing.
    let destination = Destination::for_block(straight_two_blocks().a);
    let send_on = ControlCommand::SetDestination {
        train: TRAIN,
        destination,
    };
    let ending = Err(SessionRejection::ControlIsEnding);
    assert_eq!(t.send(SessionInput::ControlCommand(send_on)), ending);
    assert_eq!(t.send(SessionInput::EndControl), Ok(SessionReply::Done));
    assert_eq!(t.session.mode(), ENDING_REAL_RUN);

    // Control ends by itself as the train comes to a stand.
    for _ in 0..20 {
        if t.session.mode() == SessionMode::Edit {
            break;
        }
        t.pass_marker();
    }
    assert_eq!(t.session.mode(), SessionMode::Edit);
    assert!(t.updates.contains(&SessionUpdate::ControlEnded));
    assert_eq!(t.recorded_block(), aligned_forward(straight_two_blocks().b));
    assert!(t.session.persistent_state().notices.is_empty());
}

#[test]
fn control_that_is_ending_goes_on_when_control_is_asked_for_again() {
    let mut t = Table::in_real_run(layout());
    t.send_train_to_far_block();
    t.send(SessionInput::EndControl).unwrap();
    t.updates.clear();

    assert_eq!(t.send(BEGIN), Ok(SessionReply::Done));
    assert_eq!(t.session.mode(), REAL_RUN);
    assert_eq!(
        t.updates,
        [SessionUpdate::ControlEndsOnceTrainsStand(false)]
    );
    t.pass_markers_until_the_train_stands();
    assert_eq!(t.session.mode(), REAL_RUN);
    assert_eq!(t.send(BEGIN), Err(SessionRejection::AlreadyInControlMode));
}

#[test]
fn a_fault_is_an_emergency_stop_and_the_next_run_begins_without_it() {
    let mut t = Table::in_real_run(layout());

    // A marker with no leg to drive: the train was moved by hand.
    t.pass_marker();
    assert_eq!(t.session.mode(), SessionMode::Edit);
    let persistent_state = t.session.persistent_state();
    let ended = [
        SessionUpdate::ControlEnded,
        SessionUpdate::PersistentStateChanged(persistent_state),
    ];
    assert_eq!(t.updates, ended);
    assert_eq!(t.hub_status(TRAIN_HUB), READY, "the hub stays connected");

    t.send(BEGIN).unwrap();
    t.run_for(secs(5));
    assert_eq!(t.session.mode(), REAL_RUN, "a new epoch cleared the fault");
    t.send_train_to_far_block();
    assert!(t.motor_duty(TRAIN_HUB_NAME, 'A') > 0);
}

#[test]
fn a_marker_passed_outside_a_run_stops_nothing() {
    let mut t = Table::new(layout());
    for hub in [TRAIN_HUB, SWITCH_HUB] {
        t.send(SessionInput::HubCommand(HubCommand::Connect { hub }))
            .unwrap();
    }
    t.run_for(secs(15));
    t.pass_marker();
    assert_eq!(t.session.mode(), SessionMode::Edit);

    t.send(BEGIN).unwrap();
    t.run_for(secs(5));
    assert_eq!(t.session.mode(), REAL_RUN);
    t.send_train_to_far_block();
    assert!(t.motor_duty(TRAIN_HUB_NAME, 'A') > 0);
}

#[test]
fn a_lost_hub_is_an_emergency_stop_that_leaves_the_train_where_it_was_last_known() {
    let mut t = Table::in_real_run(layout());
    t.send_train_to_far_block();
    assert!(t.motor_duty(TRAIN_HUB_NAME, 'A') > 0);

    t.air.power_off(t.now, SWITCH_HUB_NAME);
    t.run_for(secs(2));
    assert_eq!(t.session.mode(), SessionMode::Edit);
    assert!(t.updates.contains(&SessionUpdate::ControlEnded));
    assert_eq!(
        t.motor_duty(TRAIN_HUB_NAME, 'A'),
        0,
        "the train was stopped"
    );
    assert_eq!(t.recorded_block(), aligned_forward(straight_two_blocks().a));
    assert_eq!(t.hub_status(TRAIN_HUB), READY);
    assert_eq!(t.hub_status(SWITCH_HUB).state, HubState::Disconnected);
}

#[test]
fn a_fake_train_that_rolls_by_itself_arrives() {
    let mut t = Table::new(layout());
    t.air.hub_mut(TRAIN_HUB_NAME).marker_pass_interval = Some(secs(2));
    t.send(BEGIN).unwrap();
    t.run_for(secs(15));

    t.send_train_to_far_block();
    t.run_for(secs(30));
    assert_eq!(t.session.mode(), REAL_RUN);
    assert!(t.train_stands());
    assert_eq!(t.recorded_block(), aligned_forward(straight_two_blocks().b));
}

#[test]
fn an_emergency_stop_on_request_stops_a_moving_train_and_ends_control() {
    let mut t = Table::in_real_run(layout());
    assert_eq!(t.send(SessionInput::EmergencyStop), Ok(SessionReply::Done));
    assert_eq!(t.session.mode(), SessionMode::Edit);
    let not_in_control = Err(SessionRejection::NotInControlMode);
    assert_eq!(t.send(SessionInput::EmergencyStop), not_in_control);

    t.send(BEGIN).unwrap();
    t.send_train_to_far_block();
    assert!(t.motor_duty(TRAIN_HUB_NAME, 'A') > 0);
    t.updates.clear();

    t.send(SessionInput::EmergencyStop).unwrap();
    assert_eq!(t.session.mode(), SessionMode::Edit);
    assert_eq!(t.updates[0], SessionUpdate::ControlEnded);
    assert_eq!(t.recorded_block(), aligned_forward(straight_two_blocks().a));
    t.run_for(secs(1));
    assert_eq!(t.motor_duty(TRAIN_HUB_NAME, 'A'), 0);
    assert_eq!(t.hub_status(TRAIN_HUB), READY);
}

const POSITION_UNVERIFIED: Notice = Notice::TrainPositionUnverified { train: TRAIN };

#[test]
fn an_emergency_stop_leaves_notices_that_stand_in_edit_mode_and_in_the_next_run() {
    let mut t = Table::in_real_run(layout());

    // A marker with no leg to drive: the fault lies with the standing train.
    t.pass_marker();
    assert_eq!(t.session.mode(), SessionMode::Edit);
    let stopped = Notice::EmergencyStop {
        cause: EmergencyStopCause::TrainFaulted {
            train: TRAIN,
            fault: DriverFault::UnexpectedMarker,
        },
    };
    let notices = BTreeSet::from([stopped, POSITION_UNVERIFIED]);
    assert_eq!(t.session.persistent_state().notices, notices);

    // One is dismissed in edit mode, the other stands into the next run.
    let dismiss = SessionInput::DismissNotice { notice: stopped };
    t.send(dismiss.clone()).unwrap();
    let unknown = ControlCommandError::UnknownNotice(stopped);
    let rejected = Err(SessionRejection::ControlCommandRejected(unknown));
    assert_eq!(t.send(dismiss), rejected);

    t.send(BEGIN).unwrap();
    t.run_for(secs(5));
    assert_eq!(t.session.mode(), REAL_RUN);
    let standing = BTreeSet::from([POSITION_UNVERIFIED]);
    assert_eq!(t.session.simulation().unwrap().state().notices, standing);

    // Dismissed in the run, it is gone from persistent state too.
    let dismiss = ControlCommand::DismissNotice {
        notice: POSITION_UNVERIFIED,
    };
    t.send(SessionInput::ControlCommand(dismiss)).unwrap();
    assert!(t.session.persistent_state().notices.is_empty());
    t.send(SessionInput::EndControl).unwrap();
    assert!(t.session.persistent_state().notices.is_empty());
}

#[test]
fn a_lost_hub_leaves_its_notice_and_one_for_each_train_a_hub_was_driving() {
    let mut t = Table::in_real_run(layout());
    t.air.power_off(t.now, SWITCH_HUB_NAME);
    t.run_for(secs(2));
    let lost = Notice::EmergencyStop {
        cause: EmergencyStopCause::HardwareLost,
    };
    assert_eq!(t.session.persistent_state().notices, BTreeSet::from([lost]));

    // Again, with the train under way.
    t.air.power_on(t.now, SWITCH_HUB_NAME);
    t.send(BEGIN).unwrap();
    t.run_for(secs(15));
    assert_eq!(t.session.mode(), REAL_RUN);
    t.send_train_to_far_block();
    t.air.power_off(t.now, SWITCH_HUB_NAME);
    t.run_for(secs(2));
    let notices = BTreeSet::from([lost, POSITION_UNVERIFIED]);
    assert_eq!(t.session.persistent_state().notices, notices);
}

#[test]
fn an_emergency_stop_on_request_leaves_a_notice_only_for_a_train_a_hub_was_driving() {
    let mut t = Table::in_real_run(layout());
    t.send(SessionInput::EmergencyStop).unwrap();
    assert!(t.session.persistent_state().notices.is_empty());

    t.send(BEGIN).unwrap();
    t.send_train_to_far_block();
    t.send(SessionInput::EmergencyStop).unwrap();
    let notices = BTreeSet::from([POSITION_UNVERIFIED]);
    assert_eq!(t.session.persistent_state().notices, notices);

    // Saying where the train stands verifies its position.
    let block = aligned_forward(straight_two_blocks().b);
    t.send(SessionInput::RelocateTrain {
        train: TRAIN,
        block,
    })
    .unwrap();
    assert!(t.session.persistent_state().notices.is_empty());
}

#[test]
fn relocating_a_train_in_control_mode_verifies_its_position() {
    let mut t = Table::in_real_run(layout());
    t.send_train_to_far_block();
    t.send(SessionInput::EmergencyStop).unwrap();
    t.send(BEGIN).unwrap();
    assert_eq!(t.session.mode(), REAL_RUN);

    let block = aligned_forward(straight_two_blocks().b);
    let relocate = ControlCommand::RelocateTrain {
        train: TRAIN,
        block,
    };
    t.send(SessionInput::ControlCommand(relocate)).unwrap();
    assert!(t.session.simulation().unwrap().state().notices.is_empty());
    assert!(t.session.persistent_state().notices.is_empty());
}

#[test]
fn a_virtual_run_that_is_stopped_leaves_no_notice() {
    let mut t = Table::new(layout());
    t.send(SessionInput::SetLayoutVirtualOnly(true)).unwrap();
    t.send(BEGIN).unwrap();
    t.send_train_to_far_block();
    t.send(SessionInput::EmergencyStop).unwrap();
    assert_eq!(t.session.mode(), SessionMode::Edit);
    assert!(t.session.persistent_state().notices.is_empty());
}

/// The oval with siding, no train on it, with a pulse motor for each of
/// its switches, the one of the switch at the siding's west end on port A
/// of the switch hub. With it that switch and its branches, which its
/// pulse motor's states A and B set.
fn layout_with_a_switch() -> (Layout, SwitchID, [TrackConnectionID; 2]) {
    let mut layout = oval_with_siding().layout;
    pulse_motor_for_each_switch(&mut layout);
    let name = SWITCH_HUB_NAME.to_string();
    layout.hubs.insert(SWITCH_HUB, HubData { name });
    let switch = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let pulse_motor = layout.switches[&switch].pulse_motor_slots[0].unwrap();
    layout.pulse_motors.get_mut(&pulse_motor).unwrap().binding = Some(binding(SWITCH_HUB, 'A'));
    layout.validate().expect("a valid layout");
    let branches = layout.branches(switch);
    (layout, switch, [branches[0], branches[1]])
}

fn set_switch(switch: SwitchID, position: TrackConnectionID) -> SessionInput {
    SessionInput::ControlCommand(ControlCommand::SetSwitch { switch, position })
}

/// The strength of a pulse of the test pulse motors, toward state A.
const PULSE: i8 = 80;

#[test]
fn a_switch_set_in_a_real_run_pulses_its_bound_pulse_motor() {
    let (layout, switch, [at_a, at_b]) = layout_with_a_switch();
    let mut t = Table::in_real_run(layout);
    // Nothing is known of the pulse motor, so the hub is told nothing.
    assert!(t.air.hub(SWITCH_HUB_NAME).pulses.is_empty());

    t.send(set_switch(switch, at_b)).unwrap();
    t.run_for(secs(1));
    assert_eq!(t.air.hub(SWITCH_HUB_NAME).pulses, [(0, -PULSE)]);
    t.send(set_switch(switch, at_a)).unwrap();
    t.run_for(secs(1));
    assert_eq!(t.air.hub(SWITCH_HUB_NAME).pulses, [(0, -PULSE), (0, PULSE)]);

    // Control ends and begins again with the pulse motor as it was.
    t.send(SessionInput::EndControl).unwrap();
    t.send(BEGIN).unwrap();
    t.run_for(secs(1));
    assert_eq!(t.session.mode(), REAL_RUN);
    assert_eq!(t.air.hub(SWITCH_HUB_NAME).pulses.len(), 2);
}

#[test]
fn a_real_run_begins_by_putting_each_pulse_motor_in_its_recorded_state() {
    let (layout, switch, [_, at_b]) = layout_with_a_switch();
    let pulse_motor = layout.switches[&switch].pulse_motor_slots[0].unwrap();
    let recorded = PersistentState {
        pulse_motors: [(pulse_motor, PulseState::B)].into(),
        ..PersistentState::default()
    };
    let mut t = Table::with_persistent_state(layout, recorded);
    t.run_for(secs(15));
    assert!(t.air.requests.is_empty(), "edit mode tells a hub nothing");

    t.send(BEGIN).unwrap();
    t.run_for(secs(15));
    assert_eq!(t.session.mode(), REAL_RUN);
    assert_eq!(t.air.hub(SWITCH_HUB_NAME).pulses, [(0, -PULSE)]);
    let simulation = t.session.simulation().unwrap();
    assert_eq!(simulation.switch_position(switch), Some(at_b));
}

#[test]
fn a_switch_set_in_a_virtual_run_pulses_nothing_until_a_real_run_begins() {
    let (layout, switch, [_, at_b]) = layout_with_a_switch();
    let mut t = Table::new(layout);
    t.send(SessionInput::HubCommand(HubCommand::Connect {
        hub: SWITCH_HUB,
    }))
    .unwrap();
    t.run_for(secs(15));
    assert_eq!(t.hub_status(SWITCH_HUB), READY);
    t.send(SessionInput::SetLayoutVirtualOnly(true)).unwrap();
    t.send(BEGIN).unwrap();
    t.send(set_switch(switch, at_b)).unwrap();
    t.run_for(secs(1));
    assert!(t.air.hub(SWITCH_HUB_NAME).pulses.is_empty());

    // The hardware follows the simulation once a run drives it.
    t.send(SessionInput::EndControl).unwrap();
    t.send(SessionInput::SetLayoutVirtualOnly(false)).unwrap();
    t.send(BEGIN).unwrap();
    t.run_for(secs(1));
    assert_eq!(t.session.mode(), REAL_RUN);
    assert_eq!(t.air.hub(SWITCH_HUB_NAME).pulses, [(0, -PULSE)]);
}

#[test]
fn a_hub_prepared_again_between_runs_pulses_nothing_until_a_real_run_begins() {
    let (layout, switch, [_, at_b]) = layout_with_a_switch();
    let mut t = Table::in_real_run(layout);
    t.send(set_switch(switch, at_b)).unwrap();
    t.run_for(secs(1));
    assert_eq!(t.air.hub(SWITCH_HUB_NAME).pulses, [(0, -PULSE)]);
    t.send(SessionInput::EndControl).unwrap();

    // The hub is gone and back: its program starts anew, having pulsed
    // nothing, and in edit mode is told no state.
    t.air.power_off(t.now, SWITCH_HUB_NAME);
    t.run_for(secs(5));
    t.air.power_on(t.now, SWITCH_HUB_NAME);
    t.send(SessionInput::HubCommand(HubCommand::Connect {
        hub: SWITCH_HUB,
    }))
    .unwrap();
    t.run_for(secs(15));
    assert_eq!(t.hub_status(SWITCH_HUB), READY);
    assert_eq!(t.air.hub(SWITCH_HUB_NAME).pulses.len(), 1);

    // The run that begins puts the pulse motor in its recorded state.
    t.send(BEGIN).unwrap();
    t.run_for(secs(1));
    assert_eq!(t.session.mode(), REAL_RUN);
    assert_eq!(
        t.air.hub(SWITCH_HUB_NAME).pulses,
        [(0, -PULSE), (0, -PULSE)]
    );
}
