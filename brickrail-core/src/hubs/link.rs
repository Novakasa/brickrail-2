//! The link to one hub: what it takes to bring the hub from disconnected to
//! ready and to keep it there, by the hub protocol. See "Hardware state" and
//! "The hub protocol" in `docs/design/hubs.md`.
//!
//! The numbers and byte layouts here are also in the hub programs, in
//! `brickrail-core/hub-programs/hub_link.py`. Change both together. A host
//! only ever speaks to a program of its own build, so they may change with
//! any build, all but the place of the build in a status.

use serde::{Deserialize, Serialize};

use super::Output;
use super::programs::{Program, fnv1a32};
use super::pybricks::{self, Capabilities, Event, ProfileVersion, command};
use super::transport::{HubInfo, TransportEvent, TransportRequest};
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
    Connecting,
    Downloading,
    Starting,
    Configuring,
    Ready,
}

/// Why a hub became disconnected without the user asking for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Failure {
    /// The hub's firmware has no AppData.
    FirmwareTooOld,
    /// The hub cannot take the program or the protocol's writes.
    HubUnfit,
    /// The hub refused part of the program.
    DownloadRefused,
    /// The program was downloaded and started, and reported nothing or
    /// another build.
    ProgramFailed,
    /// The hub never showed the configuration it was sent.
    ConfigurationNotTaken,
    /// No status arrived for too long.
    StatusOverdue,
    /// The program ended while the hub was connected.
    ProgramEnded,
    /// The hub left a write unanswered.
    Unresponsive,
    /// The connection ended, or could not be made.
    ConnectionLost,
}

/// What a hub program sends: who it is, what configuration it has, and its
/// report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub build: u32,
    /// The id of the current program start.
    pub start: u8,
    /// Why the program ended the time before; zero when it did not say.
    pub ended: u8,
    /// The digest of the configuration the program has; zero for none.
    pub config: u32,
    pub report: Vec<u8>,
}

impl Status {
    /// `None` for what is no status, such as the message the firmware sends
    /// when a program opens its buffer.
    pub fn decode(bytes: &[u8]) -> Option<Status> {
        let (header, report) = bytes.split_first_chunk::<STATUS_HEADER>()?;
        Some(Status {
            build: u32::from_le_bytes([header[0], header[1], header[2], header[3]]),
            start: header[4],
            ended: header[5],
            config: u32::from_le_bytes([header[6], header[7], header[8], header[9]]),
            report: report.to_vec(),
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = self.build.to_le_bytes().to_vec();
        bytes.push(self.start);
        bytes.push(self.ended);
        bytes.extend_from_slice(&self.config.to_le_bytes());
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
enum Write {
    Stop,
    Download,
    Start,
    Config,
    Beat,
}

#[derive(Debug)]
enum Phase {
    Disconnected,
    Finding,
    Connecting,
    /// Ending a program that is not the current build, to download over it.
    Stopping {
        asked: bool,
        since: Time,
    },
    Downloading {
        writes: Vec<Vec<u8>>,
        next: usize,
    },
    /// `asked` once the hub took the start command; `since` then.
    Starting {
        asked: bool,
        since: Time,
    },
    Configuring {
        since: Time,
    },
    Ready,
}

/// What is known of one connection. New with every connect.
#[derive(Debug, Default)]
struct Connection {
    /// The host's record has this hub as downloaded to.
    recorded: bool,
    /// The program was downloaded on this connection.
    downloaded: bool,
    capabilities: Option<Capabilities>,
    /// The write the hub has not answered yet, and when it was sent.
    in_flight: Option<(Write, Time)>,
    beat: u8,
    beat_due: Time,
    config_dirty: bool,
    desired_dirty: bool,
    /// Until when a ready hub may go on showing the configuration that was
    /// replaced in place.
    config_grace: Option<Time>,
    last_status: Option<Time>,
    /// Whether the firmware last reported a program as running.
    running: Option<bool>,
    start: Option<u8>,
    report: Vec<u8>,
    stdout: Vec<u8>,
}

#[derive(Debug)]
pub struct Link {
    hub: String,
    program: &'static Program,
    config: Vec<u8>,
    desired: Vec<u8>,
    phase: Phase,
    failure: Option<Failure>,
    connection: Connection,
}

impl Link {
    pub fn new(hub: String, program: &'static Program, config: Vec<u8>) -> Link {
        assert!(config.len() <= CONFIG_SIZE, "configuration too long");
        Link {
            hub,
            program,
            config,
            desired: vec![],
            phase: Phase::Disconnected,
            failure: None,
            connection: Connection::default(),
        }
    }

    pub fn state(&self) -> HubState {
        match self.phase {
            Phase::Disconnected => HubState::Disconnected,
            Phase::Finding | Phase::Connecting => HubState::Connecting,
            Phase::Stopping { .. } | Phase::Downloading { .. } => HubState::Downloading,
            Phase::Starting { .. } => HubState::Starting,
            Phase::Configuring { .. } => HubState::Configuring,
            Phase::Ready => HubState::Ready,
        }
    }

    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }

    pub fn program(&self) -> &'static Program {
        self.program
    }

    /// The report of the latest status, while the hub is ready.
    pub fn report(&self) -> Option<&[u8]> {
        matches!(self.phase, Phase::Ready).then_some(&self.connection.report[..])
    }

    /// The id of the program start the hub is on, once it has said.
    pub fn start(&self) -> Option<u8> {
        self.connection.start
    }

    /// Sets what the hub is to be configured with. A hub that has another
    /// configuration is sent this one in place.
    pub fn set_config(&mut self, config: Vec<u8>) {
        assert!(config.len() <= CONFIG_SIZE, "configuration too long");
        if config != self.config {
            self.config = config;
            if matches!(self.phase, Phase::Configuring { .. } | Phase::Ready) {
                self.connection.config_dirty = true;
            }
        }
    }

    /// Sets the desired state, which is written with the next beat. It says
    /// its own length: a shorter one leaves the end of a longer one in the
    /// hub's buffer.
    pub fn set_desired(&mut self, desired: Vec<u8>) {
        assert!(desired.len() < DESIRED_SIZE, "desired state too long");
        if desired != self.desired {
            self.desired = desired;
            self.connection.desired_dirty = true;
        }
    }

    /// The user asks for the hub. `recorded` is the host's record of whether
    /// this hub was downloaded to.
    pub fn connect(&mut self, recorded: bool, out: &mut Vec<Output>) {
        if !matches!(self.phase, Phase::Disconnected) {
            return;
        }
        self.failure = None;
        self.connection = Connection {
            recorded,
            ..Connection::default()
        };
        self.phase = Phase::Finding;
        self.request(
            TransportRequest::Find {
                hub: self.hub.clone(),
            },
            out,
        );
    }

    /// The user lets the hub go.
    pub fn disconnect(&mut self, out: &mut Vec<Output>) {
        self.release(out);
        self.failure = None;
    }

    fn fail(&mut self, failure: Failure, out: &mut Vec<Output>) {
        self.release(out);
        self.failure = Some(failure);
    }

    fn release(&mut self, out: &mut Vec<Output>) {
        let hub = self.hub.clone();
        match self.phase {
            Phase::Disconnected => {}
            Phase::Finding => self.request(TransportRequest::StopFinding { hub }, out),
            _ => self.request(TransportRequest::Disconnect { hub }, out),
        }
        self.phase = Phase::Disconnected;
        self.connection.in_flight = None;
    }

    fn request(&self, request: TransportRequest, out: &mut Vec<Output>) {
        out.push(Output::Transport(request));
    }

    fn log(&self, line: String, out: &mut Vec<Output>) {
        out.push(Output::Log {
            hub: self.hub.clone(),
            line,
        });
    }

    /// Takes what the transport reports of this hub. `settle` follows.
    pub fn transport(&mut self, now: Time, event: TransportEvent, out: &mut Vec<Output>) {
        match event {
            TransportEvent::Found { hub } => {
                if matches!(self.phase, Phase::Finding) {
                    self.phase = Phase::Connecting;
                    self.request(TransportRequest::Connect { hub }, out);
                }
            }
            TransportEvent::Connected { info, .. } => {
                if matches!(self.phase, Phase::Connecting) {
                    self.connected(now, &info, out);
                }
            }
            TransportEvent::WriteTaken { .. } => self.write_taken(now, out),
            TransportEvent::WriteRefused { .. } => self.write_refused(now, out),
            TransportEvent::Notification { bytes, .. } => self.notification(now, &bytes, out),
            TransportEvent::Disconnected { .. } => {
                // While finding there is no connection to end: this answers
                // an earlier request to let the hub go.
                if !matches!(self.phase, Phase::Disconnected | Phase::Finding) {
                    self.phase = Phase::Disconnected;
                    self.connection.in_flight = None;
                    self.failure = Some(Failure::ConnectionLost);
                }
            }
        }
    }

    fn connected(&mut self, now: Time, info: &HubInfo, out: &mut Vec<Output>) {
        if !ProfileVersion::decode(&info.profile).is_ok_and(ProfileVersion::has_app_data) {
            return self.fail(Failure::FirmwareTooOld, out);
        }
        let fit = Capabilities::decode(&info.capabilities)
            .ok()
            .filter(|c| c.takes_multi_mpy_v6() && c.max_app_data_write() >= DESIRED_SIZE);
        let Some(capabilities) = fit else {
            return self.fail(Failure::HubUnfit, out);
        };
        self.connection.capabilities = Some(capabilities);
        if self.connection.recorded {
            self.phase = Phase::Starting {
                asked: false,
                since: now,
            };
        } else {
            self.download(out);
        }
    }

    fn download(&mut self, out: &mut Vec<Output>) {
        let capabilities = self.connection.capabilities.expect("connected");
        match pybricks::download(self.program.blob, &capabilities) {
            Ok(writes) => self.phase = Phase::Downloading { writes, next: 0 },
            Err(_) => self.fail(Failure::HubUnfit, out),
        }
    }

    /// The started program reported nothing, or is not the current build.
    fn program_unusable(&mut self, now: Time, out: &mut Vec<Output>) {
        if self.connection.downloaded {
            self.fail(Failure::ProgramFailed, out);
        } else {
            self.phase = Phase::Stopping {
                asked: false,
                since: now,
            };
        }
    }

    fn write_taken(&mut self, now: Time, out: &mut Vec<Output>) {
        let Some((write, _)) = self.connection.in_flight.take() else {
            return;
        };
        match (write, &mut self.phase) {
            (Write::Download, Phase::Downloading { writes, next }) => {
                *next += 1;
                if *next == writes.len() {
                    self.connection.downloaded = true;
                    out.push(Output::Downloaded {
                        hub: self.hub.clone(),
                    });
                    self.phase = Phase::Starting {
                        asked: false,
                        since: now,
                    };
                }
            }
            (Write::Start, Phase::Starting { asked, since }) => {
                *asked = true;
                *since = now;
                self.connection.beat_due = now;
            }
            (Write::Stop, Phase::Stopping { since, .. }) => *since = now,
            _ => {}
        }
    }

    fn write_refused(&mut self, now: Time, out: &mut Vec<Output>) {
        let Some((write, _)) = self.connection.in_flight.take() else {
            return;
        };
        match write {
            Write::Download => self.fail(Failure::DownloadRefused, out),
            // There is nothing to start.
            Write::Start => self.program_unusable(now, out),
            Write::Stop => self.fail(Failure::Unresponsive, out),
            Write::Config => self.connection.config_dirty = true,
            // The beat is written again when it is next due. A hub that is
            // gone shows by its status.
            Write::Beat => {}
        }
    }

    fn notification(&mut self, now: Time, bytes: &[u8], out: &mut Vec<Output>) {
        match Event::decode(bytes) {
            Ok(Event::Status { flags }) => {
                self.connection.running = Some(flags.program_running());
            }
            Ok(Event::Stdout(text)) => {
                self.connection.stdout.extend_from_slice(&text);
                while let Some(end) = self.connection.stdout.iter().position(|&b| b == b'\n') {
                    let line: Vec<u8> = self.connection.stdout.drain(..=end).collect();
                    let line = String::from_utf8_lossy(&line).trim_end().to_string();
                    self.log(line, out);
                }
            }
            Ok(Event::AppData(data)) => {
                if let Some(status) = Status::decode(&data) {
                    self.status(now, status, out);
                }
            }
            Ok(Event::Other { .. }) | Err(_) => {}
        }
    }

    fn status(&mut self, now: Time, status: Status, out: &mut Vec<Output>) {
        let current = status.build == self.program.build;
        match self.phase {
            Phase::Starting { .. } if current => {
                if status.ended != 0 {
                    self.log(
                        format!("the program last ended with reason {}", status.ended),
                        out,
                    );
                }
                self.connection.config_dirty = true;
                self.phase = Phase::Configuring { since: now };
            }
            Phase::Starting { .. } => return self.program_unusable(now, out),
            Phase::Configuring { .. } | Phase::Ready if current => {}
            Phase::Configuring { .. } | Phase::Ready => {
                return self.fail(Failure::ProgramFailed, out);
            }
            _ => return,
        }
        let connection = &mut self.connection;
        connection.last_status = Some(now);
        connection.start = Some(status.start);
        connection.report = status.report;

        let written =
            !connection.config_dirty && !matches!(connection.in_flight, Some((Write::Config, _)));
        let shown = status.config == config_digest(&self.config);
        if written && shown {
            connection.config_grace = None;
            self.phase = Phase::Ready;
        } else if matches!(self.phase, Phase::Ready) && written && connection.config_grace.is_none()
        {
            // Not the expected configuration, and none is on its way: the
            // program lost it, as it does when it restarts.
            connection.config_dirty = true;
            self.phase = Phase::Configuring { since: now };
        }
    }

    /// Acts on what time and the inputs so far have brought: gives up where
    /// something is overdue and writes what is due. Called after every
    /// input.
    pub fn settle(&mut self, now: Time, out: &mut Vec<Output>) {
        if let Some((_, sent)) = self.connection.in_flight
            && now >= sent + WRITE_TIMEOUT
        {
            return self.fail(Failure::Unresponsive, out);
        }
        match self.phase {
            Phase::Starting { asked: true, since } if now >= since + START_TIMEOUT => {
                self.program_unusable(now, out);
            }
            Phase::Stopping { asked: true, since } if self.connection.in_flight.is_none() => {
                if self.connection.running == Some(false) || now >= since + STOP_TIMEOUT {
                    self.download(out);
                }
            }
            Phase::Configuring { since } if now >= since + CONFIGURE_TIMEOUT => {
                return self.fail(Failure::ConfigurationNotTaken, out);
            }
            _ => {}
        }
        if matches!(self.phase, Phase::Configuring { .. } | Phase::Ready) {
            if self.connection.running == Some(false) {
                return self.fail(Failure::ProgramEnded, out);
            }
            if let Some(last) = self.connection.last_status
                && now >= last + STATUS_OVERDUE
            {
                return self.fail(Failure::StatusOverdue, out);
            }
        }
        if matches!(self.phase, Phase::Ready)
            && self
                .connection
                .config_grace
                .is_some_and(|until| now >= until)
        {
            self.connection.config_grace = None;
            self.connection.config_dirty = true;
            self.phase = Phase::Configuring { since: now };
        }
        self.write(now, out);
    }

    /// Sends the next write, if the hub has answered the one before.
    fn write(&mut self, now: Time, out: &mut Vec<Output>) {
        if self.connection.in_flight.is_some() {
            return;
        }
        let connection = &mut self.connection;
        let beat_due = connection.desired_dirty || now >= connection.beat_due;
        let (write, bytes) = match &mut self.phase {
            Phase::Stopping { asked, .. } if !*asked => {
                *asked = true;
                (Write::Stop, command::stop_user_program())
            }
            Phase::Downloading { writes, next } => (Write::Download, writes[*next].clone()),
            Phase::Starting { asked: false, .. } => (Write::Start, command::start_user_program()),
            Phase::Configuring { .. } | Phase::Ready if connection.config_dirty => {
                connection.config_dirty = false;
                if matches!(self.phase, Phase::Ready) {
                    connection.config_grace = Some(now + STATUS_OVERDUE);
                }
                (Write::Config, config_write(&self.config))
            }
            // The beat starts with the program, which ends without it.
            Phase::Starting { asked: true, .. } | Phase::Configuring { .. } | Phase::Ready
                if beat_due =>
            {
                connection.beat = connection.beat.wrapping_add(1);
                connection.desired_dirty = false;
                connection.beat_due = now + BEAT_INTERVAL;
                (Write::Beat, desired_write(connection.beat, &self.desired))
            }
            _ => return,
        };
        connection.in_flight = Some((write, now));
        let hub = self.hub.clone();
        self.request(TransportRequest::Write { hub, bytes }, out);
    }

    /// When this link next has something to do without an input.
    pub fn wake_at(&self) -> Option<Time> {
        let connection = &self.connection;
        let mut times = vec![];
        match connection.in_flight {
            Some((_, sent)) => times.push(sent + WRITE_TIMEOUT),
            None => {
                if matches!(
                    self.phase,
                    Phase::Starting { asked: true, .. } | Phase::Configuring { .. } | Phase::Ready
                ) {
                    times.push(connection.beat_due);
                }
            }
        }
        match self.phase {
            Phase::Starting { asked: true, since } => times.push(since + START_TIMEOUT),
            Phase::Stopping { asked: true, since } => times.push(since + STOP_TIMEOUT),
            Phase::Configuring { since } => times.push(since + CONFIGURE_TIMEOUT),
            _ => {}
        }
        if matches!(self.phase, Phase::Configuring { .. } | Phase::Ready) {
            times.extend(connection.last_status.map(|last| last + STATUS_OVERDUE));
            times.extend(connection.config_grace);
        }
        times.into_iter().min()
    }
}
