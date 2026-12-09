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

    // The leg's markers are on tracks 2, 7 and 9.
    go_to(&mut h, f.train, f.b);
    let leaving = view(&h).trains.remove(0);
    assert!(leaving.driving);
    assert_eq!(leaving.destination, Some(vec![f.b]));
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
    // Its route is all of the leg from that marker on, in travel order.
    let [route] = &leaving.route[..] else {
        panic!("one line: {:?}", leaving.route);
    };
    assert_eq!(route.first(), Some(&centre(ew(2, 0))));
    assert_eq!(route.last(), Some(&centre(ew(9, 0))));
    // The train is pointed at anywhere in its stretch, as wide as it is
    // drawn, and still by its home.
    let picked = |h: &Harness, x: f32, y: f32| {
        let (layout, state) = (h.sim().layout(), h.sim().state());
        layout.pick_in(state, glam::Vec2::new(x, y), 0, 0.0)
    };
    assert_eq!(picked(&h, 5.0, 0.0)[0], Element::Train(f.train));
    assert_eq!(picked(&h, 5.0, 0.2)[0], Element::Train(f.train));
    assert!(!picked(&h, 8.0, 0.0).contains(&Element::Train(f.train)));
    let home = h.sim().layout().pick(glam::Vec2::new(1.0, 0.0), 0, 1.0);
    assert!(home.contains(&Element::Train(f.train)));

    h.step(Duration::from_secs(4));
    let entering = view(&h).trains.remove(0);
    assert_eq!(entering.stretch[0].first(), Some(&centre(ew(7, 0))));
    assert_eq!(entering.stretch[0].last(), Some(&centre(ew(9, 0))));
    assert_eq!(entering.awaited, Some(centre(ew(9, 0))));
    assert_eq!(entering.route[0].first(), Some(&centre(ew(7, 0))));
    assert_eq!(entering.route[0].last(), Some(&centre(ew(9, 0))));
    let sensor = entering.sensor.unwrap();
    assert!(sensor[0] > 7.0 && sensor[0] < 8.0);

    arrive(&mut h, f.train);
    let arrived = view(&h).trains.remove(0);
    assert!(!arrived.driving);
    assert_eq!(arrived.destination, None);
    // It stands in block b now and is pointed at there; its home is as it was.
    assert_eq!(arrived.passed, Some(centre(ew(9, 0))));
    assert!(arrived.sensor.unwrap()[0] > 9.0);
    assert_eq!(picked(&h, 8.5, 0.0)[0], Element::Train(f.train));
    assert_eq!(h.sim().layout().trains[&f.train].home, Some(aligned(f.a)));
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
