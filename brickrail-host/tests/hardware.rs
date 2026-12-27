//! Checks against a real hub. They need a powered Pybricks hub that runs no
//! program and nobody's hands, and are skipped unless asked for:
//!
//!     just test-hw <hub name>

use std::time::Duration;

use brickrail_core::hubs::pybricks::{Capabilities, Event, ProfileVersion, command};
use brickrail_core::hubs::transport::{TransportEvent, TransportRequest};
use brickrail_host::ble::BleTransport;
use tokio::sync::mpsc::UnboundedReceiver;

fn hub_name() -> String {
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

    transport.request(TransportRequest::Disconnect { hub: hub.clone() });
    expect(&mut events, "Disconnected", secs(3), |e| {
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
