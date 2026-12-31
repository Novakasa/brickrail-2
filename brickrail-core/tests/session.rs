//! The session at its boundary: inputs with a time in, updates and a reply
//! out.

use brickrail_core::editing::LayoutCommand;
use brickrail_core::layout::Layout;
use brickrail_core::layout::destination::Destination;
use brickrail_core::layout::strategy::{Strategy, StrategyPolicy};
use brickrail_core::persistent::PersistentState;
use brickrail_core::primitives::*;
use brickrail_core::session::{
    RunKind, Session, SessionInput, SessionOutcome, SessionRejection, SessionReply, SessionUpdate,
};
use brickrail_core::simulation::{ControlCommand, LayoutChangeRefusal, StateEvent};
use brickrail_core::testing::*;
use brickrail_core::time::{Duration, Time};

fn at(seconds: u64) -> Time {
    Time::from_millis(seconds * 1000)
}

fn open(layout: Layout) -> Session {
    Session::new(layout, PersistentState::default())
}

fn begin(session: &mut Session, now: Time) -> SessionOutcome {
    let outcome = session.handle_input(now, SessionInput::BeginControl);
    assert_eq!(outcome.reply, Ok(SessionReply::Done));
    outcome
}

fn events(outcome: &SessionOutcome) -> Vec<StateEvent> {
    outcome
        .updates
        .iter()
        .filter_map(|update| match update {
            SessionUpdate::StateEvents(events) => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The straight with its train at home in block `a`.
fn straight() -> StraightTwoBlocks {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    f
}

fn send(session: &mut Session, now: Time, train: TrainID, block: BlockID) -> SessionOutcome {
    let outcome = session.handle_input(
        now,
        SessionInput::ControlCommand(ControlCommand::SetDestination {
            train,
            destination: Destination::for_block(block),
        }),
    );
    assert_eq!(outcome.reply, Ok(SessionReply::Done));
    outcome
}

#[test]
fn control_inputs_wait_for_control_mode() {
    let f = straight();
    let mut session = open(f.layout);
    let command = SessionInput::ControlCommand(ControlCommand::ClearDestination { train: f.train });
    for input in [command, SessionInput::EndControl] {
        let outcome = session.handle_input(at(0), input);
        assert_eq!(outcome.reply, Err(SessionRejection::NotInControlMode));
        assert!(outcome.updates.is_empty());
    }
    assert_eq!(session.snapshot().control_state, None);

    let outcome = begin(&mut session, at(0));
    let state = session.simulation().unwrap().state().clone();
    assert_eq!(
        outcome.updates,
        vec![SessionUpdate::ControlBegan {
            run: RunKind::Virtual,
            state: Box::new(state.clone())
        }]
    );
    assert_eq!(session.snapshot().control_state, Some(state));
    assert_eq!(
        session
            .handle_input(at(0), SessionInput::BeginControl)
            .reply,
        Err(SessionRejection::AlreadyInControlMode)
    );
}

#[test]
fn control_that_ends_leaves_a_driving_train_where_its_committed_legs_end() {
    let f = straight();
    let mut session = open(f.layout);
    begin(&mut session, at(0));
    send(&mut session, at(0), f.train, f.b);

    let state = session.simulation().unwrap().state().clone();
    let train = state.train_state(f.train).unwrap();
    assert!(!train.is_standing());
    let goal = train.plan_root();
    assert_eq!(goal.block, f.b);

    let outcome = session.handle_input(at(1), SessionInput::EndControl);
    assert_eq!(outcome.reply, Ok(SessionReply::Done));
    assert!(outcome.persistent_state_changed);
    assert_eq!(
        session.persistent_state().trains.get(&f.train).copied(),
        Some(goal)
    );
    // Edit mode has no control state: it is told what was recorded.
    let recorded = SessionUpdate::PersistentStateChanged(session.persistent_state());
    assert!(
        outcome
            .updates
            .ends_with(&[SessionUpdate::ControlEnded, recorded])
    );
    assert!(!session.is_in_control_mode());
    assert!(outcome.virtual_marker_hit_errors.is_empty());
}

#[test]
fn a_train_is_relocated_in_edit_mode_by_a_change_to_persistent_state_alone() {
    let f = straight();
    let mut session = open(f.layout);
    let to_b = SessionInput::RelocateTrain {
        train: f.train,
        block: aligned_forward(f.b),
    };

    let outcome = session.handle_input(at(0), to_b.clone());
    assert_eq!(outcome.reply, Ok(SessionReply::Done));
    assert!(outcome.persistent_state_changed);
    assert_eq!(
        session.persistent_state().trains[&f.train],
        aligned_forward(f.b)
    );
    assert_eq!(
        outcome.updates,
        [SessionUpdate::PersistentStateChanged(
            session.persistent_state()
        )]
    );
    assert_eq!(
        session.snapshot().persistent_state,
        session.persistent_state()
    );
    assert!(!session.has_unsaved_changes(), "the layout is as it was");

    // What control would refuse is refused: a train that is not placed.
    let nobody = SessionInput::RelocateTrain {
        train: TrainID(99),
        block: aligned_forward(f.a),
    };
    let outcome = session.handle_input(at(1), nobody);
    assert!(matches!(
        outcome.reply,
        Err(SessionRejection::ControlCommandRejected(_))
    ));
    assert!(!outcome.persistent_state_changed);

    // Control begins with the train where it was put, and has its own
    // command for moving it.
    begin(&mut session, at(2));
    let simulation = session.simulation().unwrap();
    assert_eq!(
        simulation
            .state()
            .train_state(f.train)
            .unwrap()
            .position_block(),
        aligned_forward(f.b)
    );
    assert_eq!(
        session.handle_input(at(3), to_b).reply,
        Err(SessionRejection::NotInEditMode)
    );
}

#[test]
fn trains_are_found_where_the_last_run_left_them() {
    let f = straight();
    let mut session = open(f.layout);
    let outcome = begin(&mut session, at(0));
    assert!(outcome.persistent_state_changed);
    assert_eq!(
        session.persistent_state().trains[&f.train],
        aligned_forward(f.a)
    );

    send(&mut session, at(0), f.train, f.b);
    let outcome = session.handle_input(at(60), SessionInput::AdvanceTime);
    assert!(outcome.persistent_state_changed);
    assert_eq!(
        session.persistent_state().trains[&f.train],
        aligned_forward(f.b)
    );
    assert!(
        !session
            .handle_input(at(61), SessionInput::AdvanceTime)
            .persistent_state_changed
    );

    // Edit mode keeps the record, and control begins from it.
    session
        .handle_input(at(62), SessionInput::EndControl)
        .reply
        .unwrap();
    assert_eq!(
        session.persistent_state().trains[&f.train],
        aligned_forward(f.b)
    );
    begin(&mut session, at(70));
    let simulation = session.simulation().unwrap();
    assert_eq!(
        simulation
            .state()
            .train_state(f.train)
            .unwrap()
            .position_block(),
        aligned_forward(f.b)
    );
}

#[test]
fn switches_are_found_as_the_last_run_left_them() {
    let mut f = oval_with_siding();
    pulse_motor_for_each_switch(&mut f.layout);
    let switch = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let branches = f.layout.branches(switch);
    let pulse_motor = f.layout.switches[&switch].pulse_motor_slots[0].unwrap();
    let mut session = open(f.layout);
    begin(&mut session, at(0));
    let outcome = session.handle_input(
        at(0),
        SessionInput::ControlCommand(ControlCommand::SetSwitch {
            switch,
            position: branches[1],
        }),
    );
    assert!(outcome.persistent_state_changed);
    let recorded = session.persistent_state().pulse_motors;
    assert_eq!(recorded, [(pulse_motor, PulseState::B)].into());

    session
        .handle_input(at(1), SessionInput::EndControl)
        .reply
        .unwrap();
    begin(&mut session, at(2));
    let simulation = session.simulation().unwrap();
    assert_eq!(simulation.switch_position(switch), Some(branches[1]));
}

#[test]
fn a_recorded_state_of_a_pulse_motor_that_is_gone_is_ignored() {
    let mut f = oval_with_siding();
    pulse_motor_for_each_switch(&mut f.layout);
    let switch = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let persistent = PersistentState {
        pulse_motors: [(PulseMotorID(99), PulseState::B)].into(),
        ..PersistentState::default()
    };
    let mut session = Session::new(f.layout, persistent);
    begin(&mut session, at(0));
    let simulation = session.simulation().unwrap();
    // Nothing is recorded for the switch's own pulse motor: it is unknown.
    assert_eq!(simulation.switch_position(switch), None);
    assert!(session.persistent_state().pulse_motors.is_empty());
}

/// A train circling the oval on a schedule with a dwell at each stop.
fn circling() -> (Session, TrainID) {
    let mut f = oval();
    let top = destination(&mut f.layout, 1, Destination::for_block(f.top));
    let bottom = destination(&mut f.layout, 2, Destination::for_block(f.bottom));
    let schedule = Strategy {
        name: "schedule".to_string(),
        policy: StrategyPolicy::Schedule {
            destinations: vec![top, bottom],
            dwell: Duration::from_millis(1700),
        },
    };
    let s = strategy(&mut f.layout, 1, schedule);
    assign(&mut f.layout, f.train_1, s);
    home(&mut f.layout, f.train_1, aligned(f.bottom));
    let mut session = open(f.layout);
    begin(&mut session, at(0));
    let start = SessionInput::ControlCommand(ControlCommand::StartStrategy { train: f.train_1 });
    session.handle_input(at(0), start).reply.unwrap();
    (session, f.train_1)
}

#[test]
fn how_often_the_host_calls_changes_nothing() {
    let end = at(120);
    let run = |step: u64| {
        let (mut session, _) = circling();
        let mut seen = Vec::new();
        let mut now = Time::ZERO;
        while now < end {
            now = (now + Duration::from_millis(step)).min(end);
            let outcome = session.handle_input(now, SessionInput::AdvanceTime);
            assert!(outcome.virtual_marker_hit_errors.is_empty());
            seen.extend(events(&outcome));
        }
        (seen, session.snapshot())
    };
    let at_once = run(120_000);
    assert!(at_once.0.len() > 50, "the train went round a few times");
    for step in [7, 16, 1000, 2999] {
        assert_eq!(run(step), at_once, "stepping by {step} ms");
    }
}

#[test]
fn the_session_asks_to_be_woken_at_the_next_happening() {
    let (mut session, train) = circling();
    let mut now = Time::ZERO;
    let mut happenings = 0;
    // Called only when it asked, the session never wakes for nothing.
    while happenings < 40 {
        let wake = session.handle_input(now, SessionInput::AdvanceTime).wake_at;
        now = wake.expect("a running strategy always has a next happening");
        let outcome = session.handle_input(now, SessionInput::AdvanceTime);
        assert!(!events(&outcome).is_empty(), "woken at {now:?} for nothing");
        happenings += 1;
    }
    assert!(session.virtual_driver(train).is_some());
}

#[test]
fn an_edit_in_control_mode_passes_the_simulation_first() {
    let f = straight();
    let mut session = open(f.layout);
    begin(&mut session, at(0));
    send(&mut session, at(0), f.train, f.b);

    // A track change is refused; the time that passed still shows.
    let remove = SessionInput::LayoutCommand(LayoutCommand::RemoveTracks(vec![ew(5, 0)]));
    let outcome = session.handle_input(at(6), remove.clone());
    assert!(matches!(
        outcome.reply,
        Err(SessionRejection::LayoutChangeRefused(
            LayoutChangeRefusal::StructuralChange(_)
        ))
    ));
    assert!(!events(&outcome).is_empty());
    assert!(session.layout().tracks.contains(&ew(5, 0)));

    // A train change is taken: changes first, then what the simulation
    // made of them.
    let rename = SessionInput::LayoutCommand(LayoutCommand::SetTrain {
        train: f.train,
        data: Some(brickrail_core::layout::train::TrainData {
            name: "green".to_string(),
            ..session.layout().trains[&f.train].clone()
        }),
    });
    let outcome = session.handle_input(at(6), rename);
    assert!(matches!(outcome.reply, Ok(SessionReply::LayoutEdited(_))));
    assert!(matches!(
        outcome.updates[..],
        [SessionUpdate::LayoutChanges(_)]
    ));
    let simulation = session.simulation().unwrap();
    assert_eq!(simulation.layout().trains[&f.train].name, "green");

    // In edit mode the same track change goes through.
    session
        .handle_input(at(60), SessionInput::EndControl)
        .reply
        .unwrap();
    let outcome = session.handle_input(at(60), remove);
    assert!(matches!(outcome.reply, Ok(SessionReply::LayoutEdited(_))));
}
