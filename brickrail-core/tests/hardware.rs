//! Boundary tests of the hardware component against fake hubs: what it takes a
//! hub through on the way to ready, and what it makes of a hub that fails.

use brickrail_core::hardware::link::{BEAT_INTERVAL, STATUS_OVERDUE};
use brickrail_core::hardware::programs::PUPPET_HUB;
use brickrail_core::hardware::transport::TransportRequest;
use brickrail_core::hardware::{
    DownloadProgress, HardwareMirror, HardwareOutput, HardwareStateChange, HubFailure,
    HubFailureReason, HubState,
};
use brickrail_core::testing::hardware::{
    END_BEAT_SILENT, END_HOST_GONE, FakeHub, HardwareHarness, program_with_build_digest,
};
use brickrail_core::time::Duration;

use HubState::*;

const HUB: &str = "train hub";

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn secs(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

/// The failure of a hub that failed in a hub state for a reason.
fn failed_when(hub_state_when_failed: HubState, reason: HubFailureReason) -> Option<HubFailure> {
    Some(HubFailure {
        hub_state_when_failed,
        reason,
    })
}

/// How far the download to the hub was, each time the component said so.
fn reported_download_progress(h: &HardwareHarness) -> Vec<Option<DownloadProgress>> {
    let reported = h.outputs.iter().filter_map(|(_, output)| match output {
        HardwareOutput::StateChanged(HardwareStateChange::HubDownloadProgressed {
            progress,
            ..
        }) => Some(*progress),
        _ => None,
    });
    reported.collect()
}

/// A harness whose hub is ready, downloaded to and recorded as such.
fn ready() -> HardwareHarness {
    let mut h = HardwareHarness::with_hub(HUB, FakeHub::default());
    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(10));
    h
}

fn writes(h: &HardwareHarness) -> usize {
    h.air
        .requests
        .iter()
        .filter(|(_, request)| matches!(request, TransportRequest::Write { .. }))
        .count()
}

#[test]
fn a_download_says_how_far_it_is_with_every_write_the_hub_accepts() {
    let h = ready();
    let reported = reported_download_progress(&h);
    let (ended, written) = reported.split_last().unwrap();
    assert_eq!(*ended, None, "the download is over");
    let write_count = written.len() as u32;
    assert!(write_count > 2);
    for (accepted_write_count, progress) in (0..).zip(written) {
        let expected = DownloadProgress {
            accepted_write_count,
            write_count,
        };
        assert_eq!(*progress, Some(expected));
    }
    assert!(h.mirror.download_progress.is_empty());
}

#[test]
fn a_new_hub_is_downloaded_to_started_configured_and_ready() {
    let mut h = HardwareHarness::with_hub(HUB, FakeHub::default());
    assert_eq!(h.hub_state(HUB), Disconnected);

    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(10));

    assert_eq!(
        h.reported_states(HUB),
        [
            Scanning,
            Connecting,
            Downloading,
            Starting,
            Configuring,
            Ready
        ]
    );
    assert_eq!(h.hub_failure(HUB), None);
    assert_eq!(
        h.air.hub(HUB).stored_program.as_deref(),
        Some(PUPPET_HUB.blob)
    );
    assert!(h.download_record.contains(HUB));
    assert_eq!(h.air.hub(HUB).config(), Some(&[0u8; 148][..]));
}

#[test]
fn a_hub_downloaded_to_before_is_only_started() {
    let mut h = ready();
    h.disconnect(HUB);
    h.run_for(secs(1));
    assert!(!h.air.hub(HUB).is_program_running());
    h.outputs.clear();

    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(10));

    assert_eq!(
        h.reported_states(HUB),
        [Scanning, Connecting, Starting, Configuring, Ready]
    );
    assert_eq!(h.air.hub(HUB).program_start_count, 2);
}

#[test]
fn a_program_is_not_started_on_a_hub_never_downloaded_to() {
    // The hub holds the current program, but nothing records who put it
    // there.
    let mut h = HardwareHarness::with_hub(HUB, FakeHub::holding_program(&PUPPET_HUB));
    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(10));

    assert_eq!(
        h.reported_states(HUB),
        [
            Scanning,
            Connecting,
            Downloading,
            Starting,
            Configuring,
            Ready
        ]
    );
    assert_eq!(h.air.hub(HUB).program_start_count, 1);
}

#[test]
fn a_hub_holding_another_build_is_downloaded_to_again() {
    let mut hub = FakeHub::default();
    hub.stored_program = Some(program_with_build_digest(PUPPET_HUB.build_digest ^ 1));
    let mut h = HardwareHarness::with_hub(HUB, hub);
    h.download_record.insert(HUB.to_string());

    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(15));

    assert_eq!(
        h.reported_states(HUB),
        [
            Scanning,
            Connecting,
            Starting,
            Downloading,
            Starting,
            Configuring,
            Ready
        ]
    );
    assert_eq!(
        h.air.hub(HUB).stored_program.as_deref(),
        Some(PUPPET_HUB.blob)
    );
}

#[test]
fn a_hub_whose_program_reports_nothing_is_downloaded_to_again() {
    let mut hub = FakeHub::default();
    hub.stored_program = Some(b"somebody else's program".to_vec());
    let mut h = HardwareHarness::with_hub(HUB, hub);
    h.download_record.insert(HUB.to_string());

    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(20));

    assert_eq!(
        h.reported_states(HUB),
        [
            Scanning,
            Connecting,
            Starting,
            Downloading,
            Starting,
            Configuring,
            Ready
        ]
    );
}

#[test]
fn a_recorded_hub_that_holds_no_program_is_downloaded_to_again() {
    let mut h = HardwareHarness::with_hub(HUB, FakeHub::default());
    h.download_record.insert(HUB.to_string());

    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(15));

    assert_eq!(
        h.air.hub(HUB).stored_program.as_deref(),
        Some(PUPPET_HUB.blob)
    );
}

#[test]
fn a_program_that_reports_nothing_after_its_download_has_failed() {
    let mut hub = FakeHub::default();
    hub.sends_no_status = true;
    let mut h = HardwareHarness::with_hub(HUB, hub);

    h.connect(HUB);
    h.run_until_state(HUB, Disconnected, secs(15));

    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Starting, HubFailureReason::ProgramFailed)
    );
    assert_eq!(
        h.reported_states(HUB),
        [Scanning, Connecting, Downloading, Starting, Disconnected]
    );
    assert!(!h.air.hub(HUB).is_connected());
}

#[test]
fn a_firmware_without_app_data_is_a_failure() {
    let mut hub = FakeHub::default();
    hub.profile_version = "1.3.0";
    let mut h = HardwareHarness::with_hub(HUB, hub);

    h.connect(HUB);
    h.run_until_state(HUB, Disconnected, secs(5));

    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Connecting, HubFailureReason::FirmwareTooOld)
    );
    assert_eq!(h.air.hub(HUB).stored_program, None);
    assert!(!h.air.hub(HUB).is_connected());
}

#[test]
fn a_hub_with_writes_too_short_for_the_protocol_is_unfit() {
    let mut hub = FakeHub::default();
    hub.max_write_size = 100;
    let mut h = HardwareHarness::with_hub(HUB, hub);

    h.connect(HUB);
    h.run_until_state(HUB, Disconnected, secs(5));

    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Connecting, HubFailureReason::HubUnfit)
    );
}

#[test]
fn a_rejected_download_is_a_failure() {
    let mut hub = FakeHub::default();
    hub.rejects_writes = true;
    let mut h = HardwareHarness::with_hub(HUB, hub);

    h.connect(HUB);
    h.run_until_state(HUB, Disconnected, secs(5));

    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Downloading, HubFailureReason::DownloadRejected)
    );
    assert!(!h.download_record.contains(HUB));
}

#[test]
fn a_download_cut_short_leaves_no_program_and_is_done_over() {
    let mut h = HardwareHarness::with_hub(HUB, FakeHub::default());
    h.connect(HUB);
    h.run_until_state(HUB, Downloading, secs(5));
    h.run_for(ms(500));
    h.air.power_off(h.now, HUB);
    h.run_for(ms(100));

    assert_eq!(h.hub_state(HUB), Disconnected);
    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Downloading, HubFailureReason::ConnectionEnded)
    );
    assert_eq!(h.air.hub(HUB).stored_program, None);
    assert!(!h.download_record.contains(HUB));

    h.air.power_on(h.now, HUB);
    h.connect(HUB);
    assert_eq!(
        h.hub_failure(HUB),
        None,
        "a failure stands until the next connect"
    );
    h.run_until_state(HUB, Ready, secs(10));
    assert_eq!(
        h.air.hub(HUB).stored_program.as_deref(),
        Some(PUPPET_HUB.blob)
    );
}

#[test]
fn the_beat_keeps_a_ready_hub_alive() {
    let mut h = ready();
    h.outputs.clear();
    let (writes_before, beats_before) = (writes(&h), h.air.hub(HUB).beat_count);

    h.run_for(secs(60));

    assert_eq!(h.hub_state(HUB), Ready);
    assert!(
        h.outputs
            .iter()
            .all(|(_, o)| matches!(o, HardwareOutput::Transport(_)))
    );
    assert_eq!(h.air.hub(HUB).program_start_count, 1);
    // Several times a second, and never faster than a write is answered.
    let written = (writes(&h) - writes_before) as u64;
    let expected = 60_000 / BEAT_INTERVAL.as_millis() as u64;
    assert!(
        (expected - 2..=expected).contains(&written),
        "{written} writes"
    );
    assert_eq!((h.air.hub(HUB).beat_count - beats_before) as u64, written);
}

#[test]
fn a_hub_carried_out_of_range_is_lost_and_its_program_ends() {
    let mut h = ready();
    h.air.move_out_of_range(h.now, HUB);
    let gone = h.now;

    h.run_until_state(HUB, Disconnected, secs(3));

    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Ready, HubFailureReason::StatusOverdue)
    );
    let took = h.now.since(gone);
    assert!(
        took >= STATUS_OVERDUE - ms(200) && took <= STATUS_OVERDUE + ms(50),
        "{took:?}"
    );
    assert!(
        h.air
            .requests
            .iter()
            .any(|(_, r)| matches!(r, TransportRequest::Disconnect { .. })),
        "the component disconnects a hub whose status is overdue"
    );

    h.run_for(secs(2));
    assert!(!h.air.hub(HUB).is_program_running());
    assert_eq!(h.air.hub(HUB).last_end_reason, END_BEAT_SILENT);
}

#[test]
fn a_hub_switched_off_is_lost() {
    let mut h = ready();
    h.air.power_off(h.now, HUB);
    h.run_for(ms(50));

    assert_eq!(h.hub_state(HUB), Disconnected);
    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Ready, HubFailureReason::ConnectionEnded)
    );

    // It stays disconnected: a hub is connected again only when the user
    // asks.
    h.air.power_on(h.now, HUB);
    let requests = h.air.requests.len();
    h.run_for(secs(10));
    assert_eq!(h.hub_state(HUB), Disconnected);
    assert_eq!(h.air.requests.len(), requests);
}

#[test]
fn a_program_that_ends_while_connected_is_a_failure() {
    let mut h = ready();
    // The hub goes deaf to the beat, as a program stuck in a loop would.
    h.air.hub_mut(HUB).rejects_writes = true;
    h.run_until_state(HUB, Disconnected, secs(3));

    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Ready, HubFailureReason::ProgramEnded)
    );
    assert_eq!(h.air.hub(HUB).last_end_reason, END_BEAT_SILENT);
}

#[test]
fn a_disconnect_the_user_asks_for_is_no_failure_and_frees_the_hub() {
    let mut h = ready();
    h.disconnect(HUB);

    assert_eq!(h.hub_state(HUB), Disconnected);
    assert_eq!(h.hub_failure(HUB), None);

    // The program notices its host is gone and ends, so the hub can be
    // found again.
    h.run_for(ms(500));
    assert!(!h.air.hub(HUB).is_program_running());
    assert_eq!(h.air.hub(HUB).last_end_reason, END_HOST_GONE);
    h.connect(HUB);
    h.run_until_state(HUB, Ready, secs(10));
    assert!(
        h.log_lines(HUB)
            .iter()
            .any(|line| line.contains("reason 2"))
    );
}

#[test]
fn giving_up_the_search_stops_it() {
    let mut h = HardwareHarness::with_hub(HUB, FakeHub::default());
    h.air.power_off(h.now, HUB);
    h.connect(HUB);
    h.run_for(secs(120));
    assert_eq!(h.hub_state(HUB), Scanning, "scanning does not fail");

    h.disconnect(HUB);
    assert_eq!(h.hub_state(HUB), Disconnected);
    h.air.power_on(h.now, HUB);
    h.run_for(secs(5));
    assert_eq!(h.hub_state(HUB), Disconnected);
    assert!(!h.air.hub(HUB).is_connected());
}

#[test]
fn a_configuration_changed_while_ready_is_sent_in_place() {
    let mut h = ready();
    h.outputs.clear();

    h.set_hub(HUB, &PUPPET_HUB, vec![1, 2, 3]);
    h.run_for(secs(1));

    assert_eq!(h.reported_states(HUB), [], "the hub stays ready");
    assert_eq!(h.hub_state(HUB), Ready);
    assert_eq!(&h.air.hub(HUB).config().unwrap()[..4], [1, 2, 3, 0]);
}

#[test]
fn a_hub_that_never_shows_its_configuration_is_a_failure() {
    let mut hub = FakeHub::default();
    hub.ignores_config = true;
    let mut h = HardwareHarness::with_hub(HUB, hub);

    h.connect(HUB);
    h.run_until_state(HUB, Disconnected, secs(15));

    assert_eq!(
        h.hub_failure(HUB),
        failed_when(Configuring, HubFailureReason::ConfigurationNotTaken)
    );
    assert_eq!(
        h.reported_states(HUB),
        [
            Scanning,
            Connecting,
            Downloading,
            Starting,
            Configuring,
            Disconnected
        ]
    );
}

#[test]
fn a_ready_hub_that_stops_showing_a_new_configuration_goes_back_to_configuring() {
    let mut h = ready();
    h.air.hub_mut(HUB).ignores_config = true;
    h.outputs.clear();

    h.set_hub(HUB, &PUPPET_HUB, vec![9]);
    h.run_for(STATUS_OVERDUE - ms(100));
    assert_eq!(h.hub_state(HUB), Ready, "it has as long as a status has");
    h.run_for(ms(200));
    assert_eq!(h.hub_state(HUB), Configuring);

    h.air.hub_mut(HUB).ignores_config = false;
    h.run_until_state(HUB, Ready, secs(2));
}

#[test]
fn a_program_that_restarted_is_configured_again() {
    let mut h = ready();
    h.outputs.clear();

    h.air.restart_program(h.now, HUB);
    h.run_for(secs(2));

    assert_eq!(h.reported_states(HUB), [Configuring, Ready]);
    assert_eq!(h.air.hub(HUB).program_start_count, 2);
}

#[test]
fn the_desired_state_reaches_the_hub_at_once_and_stays() {
    let mut h = ready();
    h.run_for(ms(50));

    h.set_desired_state(HUB, vec![7, 8, 9]);
    // One write, not the wait for the next beat.
    h.run_for(ms(250));
    assert_eq!(&h.air.hub(HUB).desired_state().unwrap()[..4], [7, 8, 9, 0]);

    h.run_for(secs(5));
    assert_eq!(&h.air.hub(HUB).desired_state().unwrap()[..4], [7, 8, 9, 0]);
    assert_eq!(h.hub_state(HUB), Ready);
}

#[test]
fn what_the_program_prints_is_logged_line_by_line() {
    let mut h = ready();
    h.air.print_from_program(h.now, HUB, "Traceback (most rec");
    h.air
        .print_from_program(h.now, HUB, "ent call last):\r\n  File");
    h.run_for(ms(10));

    assert_eq!(h.log_lines(HUB), ["Traceback (most recent call last):"]);
    h.air.print_from_program(h.now, HUB, " \"x.py\"\n");
    h.run_for(ms(10));
    assert_eq!(h.log_lines(HUB).last(), Some(&"  File \"x.py\""));
}

#[test]
fn hubs_are_brought_up_side_by_side() {
    let mut h = HardwareHarness::with_hub("a", FakeHub::default());
    h.air.add_hub("b", FakeHub::default());
    h.set_hub("b", &PUPPET_HUB, vec![5]);

    h.connect("a");
    h.connect("b");
    h.run_until_state("a", Ready, secs(10));
    h.run_until_state("b", Ready, secs(1));
    h.air.power_off(h.now, "a");
    h.run_for(secs(5));

    assert_eq!(h.hub_state("a"), Disconnected);
    assert_eq!(h.hub_state("b"), Ready);
}

#[test]
fn a_removed_hub_is_let_go() {
    let mut h = ready();
    let hub = h.hub_id(HUB);
    h.remove_hub(HUB);
    h.run_for(secs(1));

    assert_eq!(h.hardware.hub_status(hub), None);
    assert!(!h.air.hub(HUB).is_connected());
    assert_eq!(h.mirror, HardwareMirror::default());
}
