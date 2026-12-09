//! Control state as a renderer draws it, and the switches a committed leg
//! sets.

use brickrail_core::geometry::{Point, track_centre};
use brickrail_core::interaction::Element;
use brickrail_core::layout::destination::Destination;
use brickrail_core::primitives::*;
use brickrail_core::simulation::ControlCommand;
use brickrail_core::testing::*;
use brickrail_core::time::Duration;

fn centre(track: TrackID) -> Point {
    track_centre(track).into()
}

fn go_to(h: &mut Harness, train: TrainID, block: BlockID) {
    h.command(ControlCommand::SetDestination {
        train,
        destination: Destination::block(block),
    })
    .unwrap();
}

fn arrive(h: &mut Harness, train: TrainID) {
    let arrived = h.run_until(Duration::from_millis(100), 10_000, |h| {
        h.train(train).is_standing() && h.sim().plan(train).is_none()
    });
    assert!(arrived);
    h.check_invariants();
}

#[test]
fn a_train_is_in_its_block_while_it_stands_and_between_two_markers_while_it_drives() {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    let mut h = Harness::new(f.layout);
    let view = |h: &Harness| h.sim().layout().control_view(h.sim().state());

    let standing = view(&h).trains.remove(0);
    assert!(!standing.driving);
    assert_eq!(standing.speed, None);
    // It is in all of block a, tracks 0 to 2, its sensor past the marker on
    // track 2, and awaits no marker.
    let [stretch] = &standing.stretch[..] else {
        panic!("one line: {:?}", standing.stretch);
    };
    assert_eq!(stretch.first(), Some(&centre(ew(0, 0))));
    assert_eq!(stretch.last(), Some(&centre(ew(2, 0))));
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
    assert!((sensor[0] - 1.3).abs() < 1e-4 && (rear[0] - 0.7).abs() < 1e-4);
    assert!(sensor[1] > 0.0 && rear[1] == sensor[1]);

    // The leg's markers are on tracks 2, 7 and 9.
    go_to(&mut h, f.train, f.b);
    let leaving = view(&h).trains.remove(0);
    assert!(leaving.driving);
    // Three markers and no leg after this one: it leaves at cruise speed
    // and is slow from the second marker on, entering the block it stops in.
    assert_eq!(leaving.speed, Some(TrainSpeed::Cruise));
    assert_eq!(leaving.destination, Some(vec![f.b]));
    // Either end of block b will do: it has a place at both ends of b's
    // panel, which lies above tracks 7 to 9.
    let [west, east] = leaving.goals[..] else {
        panic!("two places: {:?}", leaving.goals);
    };
    assert!((west[0] - 7.3).abs() < 1e-4 && west[1] > 0.0);
    assert!((east[0] - 8.7).abs() < 1e-4 && east[1] > 0.0);
    let [stretch] = &leaving.stretch[..] else {
        panic!("one line: {:?}", leaving.stretch);
    };
    assert_eq!(stretch.first(), Some(&centre(ew(2, 0))));
    assert_eq!(stretch.last(), Some(&centre(ew(7, 0))));
    assert_eq!(leaving.passed, Some(centre(ew(2, 0))));
    // The sensor is marked past the marker it passed last, the way it drives.
    assert!(leaving.sensor.unwrap()[0] > 2.0);
    assert_eq!(leaving.awaited, Some(centre(ew(7, 0))));
    assert_eq!(leaving.held.len(), 9, "the whole straight");
    // Its route is all of the leg from that marker on, and block a behind
    // it, which it still holds: in travel order, a line for each connection.
    assert_eq!(leaving.route.len(), 9);
    assert_eq!(leaving.route[0].first(), Some(&centre(ew(0, 0))));
    assert_eq!(leaving.route[8].last(), Some(&centre(ew(9, 0))));
    // The train is pointed at by its symbol in the panel of the block it is
    // in, not by the rail, and still by its home.
    let picked = |h: &Harness, x: f32, y: f32| {
        let (layout, state) = (h.sim().layout(), h.sim().state());
        layout.pick_in(state, glam::Vec2::new(x, y), 0, 0.0)
    };
    assert_eq!(picked(&h, 1.0, 0.27)[0], Element::Train(f.train));
    assert!(!picked(&h, 5.0, 0.0).contains(&Element::Train(f.train)));
    let home = h.sim().layout().pick(glam::Vec2::new(1.0, 0.0), 0, 1.0);
    assert!(home.contains(&Element::Train(f.train)));

    h.step(Duration::from_secs(4));
    let entering = view(&h).trains.remove(0);
    assert_eq!(entering.stretch[0].first(), Some(&centre(ew(7, 0))));
    assert_eq!(entering.stretch[0].last(), Some(&centre(ew(9, 0))));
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
    // It stands in block b now and is pointed at there; its home is as it was.
    assert_eq!(arrived.passed, Some(centre(ew(9, 0))));
    assert!(arrived.sensor.unwrap()[0] > 9.0);
    assert_eq!(picked(&h, 8.0, 0.27)[0], Element::Train(f.train));
    assert_eq!(h.sim().layout().trains[&f.train].home, Some(aligned(f.a)));
}

#[test]
fn a_train_turning_around_is_where_it_stood_and_heads_back() {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    let mut h = Harness::new(f.layout);
    let view = |h: &Harness| h.sim().layout().control_view(h.sim().state());
    let standing = view(&h).trains.remove(0);

    h.command(ControlCommand::SetDestination {
        train: f.train,
        destination: Destination::logical_block(LogicalBlockID {
            block: f.a,
            direction: BlockDirection::Against,
            facing: Facing::Backward,
        }),
    })
    .unwrap();
    let turning = view(&h).trains.remove(0);
    assert!(turning.driving);
    // It stops once it has turned, so it is slow.
    assert_eq!(turning.speed, Some(TrainSpeed::Slow));
    // It awaits the marker on track 2 again and has yet to cross it: its
    // sensor and body are where they stood, east of the marker, and it
    // heads back west.
    assert_eq!(turning.passed, Some(centre(ew(2, 0))));
    assert_eq!(turning.awaited, Some(centre(ew(2, 0))));
    assert!(standing.sensor.unwrap()[0] > 2.0);
    assert_eq!(turning.sensor, standing.sensor);
    assert_eq!(turning.body, standing.body);
    assert_eq!(turning.heading, Some([-1.0, 0.0]));

    // The second hit takes the sensor across: it stands west of the marker,
    // its body west of it still.
    arrive(&mut h, f.train);
    let turned = view(&h).trains.remove(0);
    assert_eq!(turned.heading, None);
    assert!(turned.sensor.unwrap()[0] < 2.0);
    assert!(turned.body.last().unwrap()[0] < turned.sensor.unwrap()[0]);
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
    let view = |h: &Harness| h.sim().layout().control_view(h.sim().state());

    // Round the loop it comes back the other way, its sensor still leading:
    // the leg's markers are on track 2, on track 2 again and on track 0.
    h.command(ControlCommand::SetDestination {
        train,
        destination: Destination::logical_block(against_forward(a)),
    })
    .unwrap();
    let rounding = view(&h).trains.remove(0);
    assert!(rounding.driving);
    // Its sensor is to stop on track 0, the first of block a: its place is
    // at that end of a's panel, its home at the other.
    let [goal] = rounding.goals[..] else {
        panic!("one place: {:?}", rounding.goals);
    };
    assert!((goal[0] - 0.3).abs() < 1e-4, "{goal:?}");
    // It is in the loop, from the marker on track 2 round to it again.
    let [stretch] = &rounding.stretch[..] else {
        panic!("one line: {:?}", rounding.stretch);
    };
    assert_eq!(stretch.first(), Some(&centre(ew(2, 0))));
    assert_eq!(stretch.last(), Some(&centre(ew(2, 0))));
    assert!(stretch.contains(&centre(ns(4, 0))));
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
    let [stretch] = &entering.stretch[..] else {
        panic!("one line: {:?}", entering.stretch);
    };
    assert_eq!(stretch.first(), Some(&centre(ew(2, 0))));
    assert_eq!(stretch.last(), Some(&centre(ew(0, 0))));
    assert!(!stretch.contains(&centre(ns(4, 0))));
    // It still holds the loop and the block: its route is all of the leg,
    // and ends with the stretch.
    assert_eq!(entering.route.concat().first(), Some(&centre(ew(0, 0))));
    assert_eq!(entering.route.concat().last(), stretch.last());
    assert_eq!(entering.route, rounding.route);

    arrive(&mut h, train);
    assert_eq!(h.standing_in(train), Some(against_forward(a)));
}

#[test]
fn a_committed_leg_sets_the_switches_on_its_way() {
    let mut f = oval_with_siding();
    home(&mut f.layout, f.train_1, against(f.top));
    // Eastbound at (0,0) the oval goes on along the bottom or into the
    // siding; both come together again westbound at (7,0).
    let diverge = SwitchID(toward(track(0, 0, Orientation::NE), Cardinal::E));
    let converge = SwitchID(toward(track(7, 0, Orientation::NW), Cardinal::W));
    let mut h = Harness::new(f.layout);
    let leads_to = |h: &Harness, switch: SwitchID| {
        let position = h.sim().switch_position(switch).unwrap();
        position.other(switch.0.track).unwrap().track
    };

    go_to(&mut h, f.train_1, f.siding);
    assert_eq!(leads_to(&h, diverge), track(1, 0, Orientation::NW));
    let view = h.sim().layout().control_view(h.sim().state());
    let shown = view.switches.iter().find(|s| s.id == diverge).unwrap();
    assert_eq!(shown.branches.len(), 2);
    assert_eq!(shown.position, h.sim().switch_position(diverge).unwrap());
    assert_eq!(shown.held_by, Some(f.train_1));
    arrive(&mut h, f.train_1);

    // Leaving the siding the train comes to the other switch from a branch.
    go_to(&mut h, f.train_1, f.top);
    assert_eq!(leads_to(&h, converge), track(6, 0, Orientation::NE));
    arrive(&mut h, f.train_1);

    go_to(&mut h, f.train_1, f.bottom);
    assert_eq!(leads_to(&h, diverge), ew(1, 0));
    arrive(&mut h, f.train_1);
    go_to(&mut h, f.train_1, f.top);
    assert_eq!(leads_to(&h, converge), ew(6, 0));
}

#[test]
fn a_trains_body_lies_from_its_sensor_toward_its_rear() {
    let mut f = straight_two_blocks();
    home(&mut f.layout, f.train, aligned(f.a));
    let mut h = Harness::new(f.layout);
    let train = |h: &Harness| {
        let view = h.sim().layout().control_view(h.sim().state());
        view.trains.into_iter().next().unwrap()
    };
    let ends = |body: &[Point]| (body[0], body[body.len() - 1]);

    // Facing forward, travelling east, the sensor leads: the body trails
    // it, back west through the marker it stopped past.
    let forward = train(&h);
    let (front, rear) = ends(&forward.body);
    assert_eq!(Some(front), forward.sensor);
    assert!(rear[0] < forward.passed.unwrap()[0] && rear[1] == 0.0);
    assert!((front[0] - rear[0] - 0.6).abs() < 1e-4);

    // Driving, it still trails the sensor.
    go_to(&mut h, f.train, f.b);
    let driving = train(&h);
    let (front, rear) = ends(&driving.body);
    assert_eq!(Some(front), driving.sensor);
    assert!(rear[0] < front[0]);
    arrive(&mut h, f.train);

    // Facing backward, travelling east, the sensor trails: it stopped past
    // the near marker of block a, and the body runs on east ahead of it.
    let position = LogicalBlockID {
        facing: Facing::Backward,
        ..aligned(f.a).forward()
    };
    h.command(ControlCommand::RelocateTrain {
        train: f.train,
        block: position,
    })
    .unwrap();
    let backward = train(&h);
    let (front, rear) = ends(&backward.body);
    assert_eq!(backward.passed, Some(centre(ew(0, 0))));
    assert_eq!(Some(front), backward.sensor);
    assert!(front[0] > 0.0 && (rear[0] - front[0] - 0.6).abs() < 1e-4);
}
