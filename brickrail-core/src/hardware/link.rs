//! The link to one hub: what it takes to bring the hub from disconnected to
//! ready and to keep it there, by the hub protocol. See "Hardware state" and
//! "The hub protocol" in `docs/design/hubs.md`.
//!
//! The numbers and byte layouts here are also in the hub programs, in
//! `brickrail-core/hub-programs/hub_link.py`. Change both together. A host
//! only ever speaks to the program it carries, so they may change with
//! any build of the core, all but the place of the build digest in a status.

use serde::{Deserialize, Serialize};

use super::programs::{HubProgram, fnv1a32};
use super::pybricks::{self, HubCapabilities, ProfileVersion, PybricksEvent, command};
use super::transport::{HubInfo, TransportEvent, TransportRequest};
use super::{DownloadProgress, HardwareOutput};
use crate::primitives::HubID;
use crate::time::{Duration, Time};

/// The region of the program's buffer that one write fills with the beat and
/// the desired state.
pub const DESIRED_SIZE: usize = 152;
/// Where the configuration's region begins: its digest, then the
/// configuration.
pub const CONFIG_OFFSET: u16 = 152;
/// The most bytes a configuration may have.
pub const CONFIG_SIZE: usize = 148;
/// The bytes of a status before the report.
pub const STATUS_HEADER: usize = 10;

/// The longest the host leaves the beat unwritten.
pub const BEAT_INTERVAL: Duration = Duration::from_millis(300);
/// How long after a status the next one is overdue.
pub const STATUS_OVERDUE: Duration = Duration::from_millis(1500);
/// How long a started program has to send its first status.
pub const START_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a stopped program has to be reported as stopped.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a hub has to show the configuration it was sent.
pub const CONFIGURE_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a write may go unanswered.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// How far a hub is toward being ready to drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HubState {
    Disconnected,
    /// The transport looks for the hub by its name.
    Scanning,
    Connecting,
    Downloading,
    Starting,
    Configuring,
    Ready,
}

/// A hub became disconnected without the user asking for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct HubFailure {
    /// The hub state the hub was in when it failed.
    pub hub_state_when_failed: HubState,
    pub reason: HubFailureReason,
}

/// Why a hub became disconnected without the user asking for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HubFailureReason {
    /// The hub's firmware has no AppData.
    FirmwareTooOld,
    /// The hub cannot take the program or the protocol's writes.
    HubUnfit,
    /// The hub rejected part of the program.
    DownloadRejected,
    /// The program was downloaded and started, and reported nothing or
    /// another build digest.
    ProgramFailed,
    /// The hub never showed the configuration it was sent.
    ConfigurationNotTaken,
    /// No status arrived for too long.
    StatusOverdue,
    /// The program ended while the hub was connected.
    ProgramEnded,
    /// The hub left a write unanswered.
    Unresponsive,
    /// The connection ended, or while the hub was connecting could not be
    /// made.
    ConnectionEnded,
}

/// What a hub program sends: who it is, what configuration it has, and its
/// report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramStatus {
    /// The build digest of the program that sent it.
    pub build_digest: u32,
    /// The id of the current program start.
    pub start_id: u8,
    /// Why the program ended the time before; zero when it did not say.
    pub previous_end_reason: u8,
    /// The digest of the configuration the program has; zero for none.
    pub config_digest: u32,
    /// What the program reports of its own work, as its protocol encodes it.
    pub report: Vec<u8>,
}

impl ProgramStatus {
    /// `None` for what is no status, such as the message the firmware sends
    /// when a program opens its buffer.
    pub fn decode(bytes: &[u8]) -> Option<ProgramStatus> {
        let (header, report) = bytes.split_first_chunk::<STATUS_HEADER>()?;
        Some(ProgramStatus {
            build_digest: u32::from_le_bytes([header[0], header[1], header[2], header[3]]),
            start_id: header[4],
            previous_end_reason: header[5],
            config_digest: u32::from_le_bytes([header[6], header[7], header[8], header[9]]),
            report: report.to_vec(),
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = self.build_digest.to_le_bytes().to_vec();
        bytes.push(self.start_id);
        bytes.push(self.previous_end_reason);
        bytes.extend_from_slice(&self.config_digest.to_le_bytes());
        bytes.extend_from_slice(&self.report);
        bytes
    }
}

/// The digest by which a status shows which configuration a program has.
/// Never zero, which stands for none.
pub fn config_digest(config: &[u8]) -> u32 {
    fnv1a32(config).max(1)
}

/// The write that sets a hub's configuration.
pub fn config_write(config: &[u8]) -> Vec<u8> {
    let mut region = config_digest(config).to_le_bytes().to_vec();
    region.extend_from_slice(config);
    command::write_app_data(CONFIG_OFFSET, &region)
}

/// The write that carries the beat and the desired state.
pub fn desired_write(beat: u8, desired: &[u8]) -> Vec<u8> {
    let mut region = vec![beat];
    region.extend_from_slice(desired);
    command::write_app_data(0, &region)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkWrite {
    Stop,
    Download,
    Start,
    Config,
    Beat,
}

#[derive(Clone, Debug)]
enum LinkPhase {
    Disconnected,
    /// Waiting for the transport to find the hub by its name.
    /// `download_recorded` is the host's record of whether this hub was
    /// downloaded to.
    LookingForHub {
        download_recorded: bool,
    },
    Connecting {
        download_recorded: bool,
    },
    /// Ending a program whose build digest is not the current one, to download
    /// over it.
    Stopping {
        stop_sent: bool,
        timeout_from: Time,
    },
    Downloading {
        chunks: Vec<Vec<u8>>,
        next_chunk: usize,
    },
    /// `start_accepted` once the hub accepted the start command, which restarts
    /// the timeout.
    Starting {
        start_accepted: bool,
        timeout_from: Time,
    },
    Configuring {
        timeout_from: Time,
    },
    Ready,
}

/// What is known of one connection. New with every connect.
#[derive(Clone, Debug, Default)]
struct LinkConnection {
    /// The program was downloaded on this connection.
    downloaded_on_this_connection: bool,
    capabilities: Option<HubCapabilities>,
    /// The write the hub has not answered yet, and when it was sent.
    unanswered_write: Option<(LinkWrite, Time)>,
    beat: BeatState,
    config_write: ConfigWriteState,
    /// The latest status with the current build digest, and when it arrived.
    latest_status: Option<(Time, ProgramStatus)>,
    /// Whether the firmware last reported a program as running.
    program_running: Option<bool>,
    /// What the program printed since its last whole line.
    unfinished_stdout_line: Vec<u8>,
}

/// The beat, and whether the desired state it carries is still to be written.
#[derive(Clone, Debug, Default)]
struct BeatState {
    counter: u8,
    next_due: Time,
    desired_state_unwritten: bool,
}

/// How far the configuration is toward being written.
#[derive(Clone, Debug, Default)]
struct ConfigWriteState {
    unwritten: bool,
    /// Until when a ready hub may go on showing the configuration that was
    /// replaced in place.
    old_config_allowed_until: Option<Time>,
}

#[derive(Clone, Debug)]
pub struct HubLink {
    hub: HubID,
    /// The Bluetooth name the transport knows the hub by.
    hub_name: String,
    program: &'static HubProgram,
    config: Vec<u8>,
    desired_state: Vec<u8>,
    phase: LinkPhase,
    failure: Option<HubFailure>,
    connection: LinkConnection,
}

impl HubLink {
    pub fn new(
        hub: HubID,
        hub_name: String,
        program: &'static HubProgram,
        config: Vec<u8>,
    ) -> HubLink {
        assert!(config.len() <= CONFIG_SIZE, "configuration too long");
        HubLink {
            hub,
            hub_name,
            program,
            config,
            desired_state: vec![],
            phase: LinkPhase::Disconnected,
            failure: None,
            connection: LinkConnection::default(),
        }
    }

    pub fn hub_state(&self) -> HubState {
        match self.phase {
            LinkPhase::Disconnected => HubState::Disconnected,
            LinkPhase::LookingForHub { .. } => HubState::Scanning,
            LinkPhase::Connecting { .. } => HubState::Connecting,
            LinkPhase::Stopping { .. } | LinkPhase::Downloading { .. } => HubState::Downloading,
            LinkPhase::Starting { .. } => HubState::Starting,
            LinkPhase::Configuring { .. } => HubState::Configuring,
            LinkPhase::Ready => HubState::Ready,
        }
    }

    /// How far the download is, while its writes go to the hub.
    pub fn download_progress(&self) -> Option<DownloadProgress> {
        let LinkPhase::Downloading { chunks, next_chunk } = &self.phase else {
            return None;
        };
        Some(DownloadProgress {
            accepted_write_count: *next_chunk as u32,
            write_count: chunks.len() as u32,
        })
    }

    pub fn failure(&self) -> Option<HubFailure> {
        self.failure
    }

    pub fn hub_name(&self) -> &str {
        &self.hub_name
    }

    pub fn program(&self) -> &'static HubProgram {
        self.program
    }

    /// The report of the latest status, while the hub is ready.
    pub fn latest_report(&self) -> Option<&[u8]> {
        let (_, status) = self.connection.latest_status.as_ref()?;
        matches!(self.phase, LinkPhase::Ready).then_some(&status.report[..])
    }

    /// The id of the program start the hub is on, once it has said.
    pub fn start_id(&self) -> Option<u8> {
        let (_, status) = self.connection.latest_status.as_ref()?;
        Some(status.start_id)
    }

    /// Sets what the hub is to be configured with. A hub that has another
    /// configuration is sent this one in place.
    pub fn set_config(&mut self, config: Vec<u8>) {
        assert!(config.len() <= CONFIG_SIZE, "configuration too long");
        if config != self.config {
            self.config = config;
            if matches!(self.phase, LinkPhase::Configuring { .. } | LinkPhase::Ready) {
                self.connection.config_write.unwritten = true;
            }
        }
    }

    /// Sets the desired state, which is written with the next beat. It says
    /// its own length: a shorter one leaves the end of a longer one in the
    /// hub's buffer.
    pub fn set_desired_state(&mut self, desired_state: Vec<u8>) {
        assert!(desired_state.len() < DESIRED_SIZE, "desired state too long");
        if desired_state != self.desired_state {
            self.desired_state = desired_state;
            self.connection.beat.desired_state_unwritten = true;
        }
    }

    /// The user asks for the hub. `download_recorded` is the host's record of
    /// whether this hub was downloaded to.
    pub fn connect(&mut self, download_recorded: bool, outputs: &mut Vec<HardwareOutput>) {
        if !matches!(self.phase, LinkPhase::Disconnected) {
            return;
        }
        self.failure = None;
        self.connection = LinkConnection::default();
        self.phase = LinkPhase::LookingForHub { download_recorded };
        self.push_transport_request(
            TransportRequest::Find {
                hub: self.hub_name.clone(),
            },
            outputs,
        );
    }

    /// The user lets the hub go.
    pub fn disconnect(&mut self, outputs: &mut Vec<HardwareOutput>) {
        self.release_hub(outputs);
        self.failure = None;
    }

    fn disconnect_with_failure(
        &mut self,
        reason: HubFailureReason,
        outputs: &mut Vec<HardwareOutput>,
    ) {
        let hub_state_when_failed = self.hub_state();
        self.release_hub(outputs);
        self.failure = Some(HubFailure {
            hub_state_when_failed,
            reason,
        });
    }

    fn release_hub(&mut self, outputs: &mut Vec<HardwareOutput>) {
        let hub = self.hub_name.clone();
        match self.phase {
            LinkPhase::Disconnected => {}
            LinkPhase::LookingForHub { .. } => {
                self.push_transport_request(TransportRequest::StopFinding { hub }, outputs)
            }
            _ => self.push_transport_request(TransportRequest::Disconnect { hub }, outputs),
        }
        self.phase = LinkPhase::Disconnected;
        self.connection.unanswered_write = None;
    }

    fn push_transport_request(&self, request: TransportRequest, outputs: &mut Vec<HardwareOutput>) {
        outputs.push(HardwareOutput::Transport(request));
    }

    fn push_log_line(&self, line: String, outputs: &mut Vec<HardwareOutput>) {
        outputs.push(HardwareOutput::Log {
            hub: self.hub,
            line,
        });
    }

    /// Takes what the transport reports of this hub. `run_timeouts_and_writes` follows.
    pub fn handle_transport_event(
        &mut self,
        now: Time,
        event: TransportEvent,
        outputs: &mut Vec<HardwareOutput>,
    ) {
        match event {
            // Discovery is the component's, not a link's.
            TransportEvent::Discovered { .. } => {}
            TransportEvent::Found { hub } => {
                if let LinkPhase::LookingForHub { download_recorded } = self.phase {
                    self.phase = LinkPhase::Connecting { download_recorded };
                    self.push_transport_request(TransportRequest::Connect { hub }, outputs);
                }
            }
            TransportEvent::Connected { info, .. } => {
                if let LinkPhase::Connecting { download_recorded } = self.phase {
                    self.handle_connected(now, download_recorded, &info, outputs);
                }
            }
            TransportEvent::WriteAccepted { .. } => self.handle_write_accepted(now, outputs),
            TransportEvent::WriteRejected { .. } => self.handle_write_rejected(now, outputs),
            TransportEvent::Notification { bytes, .. } => {
                self.handle_notification(now, &bytes, outputs)
            }
            TransportEvent::Disconnected { .. } => {
                // While looking for the hub there is no connection to end:
                // this answers an earlier request to let the hub go.
                if !matches!(
                    self.phase,
                    LinkPhase::Disconnected | LinkPhase::LookingForHub { .. }
                ) {
                    self.failure = Some(HubFailure {
                        hub_state_when_failed: self.hub_state(),
                        reason: HubFailureReason::ConnectionEnded,
                    });
                    self.phase = LinkPhase::Disconnected;
                    self.connection.unanswered_write = None;
                }
            }
        }
    }

    fn handle_connected(
        &mut self,
        now: Time,
        download_recorded: bool,
        info: &HubInfo,
        outputs: &mut Vec<HardwareOutput>,
    ) {
        if !ProfileVersion::decode(&info.profile).is_ok_and(ProfileVersion::has_app_data) {
            return self.disconnect_with_failure(HubFailureReason::FirmwareTooOld, outputs);
        }
        let fit = HubCapabilities::decode(&info.capabilities)
            .ok()
            .filter(|c| c.takes_multi_mpy_v6() && c.max_app_data_write() >= DESIRED_SIZE);
        let Some(capabilities) = fit else {
            return self.disconnect_with_failure(HubFailureReason::HubUnfit, outputs);
        };
        self.connection.capabilities = Some(capabilities);
        if download_recorded {
            self.phase = LinkPhase::Starting {
                start_accepted: false,
                timeout_from: now,
            };
        } else {
            self.begin_download(outputs);
        }
    }

    fn begin_download(&mut self, outputs: &mut Vec<HardwareOutput>) {
        let capabilities = self.connection.capabilities.expect("connected");
        match pybricks::download_writes(self.program.blob, &capabilities) {
            Ok(chunks) => {
                self.phase = LinkPhase::Downloading {
                    chunks,
                    next_chunk: 0,
                }
            }
            Err(_) => self.disconnect_with_failure(HubFailureReason::HubUnfit, outputs),
        }
    }

    /// The started program reported nothing, or another build digest.
    fn handle_unusable_program(&mut self, now: Time, outputs: &mut Vec<HardwareOutput>) {
        if self.connection.downloaded_on_this_connection {
            self.disconnect_with_failure(HubFailureReason::ProgramFailed, outputs);
        } else {
            self.phase = LinkPhase::Stopping {
                stop_sent: false,
                timeout_from: now,
            };
        }
    }

    fn handle_write_accepted(&mut self, now: Time, outputs: &mut Vec<HardwareOutput>) {
        let Some((write, _)) = self.connection.unanswered_write.take() else {
            return;
        };
        match (write, &mut self.phase) {
            (LinkWrite::Download, LinkPhase::Downloading { chunks, next_chunk }) => {
                *next_chunk += 1;
                if *next_chunk == chunks.len() {
                    self.connection.downloaded_on_this_connection = true;
                    outputs.push(HardwareOutput::Downloaded {
                        hub_name: self.hub_name.clone(),
                    });
                    self.phase = LinkPhase::Starting {
                        start_accepted: false,
                        timeout_from: now,
                    };
                }
            }
            (
                LinkWrite::Start,
                LinkPhase::Starting {
                    start_accepted,
                    timeout_from,
                },
            ) => {
                *start_accepted = true;
                *timeout_from = now;
                self.connection.beat.next_due = now;
            }
            (LinkWrite::Stop, LinkPhase::Stopping { timeout_from, .. }) => *timeout_from = now,
            _ => {}
        }
    }

    fn handle_write_rejected(&mut self, now: Time, outputs: &mut Vec<HardwareOutput>) {
        let Some((write, _)) = self.connection.unanswered_write.take() else {
            return;
        };
        match write {
            LinkWrite::Download => {
                self.disconnect_with_failure(HubFailureReason::DownloadRejected, outputs)
            }
            // There is nothing to start.
            LinkWrite::Start => self.handle_unusable_program(now, outputs),
            LinkWrite::Stop => {
                self.disconnect_with_failure(HubFailureReason::Unresponsive, outputs)
            }
            LinkWrite::Config => self.connection.config_write.unwritten = true,
            // The beat is written again when it is next due. A hub that is
            // gone shows by its status.
            LinkWrite::Beat => {}
        }
    }

    fn handle_notification(&mut self, now: Time, bytes: &[u8], outputs: &mut Vec<HardwareOutput>) {
        match PybricksEvent::decode(bytes) {
            Ok(PybricksEvent::Status { flags }) => {
                self.connection.program_running = Some(flags.program_running());
            }
            Ok(PybricksEvent::Stdout(text)) => {
                self.connection
                    .unfinished_stdout_line
                    .extend_from_slice(&text);
                while let Some(end) = self
                    .connection
                    .unfinished_stdout_line
                    .iter()
                    .position(|&b| b == b'\n')
                {
                    let line: Vec<u8> = self
                        .connection
                        .unfinished_stdout_line
                        .drain(..=end)
                        .collect();
                    let line = String::from_utf8_lossy(&line).trim_end().to_string();
                    self.push_log_line(line, outputs);
                }
            }
            Ok(PybricksEvent::AppData(data)) => {
                if let Some(status) = ProgramStatus::decode(&data) {
                    self.handle_program_status(now, status, outputs);
                }
            }
            Ok(PybricksEvent::Other { .. }) | Err(_) => {}
        }
    }

    fn handle_program_status(
        &mut self,
        now: Time,
        status: ProgramStatus,
        outputs: &mut Vec<HardwareOutput>,
    ) {
        let current = status.build_digest == self.program.build_digest;
        match self.phase {
            LinkPhase::Starting { .. } if current => {
                if status.previous_end_reason != 0 {
                    self.push_log_line(
                        format!(
                            "the program last ended with reason {}",
                            status.previous_end_reason
                        ),
                        outputs,
                    );
                }
                self.connection.config_write.unwritten = true;
                self.phase = LinkPhase::Configuring { timeout_from: now };
            }
            LinkPhase::Starting { .. } => return self.handle_unusable_program(now, outputs),
            LinkPhase::Configuring { .. } | LinkPhase::Ready if current => {}
            LinkPhase::Configuring { .. } | LinkPhase::Ready => {
                return self.disconnect_with_failure(HubFailureReason::ProgramFailed, outputs);
            }
            _ => return,
        }
        let shown = status.config_digest == config_digest(&self.config);
        let connection = &mut self.connection;
        connection.latest_status = Some((now, status));

        let written = !connection.config_write.unwritten
            && !matches!(connection.unanswered_write, Some((LinkWrite::Config, _)));
        if written && shown {
            connection.config_write.old_config_allowed_until = None;
            self.phase = LinkPhase::Ready;
        } else if matches!(self.phase, LinkPhase::Ready)
            && written
            && connection.config_write.old_config_allowed_until.is_none()
        {
            // Not the expected configuration, and none is on its way: the
            // program lost it, as it does when it restarts.
            connection.config_write.unwritten = true;
            self.phase = LinkPhase::Configuring { timeout_from: now };
        }
    }

    /// Acts on what time and the inputs so far have brought: gives up where
    /// something is overdue and writes what is due. Called after every
    /// input.
    pub fn run_timeouts_and_writes(&mut self, now: Time, outputs: &mut Vec<HardwareOutput>) {
        if let Some((_, sent)) = self.connection.unanswered_write
            && now >= sent + WRITE_TIMEOUT
        {
            return self.disconnect_with_failure(HubFailureReason::Unresponsive, outputs);
        }
        match self.phase {
            LinkPhase::Starting {
                start_accepted: true,
                timeout_from,
            } if now >= timeout_from + START_TIMEOUT => {
                self.handle_unusable_program(now, outputs);
            }
            LinkPhase::Stopping {
                stop_sent: true,
                timeout_from,
            } if self.connection.unanswered_write.is_none() => {
                if self.connection.program_running == Some(false)
                    || now >= timeout_from + STOP_TIMEOUT
                {
                    self.begin_download(outputs);
                }
            }
            LinkPhase::Configuring { timeout_from } if now >= timeout_from + CONFIGURE_TIMEOUT => {
                return self
                    .disconnect_with_failure(HubFailureReason::ConfigurationNotTaken, outputs);
            }
            _ => {}
        }
        if matches!(self.phase, LinkPhase::Configuring { .. } | LinkPhase::Ready) {
            if self.connection.program_running == Some(false) {
                return self.disconnect_with_failure(HubFailureReason::ProgramEnded, outputs);
            }
            if let Some((last, _)) = self.connection.latest_status
                && now >= last + STATUS_OVERDUE
            {
                return self.disconnect_with_failure(HubFailureReason::StatusOverdue, outputs);
            }
        }
        if matches!(self.phase, LinkPhase::Ready)
            && self
                .connection
                .config_write
                .old_config_allowed_until
                .is_some_and(|until| now >= until)
        {
            self.connection.config_write.old_config_allowed_until = None;
            self.connection.config_write.unwritten = true;
            self.phase = LinkPhase::Configuring { timeout_from: now };
        }
        self.send_next_write(now, outputs);
    }

    /// Sends the next write, if the hub has answered the one before.
    fn send_next_write(&mut self, now: Time, outputs: &mut Vec<HardwareOutput>) {
        if self.connection.unanswered_write.is_some() {
            return;
        }
        let connection = &mut self.connection;
        let beat_due = connection.beat.desired_state_unwritten || now >= connection.beat.next_due;
        let (write, bytes) = match &mut self.phase {
            LinkPhase::Stopping { stop_sent, .. } if !*stop_sent => {
                *stop_sent = true;
                (LinkWrite::Stop, command::stop_user_program())
            }
            LinkPhase::Downloading { chunks, next_chunk } => {
                (LinkWrite::Download, chunks[*next_chunk].clone())
            }
            LinkPhase::Starting {
                start_accepted: false,
                ..
            } => (LinkWrite::Start, command::start_user_program()),
            LinkPhase::Configuring { .. } | LinkPhase::Ready
                if connection.config_write.unwritten =>
            {
                connection.config_write.unwritten = false;
                if matches!(self.phase, LinkPhase::Ready) {
                    connection.config_write.old_config_allowed_until = Some(now + STATUS_OVERDUE);
                }
                (LinkWrite::Config, config_write(&self.config))
            }
            // The beat starts with the program, which ends without it.
            LinkPhase::Starting {
                start_accepted: true,
                ..
            }
            | LinkPhase::Configuring { .. }
            | LinkPhase::Ready
                if beat_due =>
            {
                connection.beat.counter = connection.beat.counter.wrapping_add(1);
                connection.beat.desired_state_unwritten = false;
                connection.beat.next_due = now + BEAT_INTERVAL;
                (
                    LinkWrite::Beat,
                    desired_write(connection.beat.counter, &self.desired_state),
                )
            }
            _ => return,
        };
        connection.unanswered_write = Some((write, now));
        let hub = self.hub_name.clone();
        self.push_transport_request(TransportRequest::Write { hub, bytes }, outputs);
    }

    /// When this link next has something to do without an input.
    pub fn next_wake_time(&self) -> Option<Time> {
        let connection = &self.connection;
        let mut times = vec![];
        match connection.unanswered_write {
            Some((_, sent)) => times.push(sent + WRITE_TIMEOUT),
            None => {
                if matches!(
                    self.phase,
                    LinkPhase::Starting {
                        start_accepted: true,
                        ..
                    } | LinkPhase::Configuring { .. }
                        | LinkPhase::Ready
                ) {
                    times.push(connection.beat.next_due);
                }
            }
        }
        match self.phase {
            LinkPhase::Starting {
                start_accepted: true,
                timeout_from,
            } => times.push(timeout_from + START_TIMEOUT),
            LinkPhase::Stopping {
                stop_sent: true,
                timeout_from,
            } => times.push(timeout_from + STOP_TIMEOUT),
            LinkPhase::Configuring { timeout_from } => times.push(timeout_from + CONFIGURE_TIMEOUT),
            _ => {}
        }
        if matches!(self.phase, LinkPhase::Configuring { .. } | LinkPhase::Ready) {
            times.extend(
                connection
                    .latest_status
                    .as_ref()
                    .map(|(last, _)| *last + STATUS_OVERDUE),
            );
            times.extend(connection.config_write.old_config_allowed_until);
        }
        times.into_iter().min()
    }
}
