//! Hubs without hardware: a fake of the transport and of the hubs behind
//! it, and a harness that runs the hubs component against them on a clock of
//! its own.
//!
//! A fake hub follows the rules the hubs design relies on. It advertises
//! only while it is not connected and no program runs on it. It keeps the
//! program it was sent. Its program ends when the beat stands still or its
//! host is gone.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::hubs::link::{self, ProgramStatus};
use crate::hubs::programs::{HubProgram, PILOT_HUB, PUPPET_HUB};
use crate::hubs::puppet;
use crate::hubs::pybricks::StatusFlags;
use crate::hubs::transport::{HubInfo, TransportEvent, TransportRequest};
use crate::hubs::{HubCommand, HubFailure, HubState, Hubs, HubsInput, HubsOutcome, HubsOutput};
use crate::time::{Duration, Time};

const fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// How long a hub advertises before a scan finds it.
pub const FOUND_AFTER: Duration = ms(100);
pub const CONNECT_TAKES: Duration = ms(300);
/// How long a write takes to be answered, as measured on a City hub.
pub const WRITE_TAKES: Duration = ms(120);
/// How long a started program takes to send its first status.
pub const BOOT_TAKES: Duration = ms(400);
/// How long the radio takes to give up a connection that went silent.
pub const SUPERVISION: Duration = ms(5000);
/// As `hub_link.py` has them.
pub const BEAT_TIMEOUT: Duration = ms(1500);
pub const STATUS_INTERVAL: Duration = ms(200);
pub const END_BEAT_SILENT: u8 = 1;
pub const END_HOST_GONE: u8 = 2;

const BUFFER: usize = 304;

/// A compiled program that a fake hub runs as the hub protocol's program with
/// this build digest.
pub fn program_with_build_digest(build_digest: u32) -> Vec<u8> {
    [b"fake".as_slice(), &build_digest.to_le_bytes()].concat()
}

/// What a fake hub makes of the program it holds.
fn build_digest_of(blob: &[u8]) -> Option<u32> {
    for program in [&PUPPET_HUB, &PILOT_HUB] {
        if blob == program.blob {
            return Some(program.build_digest);
        }
    }
    let build_digest = blob.strip_prefix(b"fake")?;
    Some(u32::from_le_bytes(build_digest.try_into().ok()?))
}

#[derive(Clone, Debug)]
struct Running {
    /// `None` for a program that does not speak the hub protocol.
    build_digest: Option<u32>,
    start: u8,
    ended_before: u8,
    buffer: Vec<u8>,
    beat: u8,
    beat_seen: Time,
    config: u32,
    status_at: Time,
    /// As the puppet program keeps them: what is on each port, and the state
    /// each pulse motor was last pulsed to.
    kinds: [u8; puppet::PORTS],
    pulsed: [u8; puppet::PORTS],
    /// As the pilot hub program keeps its epoch and its leg queue.
    epoch: u8,
    legs: Legs,
}

/// A hub as the tests see it and set it up.
#[derive(Clone, Debug)]
pub struct FakeHub {
    pub profile: &'static str,
    pub max_write_size: u16,
    /// The valid program the hub holds.
    pub stored: Option<Vec<u8>>,
    /// The hub refuses every write.
    pub refuses_writes: bool,
    /// The hub's program never takes a configuration.
    pub ignores_config: bool,
    /// The hub's program sends no status.
    pub mute: bool,
    /// How many programs were started on the hub.
    pub starts: u8,
    /// Why the program last ended, as storage keeps it.
    pub last_end: u8,
    /// How many beats the running program saw change.
    pub beats: u32,
    /// The duty each port's train motor is to reach, in percent, as the
    /// hub's program set it. A fake hub's motors reach it at once.
    pub duty: [i8; puppet::PORTS],
    /// Every pulse a puppet hub's program gave: the port's index and the
    /// signed strength.
    pub pulses: Vec<(usize, i8)>,
    powered: bool,
    in_range: bool,
    connected: bool,
    advertising_since: Time,
    staging: Vec<u8>,
    running: Option<Running>,
}

impl Default for FakeHub {
    fn default() -> Self {
        FakeHub {
            profile: "1.7.0",
            max_write_size: 155,
            stored: None,
            refuses_writes: false,
            ignores_config: false,
            mute: false,
            starts: 0,
            last_end: 0,
            beats: 0,
            duty: [0; puppet::PORTS],
            pulses: vec![],
            powered: true,
            in_range: true,
            connected: false,
            advertising_since: Time::ZERO,
            staging: vec![],
            running: None,
        }
    }
}

impl FakeHub {
    pub fn holding(program: &HubProgram) -> FakeHub {
        FakeHub {
            stored: Some(program.blob.to_vec()),
            ..FakeHub::default()
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    fn advertises(&self) -> bool {
        self.powered && !self.connected && self.running.is_none()
    }

    fn heard(&self) -> bool {
        self.powered && self.in_range
    }

    /// The desired state the running program last read.
    pub fn desired(&self) -> Option<&[u8]> {
        Some(&self.running.as_ref()?.buffer[1..link::DESIRED_SIZE])
    }

    /// The configuration the running program has, if it has one.
    pub fn config(&self) -> Option<&[u8]> {
        let running = self.running.as_ref()?;
        (running.config != 0).then(|| &running.buffer[link::CONFIG_OFFSET as usize + 4..])
    }

    /// What `puppet_hub.py` does with its configuration and desired state.
    fn run_puppet(&mut self) {
        let running = self.running.as_mut().expect("a running program");
        let config = &running.buffer[link::CONFIG_OFFSET as usize + 4..];
        for port in 0..puppet::PORTS {
            let [kind, flags, _, strength] = config[4 * port..4 * port + 4] else {
                unreachable!()
            };
            if kind != running.kinds[port] {
                running.kinds[port] = kind;
                running.pulsed[port] = 0;
                self.duty[port] = 0;
            }
            let sign: i8 = if flags & 1 != 0 { -1 } else { 1 };
            let value = running.buffer[1 + port];
            match kind {
                1 => self.duty[port] = sign * value as i8,
                2 if (value == 1 || value == 2) && value != running.pulsed[port] => {
                    running.pulsed[port] = value;
                    let direction = if value == 1 { 1 } else { -1 };
                    self.pulses.push((port, sign * direction * strength as i8));
                }
                _ => {}
            }
        }
    }

    /// What `pilot_hub.py` does with its configuration and desired state, and
    /// with a marker its sensor has passed, when there is one.
    fn run_pilot(&mut self, now: Time) {
        self.pilot_does(now, None);
    }

    fn pilot_does(&mut self, now: Time, passed: Option<u8>) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        if running.build_digest != Some(PILOT_HUB.build_digest) || running.config == 0 {
            return;
        }
        let config = &running.buffer[link::CONFIG_OFFSET as usize + 4..];
        let kinds: Vec<u8> = (0..puppet::PORTS).map(|port| config[4 * port]).collect();
        let speeds = &config[4 * puppet::PORTS..4 * puppet::PORTS + 3];
        let before = running.pilot_report();
        running.legs.broken = if kinds.contains(&3) { 0 } else { 2 };
        if running.legs.fault == 0 {
            running.legs.fault = running.legs.broken;
        }
        if running.buffer[1] != running.epoch {
            running.epoch = running.buffer[1];
            running.legs.reset();
        }
        running
            .legs
            .take_leg_window(&running.buffer[2..link::DESIRED_SIZE]);
        if let Some(colour) = passed {
            running.legs.passed(colour);
        }
        let duty = match running.legs.speed() {
            None => 0,
            Some((speed, backward)) => {
                let duty = speeds[speed as usize] as i8;
                if backward { -duty } else { duty }
            }
        };
        for port in 0..puppet::PORTS {
            let sign = if config[4 * port + 1] & 1 != 0 { -1 } else { 1 };
            self.duty[port] = if kinds[port] == 1 { sign * duty } else { 0 };
        }
        if running.pilot_report() != before {
            // A status follows every change.
            running.status_at = running.status_at.min(now);
        }
    }

    fn info(&self) -> HubInfo {
        let mut capabilities = self.max_write_size.to_le_bytes().to_vec();
        capabilities.extend_from_slice(&0b10u32.to_le_bytes());
        capabilities.extend_from_slice(&16232u32.to_le_bytes());
        capabilities.push(1);
        HubInfo {
            firmware: b"4.1.3".to_vec(),
            profile: self.profile.as_bytes().to_vec(),
            capabilities,
        }
    }

    fn firmware_status(&self) -> Vec<u8> {
        let flags = if self.running.is_some() {
            StatusFlags::USER_PROGRAM_RUNNING
        } else {
            0
        };
        [&[0u8][..], &flags.to_le_bytes(), &[0, 0]].concat()
    }

    fn start_program(&mut self, now: Time) {
        let blob = self.stored.as_ref().expect("a program to start");
        self.starts = self.starts.wrapping_add(1);
        self.running = Some(Running {
            build_digest: build_digest_of(blob),
            start: self.starts,
            ended_before: self.last_end,
            buffer: vec![0; BUFFER],
            beat: 0,
            beat_seen: now,
            config: 0,
            status_at: now + BOOT_TAKES,
            kinds: [0; puppet::PORTS],
            pulsed: [0; puppet::PORTS],
            epoch: 0,
            legs: Legs::default(),
        });
        self.last_end = 0;
    }

    fn end_program(&mut self, now: Time, reason: u8) {
        if self.running.take().is_some() {
            // A program that ends stops its motors.
            self.duty = [0; puppet::PORTS];
            self.last_end = reason;
            self.advertising_since = now;
        }
    }

    /// When the running program next does something by itself.
    fn next_at(&self) -> Option<Time> {
        let running = self.running.as_ref()?;
        running.build_digest?;
        let beat = running.beat_seen + BEAT_TIMEOUT + ms(1);
        Some(if self.mute {
            beat
        } else {
            beat.min(running.status_at)
        })
    }

    fn status(&self) -> Option<Vec<u8>> {
        let running = self.running.as_ref()?;
        let status = ProgramStatus {
            build_digest: running.build_digest?,
            start_id: running.start,
            previous_end_reason: running.ended_before,
            config_digest: running.config,
            report: if running.build_digest == Some(PILOT_HUB.build_digest) {
                running.pilot_report()
            } else {
                vec![]
            },
        };
        Some([&[2u8][..], &status.encode()].concat())
    }
}

impl Running {
    /// The pilot hub program's report: its epoch, then its leg queue's.
    fn pilot_report(&self) -> Vec<u8> {
        [&[self.epoch][..], &self.legs.report()].concat()
    }
}

#[derive(Debug)]
enum Pending {
    Event(TransportEvent),
    Connect(String),
    Write(String, Vec<u8>),
}

/// The fake transport and the hubs it reaches.
#[derive(Debug, Default)]
pub struct FakeAir {
    hubs: BTreeMap<String, FakeHub>,
    /// The hubs being looked for.
    wanted: BTreeSet<String>,
    /// What happens later, in the order it was scheduled.
    pending: Vec<(Time, Pending)>,
    /// The hubs with a write the transport has not answered.
    writing: BTreeSet<String>,
    /// Every request the transport was given.
    pub requests: Vec<(Time, TransportRequest)>,
}

impl FakeAir {
    pub fn add(&mut self, name: &str, hub: FakeHub) {
        self.hubs.insert(name.to_string(), hub);
    }

    pub fn hub(&self, name: &str) -> &FakeHub {
        &self.hubs[name]
    }

    pub fn hub_mut(&mut self, name: &str) -> &mut FakeHub {
        self.hubs.get_mut(name).expect("a fake hub of that name")
    }

    fn schedule(&mut self, time: Time, pending: Pending) {
        self.pending.push((time, pending));
    }

    fn notify(&mut self, now: Time, name: &str, bytes: Vec<u8>) {
        let hub = &self.hubs[name];
        if hub.connected && hub.heard() {
            let hub = name.to_string();
            self.schedule(
                now,
                Pending::Event(TransportEvent::Notification { hub, bytes }),
            );
        }
    }

    /// The hub is switched off: its program is gone at once and the
    /// connection ends.
    pub fn power_off(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        hub.powered = false;
        hub.running = None;
        hub.duty = [0; puppet::PORTS];
        if std::mem::take(&mut hub.connected) {
            let hub = name.to_string();
            self.schedule(now, Pending::Event(TransportEvent::Disconnected { hub }));
        }
    }

    pub fn power_on(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        hub.powered = true;
        hub.advertising_since = now;
    }

    /// The hub is carried out of range: nothing passes either way, and the
    /// radio gives the connection up only after a while.
    pub fn out_of_range(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        hub.in_range = false;
        if hub.connected {
            let hub = name.to_string();
            self.schedule(
                now + SUPERVISION,
                Pending::Event(TransportEvent::Disconnected { hub }),
            );
        }
    }

    /// The hub's program ends and starts again, as after a crash that the
    /// hub recovers from. Nothing does this on a real hub yet.
    pub fn restart_program(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        hub.end_program(now, 0);
        hub.start_program(now);
    }

    /// The sensor of a pilot hub passes a marker of this colour, by its
    /// code in the pilot hub protocol.
    pub fn pass_marker(&mut self, now: Time, name: &str, colour: u8) {
        self.hub_mut(name).pilot_does(now, Some(colour));
    }

    /// The hub's program prints.
    pub fn print(&mut self, now: Time, name: &str, text: &str) {
        self.notify(now, name, [&[1u8][..], text.as_bytes()].concat());
    }

    pub fn request(&mut self, now: Time, request: TransportRequest) {
        self.requests.push((now, request.clone()));
        match request {
            TransportRequest::Find { hub } => {
                self.wanted.insert(hub);
            }
            TransportRequest::StopFinding { hub } => {
                self.wanted.remove(&hub);
            }
            TransportRequest::Connect { hub } => {
                self.schedule(now + CONNECT_TAKES, Pending::Connect(hub));
            }
            TransportRequest::Write { hub, bytes } => {
                assert!(
                    self.writing.insert(hub.clone()),
                    "{hub}: a second write before the first was answered"
                );
                self.schedule(now + WRITE_TAKES, Pending::Write(hub, bytes));
            }
            TransportRequest::Disconnect { hub } => {
                if let Some(fake) = self.hubs.get_mut(&hub) {
                    fake.connected = false;
                    fake.advertising_since = now;
                }
                self.writing.remove(&hub);
                self.pending.retain(|(_, pending)| {
                    !matches!(pending, Pending::Write(name, _) | Pending::Connect(name) if *name == hub)
                });
                self.schedule(now, Pending::Event(TransportEvent::Disconnected { hub }));
            }
        }
    }

    /// When the air next has something to say or a hub something to do.
    pub fn next_at(&self) -> Option<Time> {
        let found = self.wanted.iter().filter_map(|name| {
            let hub = self.hubs.get(name)?;
            (hub.advertises() && hub.heard()).then_some(hub.advertising_since + FOUND_AFTER)
        });
        let programs = self.hubs.values().filter_map(FakeHub::next_at);
        let pending = self.pending.iter().map(|(time, _)| *time);
        found.chain(programs).chain(pending).min()
    }

    /// Everything that happens at `now`, as the events the transport emits.
    /// The caller steps from one `next_at` to the next, so nothing is due
    /// earlier.
    pub fn advance(&mut self, now: Time) -> Vec<TransportEvent> {
        let mut events = vec![];

        let due: Vec<String> = self
            .hubs
            .iter()
            .filter(|(_, hub)| hub.next_at().is_some_and(|time| time <= now))
            .map(|(name, _)| name.clone())
            .collect();
        for name in due {
            self.run_program(now, &name);
        }

        let found: Vec<String> = self
            .wanted
            .iter()
            .filter(|name| {
                self.hubs.get(*name).is_some_and(|hub| {
                    hub.advertises() && hub.heard() && hub.advertising_since + FOUND_AFTER <= now
                })
            })
            .cloned()
            .collect();
        for hub in found {
            self.wanted.remove(&hub);
            events.push(TransportEvent::Found { hub });
        }

        // What a step schedules for this same instant is delivered in it.
        while let Some(index) = self.pending.iter().position(|(time, _)| *time <= now) {
            match self.pending.remove(index).1 {
                Pending::Event(event) => events.push(event),
                Pending::Connect(name) => events.push(self.connect(now, name)),
                Pending::Write(name, bytes) => {
                    self.writing.remove(&name);
                    if let Some(event) = self.write(now, name, &bytes) {
                        events.push(event);
                    }
                }
            }
        }
        events
    }

    fn connect(&mut self, now: Time, name: String) -> TransportEvent {
        let Some(hub) = self
            .hubs
            .get_mut(&name)
            .filter(|hub| hub.advertises() && hub.heard())
        else {
            return TransportEvent::Disconnected { hub: name };
        };
        hub.connected = true;
        let info = hub.info();
        let status = hub.firmware_status();
        // The firmware reports its status unasked, and telemetry besides.
        self.notify(now, &name, status);
        self.notify(now, &name, vec![3, 0, 0]);
        TransportEvent::Connected { hub: name, info }
    }

    fn write(&mut self, now: Time, name: String, bytes: &[u8]) -> Option<TransportEvent> {
        let taken = TransportEvent::WriteTaken { hub: name.clone() };
        let refused = TransportEvent::WriteRefused { hub: name.clone() };
        let hub = self.hubs.get_mut(&name)?;
        if !hub.connected {
            return Some(refused);
        }
        if !hub.heard() {
            // Nobody answers; the connection ends when the radio gives up.
            return None;
        }
        if hub.refuses_writes {
            return Some(refused);
        }
        let (&kind, body) = bytes.split_first()?;
        let was_running = hub.running.is_some();
        let ok = match kind {
            0 => {
                hub.end_program(now, 0);
                true
            }
            1 if hub.stored.is_some() && !was_running => {
                hub.start_program(now);
                true
            }
            3 if !was_running => {
                let size = u32::from_le_bytes(body.try_into().ok()?) as usize;
                hub.stored = (size > 0).then(|| hub.staging[..size].to_vec());
                if size == 0 {
                    hub.staging.clear();
                }
                true
            }
            4 if !was_running => {
                let (offset, data) = body.split_first_chunk::<4>()?;
                let offset = u32::from_le_bytes(*offset) as usize;
                hub.staging
                    .resize(hub.staging.len().max(offset + data.len()), 0);
                hub.staging[offset..offset + data.len()].copy_from_slice(data);
                true
            }
            7 => Self::write_app_data(hub, now, body),
            _ => false,
        };
        if hub.running.is_some() != was_running {
            let status = hub.firmware_status();
            self.notify(now, &name, status);
        }
        Some(if ok { taken } else { refused })
    }

    fn write_app_data(hub: &mut FakeHub, now: Time, body: &[u8]) -> bool {
        let Some((offset, data)) = body.split_first_chunk::<2>() else {
            return false;
        };
        let offset = u16::from_le_bytes(*offset) as usize;
        let ignores_config = hub.ignores_config;
        // A program that is no hub program opened no buffer.
        let Some(running) = hub
            .running
            .as_mut()
            .filter(|running| running.build_digest.is_some())
        else {
            return false;
        };
        if offset + data.len() > BUFFER {
            return false;
        }
        running.buffer[offset..offset + data.len()].copy_from_slice(data);
        if running.buffer[0] != running.beat {
            running.beat = running.buffer[0];
            running.beat_seen = now;
            hub.beats += 1;
        }
        let offset = link::CONFIG_OFFSET as usize;
        let digest = u32::from_le_bytes(running.buffer[offset..offset + 4].try_into().unwrap());
        if digest != running.config && !ignores_config {
            running.config = digest;
            // A status follows every change.
            running.status_at = now;
        }
        if running.config != 0 {
            if running.build_digest == Some(PUPPET_HUB.build_digest) {
                hub.run_puppet();
            } else if running.build_digest == Some(PILOT_HUB.build_digest) {
                hub.run_pilot(now);
            }
        }
        true
    }

    /// The running program's own doing: it ends without a beat or a host,
    /// and sends its status.
    fn run_program(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        let Some(running) = hub.running.as_mut() else {
            return;
        };
        if now > running.beat_seen + BEAT_TIMEOUT {
            hub.end_program(now, END_BEAT_SILENT);
            let status = hub.firmware_status();
            return self.notify(now, name, status);
        }
        if hub.mute || running.status_at > now {
            return;
        }
        if !hub.connected {
            return hub.end_program(now, END_HOST_GONE);
        }
        running.status_at = now + STATUS_INTERVAL;
        if let Some(status) = hub.status() {
            self.notify(now, name, status);
        }
    }
}

/// An in-memory host of the hubs component: it carries requests to the fake
/// air and events back, keeps the record of downloads, and holds the clock.
#[derive(Debug, Default)]
pub struct HubsHarness {
    pub hubs: Hubs,
    pub air: FakeAir,
    pub now: Time,
    /// The host's record of the hubs that were downloaded to.
    pub downloaded: BTreeSet<String>,
    /// Everything the component emitted, with its time.
    pub outputs: Vec<(Time, HubsOutput)>,
    wake_at: Option<Time>,
}

impl HubsHarness {
    pub fn new() -> HubsHarness {
        HubsHarness::default()
    }

    /// A harness with one hub on the air and held by the component, as a
    /// puppet hub with an empty configuration.
    pub fn with_hub(name: &str, hub: FakeHub) -> HubsHarness {
        let mut harness = HubsHarness::new();
        harness.air.add(name, hub);
        let outcome = harness.hubs.set_hub(harness.now, name, &PUPPET_HUB, vec![]);
        harness.take(outcome);
        harness
    }

    pub fn take(&mut self, outcome: HubsOutcome) {
        outcome.reply.expect("an input the component carries out");
        self.wake_at = outcome.wake_at;
        for output in outcome.outputs {
            match &output {
                HubsOutput::Transport(request) => self.air.request(self.now, request.clone()),
                HubsOutput::Downloaded { hub } => {
                    self.downloaded.insert(hub.clone());
                }
                HubsOutput::State { .. } | HubsOutput::Log { .. } => {}
            }
            self.outputs.push((self.now, output));
        }
    }

    pub fn input(&mut self, input: HubsInput) {
        let outcome = self.hubs.handle_input(self.now, input);
        self.take(outcome);
    }

    /// The user connects the hub; the record says whether it was downloaded
    /// to.
    pub fn connect(&mut self, hub: &str) {
        let downloaded = self.downloaded.contains(hub);
        self.input(HubsInput::Command(HubCommand::Connect {
            hub: hub.to_string(),
            download_recorded: downloaded,
        }));
    }

    pub fn disconnect(&mut self, hub: &str) {
        self.input(HubsInput::Command(HubCommand::Disconnect {
            hub: hub.to_string(),
        }));
    }

    /// Lets time pass, delivering everything that falls within it at its
    /// own instant.
    pub fn run_for(&mut self, duration: Duration) {
        let end = self.now + duration;
        let mut steps = 0;
        loop {
            let next = [self.wake_at, self.air.next_at()]
                .into_iter()
                .flatten()
                .min();
            let Some(next) = next.filter(|next| *next <= end) else {
                break;
            };
            steps += 1;
            assert!(steps < 1_000_000, "time does not pass at {:?}", self.now);
            self.now = self.now.max(next);
            let events = self.air.advance(self.now);
            let woken = self.wake_at.is_some_and(|time| time <= self.now);
            if events.is_empty() && woken {
                self.input(HubsInput::Advance);
            }
            for event in events {
                self.input(HubsInput::Transport(event));
            }
        }
        self.now = end;
    }

    /// Runs until the hub is in `state`, and panics if it is not within
    /// `within`.
    pub fn run_until(&mut self, hub: &str, state: HubState, within: Duration) {
        let end = self.now + within;
        while self.state(hub) != state {
            assert!(
                self.now < end,
                "{hub} is {:?} with {:?}, not {state:?}, after {within:?}",
                self.state(hub),
                self.failure(hub)
            );
            self.run_for(ms(10));
        }
    }

    pub fn state(&self, hub: &str) -> HubState {
        self.hubs
            .hub_state(hub)
            .expect("a hub the component holds")
            .0
    }

    pub fn failure(&self, hub: &str) -> Option<HubFailure> {
        self.hubs
            .hub_state(hub)
            .expect("a hub the component holds")
            .1
    }

    /// The states the hub went through, in order, as the component reported
    /// them.
    pub fn states(&self, hub: &str) -> Vec<HubState> {
        self.outputs
            .iter()
            .filter_map(|(_, output)| match output {
                HubsOutput::State {
                    hub: name, state, ..
                } if name == hub => Some(*state),
                _ => None,
            })
            .collect()
    }

    pub fn logs(&self, hub: &str) -> Vec<&str> {
        self.outputs
            .iter()
            .filter_map(|(_, output)| match output {
                HubsOutput::Log { hub: name, line } if name == hub => Some(line.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// The pilot hub program's leg queue, as `legs.py` has it.
#[derive(Clone, Debug, Default)]
struct Legs {
    broken: u8,
    /// Each leg is whether it faces backward and its markers.
    queue: VecDeque<(bool, Vec<u8>)>,
    index: usize,
    accepted: u16,
    markers: u16,
    fault: u8,
}

impl Legs {
    fn reset(&mut self) {
        *self = Legs {
            broken: self.broken,
            fault: self.broken,
            ..Legs::default()
        };
    }

    fn take_leg_window(&mut self, data: &[u8]) {
        let mut sequence = u16::from_le_bytes([data[0], data[1]]);
        let mut offset = 3;
        for _ in 0..data[2] {
            let Some(&head) = data.get(offset) else { break };
            let end = offset + 1 + (head & 0x7f) as usize;
            let Some(markers) = data.get(offset + 1..end) else {
                break;
            };
            if sequence == self.accepted && self.fault == 0 {
                self.queue.push_back((head >> 7 != 0, markers.to_vec()));
                self.accepted = self.accepted.wrapping_add(1);
            }
            sequence = sequence.wrapping_add(1);
            offset = end;
        }
        self.settle();
    }

    fn settle(&mut self) {
        while self
            .queue
            .front()
            .is_some_and(|(_, markers)| markers.len() <= self.index + 1)
        {
            self.queue.pop_front();
            self.index = 0;
        }
    }

    fn passed(&mut self, colour: u8) {
        if self.fault != 0 {
            return;
        }
        let expected = self
            .queue
            .front()
            .map(|(_, markers)| markers[self.index + 1] & 0x0f);
        match expected {
            Some(expected) if expected == 0 || expected == colour => {
                self.index += 1;
                self.markers = self.markers.wrapping_add(1);
                self.settle();
            }
            _ => self.fault = 1,
        }
    }

    /// The speed, by its code, and whether the train drives backward.
    fn speed(&self) -> Option<(u8, bool)> {
        if self.fault != 0 {
            return None;
        }
        let (backward, markers) = self.queue.front()?;
        let remaining = markers.len() - 1 - self.index;
        let stands = self.queue.get(1).is_none_or(|(next, _)| next != backward);
        let speed = if stands && remaining <= 1 {
            0
        } else {
            markers[self.index] >> 4
        };
        Some((speed, *backward))
    }

    fn report(&self) -> Vec<u8> {
        let mut report = self.accepted.to_le_bytes().to_vec();
        report.extend_from_slice(&self.markers.to_le_bytes());
        report.push(self.fault);
        report
    }
}
