//! Control state as a renderer draws it, and the switches a committed leg
//! sets.

use brickrail_core::control_view::LegEnd;
use brickrail_core::geometry::{Point, track_centre};
use brickrail_core::interaction::Handle;
use brickrail_core::layout::destination::Destination;
use brickrail_core::persistent::PersistentState;
use brickrail_core::primitives::*;
use brickrail_core::simulation::{ControlCommand, SimulationState};
use brickrail_core::testing::*;
use brickrail_core::time::Duration;

fn centre(track: TrackID) -> Point {
    track_centre(track).into()
}

/// The tracks a chain of connections passes, in the order it passes them.
fn tracks(chain: &[TrackConnectionID]) -> Vec<TrackID> {
    let Some(first) = chain.first() else {
        return Vec::new();
    };
    // The chain begins with the track of its first connection that the
    // second does not have.
    let shared = chain
        .get(1)
        .is_some_and(|next| next.other(first.track_a.track).is_some());
    let mut at = if shared {
        first.track_b.track
    } else {
        first.track_a.track
    };
    let mut passed = vec![at];
    for conn in chain {
        at = conn.other(at).expect("a chain").track;
        passed.push(at);
    }
    passed
}

fn along(from: i32, to: i32) -> Vec<TrackID> {
    if from <= to {
        (from..=to).map(|x| ew(x, 0)).collect()
    } else {
        (to..=from).rev().map(|x| ew(x, 0)).collect()
    }
}

fn go_to(h: &mut Harness, train: TrainID, block: BlockID) {
    h.command(ControlCommand::SetDestination {
        train,
        destination: Destination::for_block(block),
    })
    .unwrap();
}

fn arrive(h: &mut Harness, train: TrainID) {
    let arrived = h.run_until(Duration::from_millis(100), 10_000, |h| {
        h.train(train).is_standing() && h.simulation().plan(train).is_none()
    });
    assert!(arrived);
    h.check_invariants();
}

#[test]
fn a_train_is_in_its_block_while_it_stands_and_between_two_markers_while_it_drives() {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    let mut h = Harness::new(f.layout);
    let view = |h: &Harness| h.simulation().layout().control_view(h.simulation().state());

    let standing = view(&h).trains.remove(0);
    assert!(!standing.driving);
    assert_eq!(standing.leg_to, None);
    assert_eq!(standing.speed, None);
    // It is in all of block a, tracks 0 to 2, its sensor past the marker on
    // track 2, and awaits no marker.
    assert_eq!(tracks(&standing.stretch), along(0, 2));
    assert_eq!(standing.passed, Some(centre(ew(2, 0))));
    let sensor = standing.sensor.unwrap();
    assert!(sensor[0] > 2.0 && sensor[1] == 0.0);
    assert_eq!(standing.awaited, None);
    assert!(standing.route.is_empty(), "it has no way to go");
    assert_eq!(standing.held.len(), 2, "the two connections of block a");
    // Its symbol is in the middle of a's panel, which lies above tracks 0
    // to 2, its sensor toward the east end of block a, where it stopped.
    let (sensor, rear) = (
        standing.in_panel[0],
        standing.in_panel[standing.in_panel.len() - 1],
    );
    assert!((sensor[0] - 1.18).abs() < 1e-4 && (rear[0] - 0.82).abs() < 1e-4);
    assert!(sensor[1] > 0.0 && (rear[1] - sensor[1]).abs() < 1e-4);
    assert!(standing.leg_panels.is_empty(), "it is on no leg");

    // The leg's markers are on tracks 2, 7 and 9.
    go_to(&mut h, f.train, f.b);
    let leaving = view(&h).trains.remove(0);
    assert!(leaving.driving);
    assert_eq!(leaving.leg_to.map(|to| to.block), Some(f.b));
    // Three markers and no leg after this one: it leaves at cruise speed
    // and is slow from the second marker on, entering the block it stops in.
    assert_eq!(leaving.speed, Some(TrainSpeed::Cruise));
    assert_eq!(leaving.destination, Some([(f.b, None)].into()));
    assert_eq!(
        leaving.destination_source, None,
        "it was sent there directly"
    );
    // Either end of block b will do: it has a place at both ends of b's
    // panel, which lies above tracks 7 to 9.
    let [west, east] = leaving.goals[..] else {
        panic!("two places: {:?}", leaving.goals);
    };
    assert!((west[0] - 7.55).abs() < 1e-4 && west[1] > 0.0);
    assert!((east[0] - 8.45).abs() < 1e-4 && east[1] > 0.0);
    assert_eq!(tracks(&leaving.stretch), along(2, 7));
    assert_eq!(leaving.passed, Some(centre(ew(2, 0))));
    // The sensor is marked past the marker it passed last, the way it drives.
    assert!(leaving.sensor.unwrap()[0] > 2.0);
    assert_eq!(leaving.awaited, Some(centre(ew(7, 0))));
    // The symbol it will have at the end of its leg is in the middle of b's
    // panel, its sensor toward the east end, where it will stop.
    let [ref end] = leaving.leg_panels[..] else {
        panic!("one leg: {:?}", leaving.leg_panels);
    };
    assert_eq!(end.facing, Facing::Forward);
    assert_eq!(end.leg_end, LegEnd::Stops, "no leg follows");
    let (sensor, rear) = (end.line[0], end.line[end.line.len() - 1]);
    assert!((sensor[0] - 8.18).abs() < 1e-4 && (rear[0] - 7.82).abs() < 1e-4);
    assert_eq!(leaving.held.len(), 9, "the whole straight");
    // Its route is all of the leg from that marker on, and block a behind
    // it, which it still holds: in travel order, a line for each connection.
    assert_eq!(leaving.route.len(), 9);
    assert_eq!(leaving.route[0].first(), Some(&centre(ew(0, 0))));
    assert_eq!(leaving.route[8].last(), Some(&centre(ew(9, 0))));
    assert_eq!(leaving.route_behind, 2, "the two lines up to the marker");
    assert_eq!(
        leaving.route_awaited, 7,
        "the lines up to the one it awaits"
    );
    // The train is pointed at by its symbol in the panel of the block it is
    // in, not by the rail, and still by its home.
    let picked = |h: &Harness, x: f32, y: f32| {
        let (layout, state) = (h.simulation().layout(), h.simulation().state());
        layout.pick_handles_in_state(state, &[], glam::Vec2::new(x, y), 0, 0.0)
    };
    assert_eq!(picked(&h, 1.0, 0.27)[0], Handle::Symbol(f.train));
    // And by the symbol it will have, in the panel of the block its leg
    // ends in.
    assert_eq!(picked(&h, 8.0, 0.27)[0], Handle::Symbol(f.train));
    assert!(!picked(&h, 5.0, 0.0).contains(&Handle::Symbol(f.train)));
    let home = h
        .simulation()
        .layout()
        .pick_handles_at(glam::Vec2::new(1.0, 0.0), 0, 1.0);
    assert!(home.contains(&Handle::HomeRing(f.train)));

    h.advance_by(Duration::from_secs(4));
    let entering = view(&h).trains.remove(0);
    assert_eq!(tracks(&entering.stretch), along(7, 9));
    assert_eq!(entering.awaited, Some(centre(ew(9, 0))));
    // It holds the whole straight until it arrives: its route is still all
    // of it.
    assert_eq!(entering.route[0].first(), Some(&centre(ew(0, 0))));
    assert_eq!(entering.route.len(), 9);
    assert_eq!(entering.route[8].last(), Some(&centre(ew(9, 0))));
    let sensor = entering.sensor.unwrap();
    assert!(sensor[0] > 7.0 && sensor[0] < 8.0);

    arrive(&mut h, f.train);
    let arrived = view(&h).trains.remove(0);
    assert!(!arrived.driving);
    assert_eq!(arrived.destination, None);
    assert!(arrived.goals.is_empty());
    assert!(arrived.leg_panels.is_empty());
    // It stands in block b now and is pointed at there; its home is as it was.
    assert_eq!(arrived.passed, Some(centre(ew(9, 0))));
    assert!(arrived.sensor.unwrap()[0] > 9.0);
    assert_eq!(picked(&h, 8.0, 0.27)[0], Handle::Symbol(f.train));
    assert_eq!(
        h.simulation().layout().trains[&f.train].home,
        Some(aligned(f.a))
    );
}

#[test]
fn the_route_through_a_block_has_the_rail_of_that_block_once() {
    // Fifteen straight tracks with blocks a, b and c on tracks 0 to 2, 6 to
    // 8 and 12 to 14: the way from a to c is a leg into b and one out of it.
    let mut layout = brickrail_core::layout::Layout::default();
    let tracks: Vec<TrackID> = (0..15).map(|x| ew(x, 0)).collect();
    add_chain(&mut layout, &tracks);
    let east = |x| toward(ew(x, 0), Cardinal::E);
    let a = block(&mut layout, "a", (0..=2).map(east).collect());
    block(&mut layout, "b", (6..=8).map(east).collect());
    let c = block(&mut layout, "c", (12..=14).map(east).collect());
    let train = train(&mut layout, 1, "red");
    home(&mut layout, train, aligned(a));
    let mut h = Harness::new(layout);

    go_to(&mut h, train, c);
    let leaving = h
        .simulation()
        .layout()
        .control_view(h.simulation().state())
        .trains
        .remove(0);
    // Both legs are committed, and b's rail is in both: the route has each
    // connection of the straight once, in travel order.
    let ends: Vec<_> = leaving
        .route
        .iter()
        .map(|line| (line[0], line[line.len() - 1]))
        .collect();
    let straight: Vec<_> = (0..14)
        .map(|x| (centre(ew(x, 0)), centre(ew(x + 1, 0))))
        .collect();
    assert_eq!(ends, straight);
    // It has the symbol it will have in the panels of b and c, in that
    // order: it drives on through b, which sets no speed, and stops in c.
    let thens: Vec<_> = leaving
        .leg_panels
        .iter()
        .map(|end| (end.line[0][0].floor(), end.leg_end))
        .collect();
    assert_eq!(
        thens,
        [
            (7.0, LegEnd::Passes(TrainSpeed::Cruise)),
            (13.0, LegEnd::Stops)
        ]
    );
}

#[test]
fn a_train_turning_around_is_where_it_stood_and_heads_back() {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.b));
    let mut h = Harness::new(f.layout);
    let view = |h: &Harness| h.simulation().layout().control_view(h.simulation().state());
    let standing = view(&h).trains.remove(0);

    // It stands at the east end of b, so its way to a begins by turning
    // around where it stands.
    go_to(&mut h, f.train, f.a);
    let turning = view(&h).trains.remove(0);
    assert!(turning.driving);
    // It awaits the marker on track 9 again and has yet to cross it: its
    // sensor is where it stood, east of the marker, and it travels backward.
    assert_eq!(turning.passed, Some(centre(ew(9, 0))));
    assert_eq!(turning.awaited, Some(centre(ew(9, 0))));
    assert!(standing.sensor.unwrap()[0] > 9.0);
    assert_eq!(turning.sensor, standing.sensor);
    assert_eq!(turning.travels, Some(Facing::Backward));
    // Its stretch is back from that marker to the one before it in its
    // block, on track 7.
    assert_eq!(tracks(&turning.stretch), along(7, 9));
}

#[test]
fn a_train_that_stands_turned_has_its_sensor_inside_and_turns_back() {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    let mut h = Harness::new(f.layout);
    let view = |h: &Harness| h.simulation().layout().control_view(h.simulation().state());

    // Set on the track the other way round, it stands west of the marker
    // on track 2 that a train facing forward stands past.
    h.command(ControlCommand::RelocateTrain {
        train: f.train,
        block: LogicalBlockID {
            block: f.a,
            direction: BlockDirection::Against,
            facing: Facing::Backward,
        },
    })
    .unwrap();
    let turned = view(&h).trains.remove(0);
    assert_eq!(turned.travels, None);
    assert!(turned.sensor.unwrap()[0] < 2.0);

    // Turning back, its sensor trails the way it came and its body is on
    // past the marker that way: the stretch is the same rail again.
    h.command(ControlCommand::SetDestination {
        train: f.train,
        destination: Destination::for_headed_block(aligned(f.a)),
    })
    .unwrap();
    let turning_back = view(&h).trains.remove(0);
    assert_eq!(turning_back.awaited, Some(centre(ew(2, 0))));
    assert_eq!(tracks(&turning_back.stretch), along(2, 0));
}

#[test]
fn a_train_rounding_a_reversal_loop_is_between_the_marker_it_left_by_and_that_marker_again() {
    // Block a on a straight, tracks 0 to 2, whose east end is a switch into
    // a loop with no marker of its own: up through cell 3, round and back.
    let mut layout = brickrail_core::layout::Layout::default();
    let straight: Vec<TrackID> = (0..=2).map(|x| ew(x, 0)).collect();
    add_chain(&mut layout, &straight);
    let round = [
        ew(2, 0),
        track(3, 0, Orientation::NW),
        track(3, 1, Orientation::SE),
        track(4, 1, Orientation::SW),
        ns(4, 0),
        track(4, -1, Orientation::NW),
        track(3, -1, Orientation::NE),
        track(3, 0, Orientation::SW),
    ];
    add_chain(&mut layout, &round);
    let back = round[7].get_connection_to(ew(2, 0)).unwrap();
    layout.add_connection(back).unwrap();
    let a = block(
        &mut layout,
        "a",
        (0..=2).map(|x| toward(ew(x, 0), Cardinal::E)).collect(),
    );
    let train = train(&mut layout, 1, "red");
    home(&mut layout, train, aligned(a));
    let mut h = Harness::new(layout);
    let view = |h: &Harness| h.simulation().layout().control_view(h.simulation().state());

    // Round the loop it comes back the other way, its sensor still leading:
    // the leg's markers are on track 2, on track 2 again and on track 0.
    h.command(ControlCommand::SetDestination {
        train,
        destination: Destination::for_headed_block(against(a)),
    })
    .unwrap();
    let rounding = view(&h).trains.remove(0);
    assert!(rounding.driving);
    // Its sensor is to stop on track 0, the first of block a: its place is
    // at that end of a's panel, its home at the other.
    let [goal] = rounding.goals[..] else {
        panic!("one place: {:?}", rounding.goals);
    };
    assert!((goal[0] - 0.55).abs() < 1e-4, "{goal:?}");
    // It is in the loop, from the marker on track 2 round to it again: by
    // both branches of the loop's switch, whichever of them it is set to.
    let stretch = tracks(&rounding.stretch);
    assert_eq!(stretch.len(), 9);
    assert_eq!(stretch.first(), Some(&ew(2, 0)));
    assert_eq!(stretch.last(), Some(&ew(2, 0)));
    assert!(stretch.contains(&ns(4, 0)));
    assert_eq!(rounding.awaited, Some(centre(ew(2, 0))));
    // Its route passes the block twice, out and back: all of it out, for
    // it holds the block.
    let (first, last) = (&rounding.route[0], rounding.route.last().unwrap());
    assert_eq!(first.first(), Some(&centre(ew(0, 0))));
    assert_eq!(last.last(), Some(&centre(ew(0, 0))));

    // Back past that marker it is in the block alone, on its way to track 0.
    let back_in = h.run_until(Duration::from_millis(100), 10_000, |h| {
        view(h).trains[0].awaited == Some(centre(ew(0, 0)))
    });
    assert!(back_in);
    let entering = view(&h).trains.remove(0);
    assert_eq!(tracks(&entering.stretch), along(2, 0));
    // It still holds the loop and the block: its route is all of the leg,
    // and ends with the stretch.
    assert_eq!(entering.route.concat().first(), Some(&centre(ew(0, 0))));
    assert_eq!(entering.route.concat().last(), Some(&centre(ew(0, 0))));
    assert_eq!(entering.route, rounding.route);

    arrive(&mut h, train);
    assert_eq!(h.standing_in(train), Some(against_forward(a)));
}

#[test]
fn a_committed_leg_sets_the_switches_it_comes_to_from_their_branching_side() {
    let mut f = oval_with_siding();
    home(&mut f.layout, f.train_1, against(f.top));
    pulse_motor_for_each_switch(&mut f.layout);
    // Eastbound at (0,0) the oval goes on along the bottom or into the
    // siding; both come together again westbound at (7,0).
    let diverge = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let converge = SwitchID(toward(track(7, 0, Orientation::NW), Cardinal::W));
    let mut h = Harness::new(f.layout);
    let leads_to = |h: &Harness, switch: SwitchID| {
        let position = h.simulation().switch_position(switch)?;
        Some(position.other(switch.0.track).unwrap().track)
    };

    go_to(&mut h, f.train_1, f.siding);
    assert_eq!(leads_to(&h, diverge), Some(track(1, 0, Orientation::NW)));
    let view = h.simulation().layout().control_view(h.simulation().state());
    let shown = view.switches.iter().find(|s| s.id == diverge).unwrap();
    assert_eq!(shown.branches.len(), 2);
    assert!(shown.position.is_some());
    assert_eq!(shown.position, h.simulation().switch_position(diverge));
    // Eastbound, the siding's first track bends north: to the left.
    assert_eq!(shown.turn, Some(Turn::Left));
    assert_eq!(shown.held_by, Some(f.train_1));
    // The train holds the block it is bound for, and no other train any.
    let holder = |block| view.blocks.iter().find(|b| b.id == block).unwrap().held_by;
    assert_eq!(holder(f.siding), Some(f.train_1));
    assert_eq!(holder(f.bottom), None);
    arrive(&mut h, f.train_1);

    // Leaving the siding the train comes to the other switch by a branch:
    // the switch is sprung and stays as it was, without a position, and
    // shows so.
    assert_eq!(leads_to(&h, converge), None);
    go_to(&mut h, f.train_1, f.top);
    assert_eq!(leads_to(&h, converge), None);
    let view = h.simulation().layout().control_view(h.simulation().state());
    let shown = view.switches.iter().find(|s| s.id == converge).unwrap();
    assert_eq!((shown.position, shown.turn), (None, None));
    arrive(&mut h, f.train_1);

    go_to(&mut h, f.train_1, f.bottom);
    assert_eq!(leads_to(&h, diverge), Some(ew(1, 0)));
    arrive(&mut h, f.train_1);
    go_to(&mut h, f.train_1, f.top);
    assert_eq!(leads_to(&h, converge), None);
}

#[test]
fn edit_mode_shows_the_resting_state_by_the_same_queries() {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    let picked = |state: &SimulationState, x: f32| {
        f.layout
            .pick_handles_in_state(state, &[], glam::Vec2::new(x, 0.27), 0, 0.0)
    };

    // With nothing recorded the train stands at home: its symbol is in the
    // panel of block a.
    let at_home = f.layout.resting_state(&PersistentState::default());
    assert_eq!(picked(&at_home, 1.0)[0], Handle::Symbol(f.train));
    assert!(!picked(&at_home, 8.0).contains(&Handle::Symbol(f.train)));

    // Recorded in block b, it is there, and its home ring is where it was.
    let mut recorded = PersistentState::default();
    recorded.trains.insert(f.train, aligned_forward(f.b));
    let in_b = f.layout.resting_state(&recorded);
    assert_eq!(picked(&in_b, 8.0)[0], Handle::Symbol(f.train));
    assert!(!picked(&in_b, 1.0).contains(&Handle::Symbol(f.train)));
    let view = f.layout.control_view(&in_b);
    assert_eq!(view.trains[0].position, aligned_forward(f.b));
    assert!(!view.trains[0].driving);
    let home = f
        .layout
        .pick_handles_at(glam::Vec2::new(1.45, 0.27), 0, 0.0);
    assert_eq!(home[0], Handle::HomeRing(f.train));
}
