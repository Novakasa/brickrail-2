//! Checks against a real hub. They need a powered Pybricks hub that runs no
//! program and nobody's hands, and are skipped unless asked for:
//!
//!     just test-hw <hub name>

use std::time::Duration;

use brickrail_core::hubs::programs::PUPPET_HUB;
use brickrail_core::hubs::pybricks::{Capabilities, Event, ProfileVersion, command};
use brickrail_core::hubs::transport::{TransportEvent, TransportRequest};
use brickrail_core::hubs::{HubState, Output};
use brickrail_host::ble::BleTransport;
use brickrail_host::hubs::HubsHost;
use brickrail_host::record::DownloadRecord;
use tokio::sync::mpsc::UnboundedReceiver;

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

    transport.request(TransportRequest::Find { hub: hub.clone() });
    expect(&mut events, "Found", secs(20), |e| {
        matches!(e, TransportEvent::Found { .. }).then_some(())
    })
    .await;

    transport.request(TransportRequest::Connect { hub: hub.clone() });
    let info = expect(&mut events, "Connected", secs(25), |e| match e {
        TransportEvent::Connected { info, .. } => Some(info),
        TransportEvent::Disconnected { .. } => panic!("connecting failed"),
        _ => None,
    })
    .await;
    let profile = ProfileVersion::decode(&info.profile).expect("a profile version");
    assert!(profile.has_app_data(), "profile {profile:?} has no AppData");
    let capabilities = Capabilities::decode(&info.capabilities).expect("capabilities");
    assert!(capabilities.takes_multi_mpy_v6());
    assert!(capabilities.max_app_data_write() > 0);

    // The firmware reports its status unasked.
    expect(&mut events, "status report", secs(3), |e| match e {
        TransportEvent::Notification { bytes, .. } => {
            matches!(Event::decode(&bytes), Ok(Event::Status { .. })).then_some(())
        }
        _ => None,
    })
    .await;

    // Stopping a program is harmless when none runs.
    transport.request(TransportRequest::Write {
        hub: hub.clone(),
        bytes: command::stop_user_program(),
    });
    expect(&mut events, "write answer", secs(3), |e| match e {
        TransportEvent::WriteTaken { .. } => Some(()),
        TransportEvent::WriteRefused { .. } => panic!("the write was refused"),
        _ => None,
    })
    .await;

    // The radio takes its time to let go, and says so only when it has.
    transport.request(TransportRequest::Disconnect { hub: hub.clone() });
    expect(&mut events, "Disconnected", secs(8), |e| {
        matches!(e, TransportEvent::Disconnected { .. }).then_some(())
    })
    .await;

    // A write to a hub that is not connected is refused, not lost.
    transport.request(TransportRequest::Write {
        hub: hub.clone(),
        bytes: command::stop_user_program(),
    });
    expect(&mut events, "refusal", secs(1), |e| {
        matches!(e, TransportEvent::WriteRefused { .. }).then_some(())
    })
    .await;

    // With no program running the hub advertises again.
    transport.request(TransportRequest::Find { hub: hub.clone() });
    expect(&mut events, "Found again", secs(20), |e| {
        matches!(e, TransportEvent::Found { .. }).then_some(())
    })
    .await;
    transport.request(TransportRequest::StopFinding { hub });
}

/// Runs the host until the hub is in `state`, and returns the states it went
/// through on the way.
async fn until(host: &mut HubsHost, hub: &str, state: HubState, within: Duration) -> Vec<HubState> {
    let mut states = vec![];
    let wait = async {
        while host.hubs().state(hub).unwrap().0 != state {
            for output in host.next().await {
                match output {
                    Output::State { state, failure, .. } => {
                        println!("{:6} ms  {state:?} {failure:?}", host.now().as_millis());
                        states.push(state);
                    }
                    Output::Log { line, .. } => println!("          | {line}"),
                    _ => {}
                }
            }
        }
    };
    if tokio::time::timeout(within, wait).await.is_err() {
        panic!(
            "the hub is {:?}, not {state:?}, after {within:?}",
            host.hubs().state(hub).unwrap()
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
    let mut host = HubsHost::start(DownloadRecord::open(record.clone()).unwrap())
        .await
        .unwrap();
    host.apply(|hubs, now| hubs.set_hub(now, &hub, &PUPPET_HUB, vec![]))
        .unwrap();

    // Nothing records a download, so the program is downloaded.
    host.connect(&hub).unwrap();
    let states = until(&mut host, &hub, Ready, secs(60)).await;
    assert_eq!(states, [Downloading, Starting, Configuring, Ready]);

    // The beat keeps it ready.
    let kept = tokio::time::timeout(secs(8), until(&mut host, &hub, Disconnected, secs(60))).await;
    assert!(
        kept.is_err(),
        "the hub was lost: {:?}",
        host.hubs().state(&hub)
    );

    // Let go, its program ends by itself and the hub is found again; this
    // time the program is only started.
    host.disconnect(&hub).unwrap();
    host.connect(&hub).unwrap();
    let states = until(&mut host, &hub, Ready, secs(30)).await;
    assert_eq!(states, [Starting, Configuring, Ready]);

    // A changed configuration is taken in place.
    host.apply(|hubs, now| hubs.set_hub(now, &hub, &PUPPET_HUB, vec![1, 2, 3]))
        .unwrap();
    let kept = tokio::time::timeout(secs(4), until(&mut host, &hub, Configuring, secs(60))).await;
    assert!(
        kept.is_err(),
        "the hub left ready: {:?}",
        host.hubs().state(&hub)
    );
    assert_eq!(host.hubs().state(&hub), Some((Ready, None)));

    host.disconnect(&hub).unwrap();
    let _ = std::fs::remove_file(&record);
    host.released(secs(8)).await;
}
