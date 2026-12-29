//! Checks against a real hub. They need a powered Pybricks hub that runs no
//! program and nobody's hands, and are skipped unless asked for:
//!
//!     just test-hw <hub name>

use std::time::Duration;

use brickrail_core::driver::{DriverLeg, DriverMarker};
use brickrail_core::hardware::pilot::{
    LegWindow, PilotConfig, PilotDevice, PilotFault, PilotReport,
};
use brickrail_core::hardware::programs::{PILOT_HUB, PUPPET_HUB};
use brickrail_core::hardware::pybricks::{HubCapabilities, ProfileVersion, PybricksEvent, command};
use brickrail_core::hardware::transport::{TransportEvent, TransportRequest};
use brickrail_core::hardware::{HardwareOutput, HardwareStateChange, HubState, HubStatus};
use brickrail_core::primitives::{Facing, HubID, MarkerColor, Port, TrainSpeed};

use brickrail_host::ble::BleTransport;
use brickrail_host::hardware::HardwareHost;
use brickrail_host::record::DownloadRecord;
use tokio::sync::mpsc::UnboundedReceiver;

/// The one hub a check holds.
const HUB: HubID = HubID(1);
const READY: HubStatus = HubStatus {
    state: HubState::Ready,
    failure: None,
};

fn hub_name() -> String {
    // `RUST_LOG=brickrail_host=debug` shows what the transport does.
    let _ = env_logger::builder().format_timestamp_millis().try_init();
    std::env::var("BRICKRAIL_HUB").expect("BRICKRAIL_HUB names the hub to test against")
}

/// The next event that `pick` takes, skipping the others.
async fn expect<T>(
    events: &mut UnboundedReceiver<TransportEvent>,
    what: &str,
    within: Duration,
    mut pick: impl FnMut(TransportEvent) -> Option<T>,
) -> T {
    let wait = async {
        loop {
            let event = events.recv().await.expect("the transport ended");
            if let Some(picked) = pick(event) {
                return picked;
            }
        }
    };
    tokio::time::timeout(within, wait)
        .await
        .unwrap_or_else(|_| panic!("no {what} within {within:?}"))
}

#[tokio::test]
#[ignore = "needs a powered hub; run with `just test-hw <hub name>`"]
async fn a_hub_is_found_connected_written_to_and_found_again() {
    let hub = hub_name();
    let (transport, mut events) = BleTransport::start().await.unwrap();
    let secs = Duration::from_secs;

    transport.send_request(TransportRequest::Find { hub: hub.clone() });
    expect(&mut events, "Found", secs(20), |e| {
        matches!(e, TransportEvent::Found { .. }).then_some(())
    })
    .await;

    transport.send_request(TransportRequest::Connect { hub: hub.clone() });
    let info = expect(&mut events, "Connected", secs(25), |e| match e {
        TransportEvent::Connected { info, .. } => Some(info),
        TransportEvent::Disconnected { .. } => panic!("connecting failed"),
        _ => None,
    })
    .await;
    let profile = ProfileVersion::decode(&info.profile).expect("a profile version");
    assert!(profile.has_app_data(), "profile {profile:?} has no AppData");
    let capabilities = HubCapabilities::decode(&info.capabilities).expect("capabilities");
    assert!(capabilities.takes_multi_mpy_v6());
    assert!(capabilities.max_app_data_write() > 0);

    // The firmware reports its status unasked.
    expect(&mut events, "status report", secs(3), |e| match e {
        TransportEvent::Notification { bytes, .. } => matches!(
            PybricksEvent::decode(&bytes),
            Ok(PybricksEvent::Status { .. })
        )
        .then_some(()),
        _ => None,
    })
    .await;

    // Stopping a program is harmless when none runs.
    transport.send_request(TransportRequest::Write {
        hub: hub.clone(),
        bytes: command::stop_user_program(),
    });
    expect(&mut events, "write answer", secs(3), |e| match e {
        TransportEvent::WriteAccepted { .. } => Some(()),
        TransportEvent::WriteRejected { .. } => panic!("the write was rejected"),
        _ => None,
    })
    .await;

    // The radio takes its time to let go, and says so only when it has.
    transport.send_request(TransportRequest::Disconnect { hub: hub.clone() });
    expect(&mut events, "Disconnected", secs(8), |e| {
        matches!(e, TransportEvent::Disconnected { .. }).then_some(())
    })
    .await;

    // A write to a hub that is not connected is rejected, not lost.
    transport.send_request(TransportRequest::Write {
        hub: hub.clone(),
        bytes: command::stop_user_program(),
    });
    expect(&mut events, "rejection", secs(1), |e| {
        matches!(e, TransportEvent::WriteRejected { .. }).then_some(())
    })
    .await;

    // With no program running the hub advertises again.
    transport.send_request(TransportRequest::Find { hub: hub.clone() });
    expect(&mut events, "Found again", secs(20), |e| {
        matches!(e, TransportEvent::Found { .. }).then_some(())
    })
    .await;
    transport.send_request(TransportRequest::StopFinding { hub });
}

/// Runs the host until the hub is in `state`, and returns the states it went
/// through on the way.
async fn until(host: &mut HardwareHost, state: HubState, within: Duration) -> Vec<HubState> {
    let mut states = vec![];
    let wait = async {
        while host.hardware().hub_status(HUB).unwrap().state != state {
            for output in host.next_outputs().await {
                match output {
                    HardwareOutput::StateChanged(HardwareStateChange::HubStatusChanged(change)) => {
                        let HubStatus { state, failure } = change.status;
                        println!("{:6} ms  {state:?} {failure:?}", host.now().as_millis());
                        states.push(state);
                    }
                    HardwareOutput::Log { line, .. } => println!("          | {line}"),
                    _ => {}
                }
            }
        }
    };
    if tokio::time::timeout(within, wait).await.is_err() {
        panic!(
            "the hub is {:?}, not {state:?}, after {within:?}",
            host.hardware().hub_status(HUB).unwrap()
        );
    }
    states
}

#[tokio::test]
#[ignore = "needs a powered hub; run with `just test-hw <hub name>`"]
async fn a_hub_is_downloaded_to_once_kept_ready_and_freed() {
    use HubState::*;
    let hub = hub_name();
    let secs = Duration::from_secs;
    let record = std::env::temp_dir().join(format!("brickrail-test-record-{}", std::process::id()));
    let _ = std::fs::remove_file(&record);
    let mut host = HardwareHost::start(DownloadRecord::open(record.clone()).unwrap())
        .await
        .unwrap();
    host.set_hub(HUB, &hub, &PUPPET_HUB, vec![]).unwrap();

    // Nothing records a download, so the program is downloaded.
    host.connect(HUB).unwrap();
    let states = until(&mut host, Ready, secs(60)).await;
    assert_eq!(states, [Downloading, Starting, Configuring, Ready]);

    // The beat keeps it ready.
    let kept = tokio::time::timeout(secs(8), until(&mut host, Disconnected, secs(60))).await;
    assert!(
        kept.is_err(),
        "the hub was lost: {:?}",
        host.hardware().hub_status(HUB)
    );

    // Let go, its program ends by itself and the hub is found again; this
    // time the program is only started.
    host.disconnect(HUB).unwrap();
    host.connect(HUB).unwrap();
    let states = until(&mut host, Ready, secs(30)).await;
    assert_eq!(states, [Starting, Configuring, Ready]);

    // A changed configuration is taken in place.
    host.set_hub(HUB, &hub, &PUPPET_HUB, vec![1, 2, 3]).unwrap();
    let kept = tokio::time::timeout(secs(4), until(&mut host, Configuring, secs(60))).await;
    assert!(
        kept.is_err(),
        "the hub left ready: {:?}",
        host.hardware().hub_status(HUB)
    );
    assert_eq!(host.hardware().hub_status(HUB), Some(READY));

    host.disconnect(HUB).unwrap();
    let _ = std::fs::remove_file(&record);
    host.wait_until_released(secs(8)).await;
}

/// Runs the host until the hub's report is one that `is` takes, and returns
/// it.
async fn reported(
    host: &mut HardwareHost,
    what: &str,
    within: Duration,
    mut is: impl FnMut(&PilotReport) -> bool,
) -> PilotReport {
    let wait = async {
        loop {
            let report = host
                .hardware()
                .latest_report(HUB)
                .and_then(PilotReport::decode);
            if let Some(report) = report.filter(|report| is(report)) {
                return report;
            }
            for output in host.next_outputs().await {
                if let HardwareOutput::Log { line, .. } = output {
                    println!("          | {line}");
                }
            }
        }
    };
    match tokio::time::timeout(within, wait).await {
        Ok(report) => report,
        Err(_) => panic!(
            "no report with {what} within {within:?}; the last was {:?}",
            host.hardware()
                .latest_report(HUB)
                .and_then(PilotReport::decode)
        ),
    }
}

fn send(host: &mut HardwareHost, window: &LegWindow) {
    host.set_desired_state(HUB, window.desired_state()).unwrap();
}

/// The pilot hub program on a hub, with no motor configured, so nothing can
/// move. With `BRICKRAIL_SENSOR_PORT` naming a port that has a colour sensor
/// plugged in, it also takes legs.
#[tokio::test]
#[ignore = "needs a powered hub; run with `just test-hw <hub name>`"]
async fn a_pilot_hub_takes_epochs_and_legs_with_no_motor_to_run() {
    use HubState::*;
    let hub = hub_name();
    let secs = Duration::from_secs;
    let record = std::env::temp_dir().join(format!("brickrail-test-pilot-{}", std::process::id()));
    let _ = std::fs::remove_file(&record);
    let mut host = HardwareHost::start(DownloadRecord::open(record.clone()).unwrap())
        .await
        .unwrap();

    // No sensor is configured, so the hub has none whatever is plugged in.
    let config = PilotConfig::default();
    host.set_hub(HUB, &hub, &PILOT_HUB, config.encode())
        .unwrap();
    host.connect(HUB).unwrap();
    until(&mut host, Ready, secs(60)).await;
    let report = reported(&mut host, "a fault", secs(3), |r| r.fault.is_some()).await;
    assert_eq!(
        report,
        PilotReport {
            epoch: 0,
            accepted_legs: 0,
            passed_markers: 0,
            fault: Some(PilotFault::NoSensor)
        }
    );

    // A new epoch is taken, and no epoch clears a missing sensor. A leg is
    // not accepted while the fault stands.
    let mut window = LegWindow::new();
    window.begin_new_epoch();
    window.push_leg(&standing_leg());
    send(&mut host, &window);
    let report = reported(&mut host, "epoch 1", secs(3), |r| r.epoch == 1).await;
    assert_eq!(report.fault, Some(PilotFault::NoSensor));
    assert_eq!(report.accepted_legs, 0);

    let Ok(sensor) = std::env::var("BRICKRAIL_SENSOR_PORT") else {
        println!("no BRICKRAIL_SENSOR_PORT: the checks that need a sensor are left out");
        host.disconnect(HUB).unwrap();
        let _ = std::fs::remove_file(&record);
        host.wait_until_released(secs(8)).await;
        return;
    };
    let port = sensor
        .chars()
        .next()
        .and_then(Port::from_letter)
        .expect("BRICKRAIL_SENSOR_PORT is a port, A to F");

    // The sensor is set up in place: the hub stays ready, and the next
    // epoch clears the fault.
    let config = PilotConfig::default().with_device(port, PilotDevice::Sensor);
    host.set_hub(HUB, &hub, &PILOT_HUB, config.encode())
        .unwrap();
    let mut window = LegWindow::new();
    window.begin_new_epoch();
    window.begin_new_epoch();
    send(&mut host, &window);
    let report = reported(&mut host, "epoch 2", secs(5), |r| r.epoch == 2).await;
    assert_eq!(report.fault, None, "is a colour sensor on port {sensor}?");
    assert_eq!(host.hardware().hub_status(HUB), Some(READY));

    // A leg with no marker to pass is accepted and done at once.
    window.push_leg(&standing_leg());
    send(&mut host, &window);
    let report = reported(&mut host, "a leg accepted", secs(3), |r| {
        r.accepted_legs == 1
    })
    .await;
    let progress = window.take_report(host.hardware().latest_report(HUB).unwrap());
    assert_eq!((progress.marker_hits, progress.fault), (0, None));
    assert_eq!(window.unaccepted_leg_count(), 0);
    assert_eq!(report.passed_markers, 0);

    // Legs written together are accepted in turn, and wait for markers.
    for _ in 0..3 {
        window.push_leg(&leg_past_two_markers());
    }
    send(&mut host, &window);
    reported(&mut host, "four legs accepted", secs(3), |r| {
        r.accepted_legs == 4
    })
    .await;

    // The next epoch begins the counts again.
    window.begin_new_epoch();
    send(&mut host, &window);
    let report = reported(&mut host, "epoch 3", secs(3), |r| r.epoch == 3).await;
    assert_eq!(
        (report.accepted_legs, report.passed_markers, report.fault),
        (0, 0, None)
    );

    host.disconnect(HUB).unwrap();
    let _ = std::fs::remove_file(&record);
    host.wait_until_released(secs(8)).await;
}

fn marker() -> DriverMarker {
    DriverMarker {
        color: MarkerColor::None,
        speed: TrainSpeed::Slow,
        position: 0.0,
    }
}

/// A leg whose only marker is the one the train stands at.
fn standing_leg() -> DriverLeg {
    DriverLeg {
        facing: Facing::Forward,
        markers: vec![marker()],
    }
}

fn leg_past_two_markers() -> DriverLeg {
    DriverLeg {
        facing: Facing::Forward,
        markers: vec![marker(); 3],
    }
}
