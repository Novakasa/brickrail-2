//! Hubs without hardware: a fake of the transport and of the hubs behind
//! it, and a harness that runs the hardware component against them on a clock of
//! its own.
//!
//! A fake hub follows the rules the hubs design relies on. It advertises
//! only while it is not connected and no program runs on it. It keeps the
//! program it was sent. Its program ends when the beat stands still or its
//! host is gone.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::hardware::link::{self, ProgramStatus};
use crate::hardware::programs::{HubProgram, PILOT_HUB, PUPPET_HUB};
use crate::hardware::puppet;
use crate::hardware::pybricks::StatusFlags;
use crate::hardware::transport::{HubInfo, TransportEvent, TransportRequest};
use crate::hardware::{
    Hardware, HardwareInput, HardwareMirror, HardwareOutcome, HardwareOutput, HubCommand,
    HubFailure, HubState, HubStatus,
};
use crate::layout::Layout;
use crate::primitives::HubID;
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
pub const SUPERVISION_TIMEOUT: Duration = ms(5000);
/// As `hub_link.py` has them.
pub const BEAT_TIMEOUT: Duration = ms(1500);
pub const STATUS_INTERVAL: Duration = ms(200);
pub const END_BEAT_SILENT: u8 = 1;
pub const END_HOST_GONE: u8 = 2;

const APP_DATA_BUFFER_SIZE: usize = 304;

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
struct RunningProgram {
    /// `None` for a program that does not speak the hub protocol.
    build_digest: Option<u32>,
    start_id: u8,
    previous_end_reason: u8,
    app_data_buffer: Vec<u8>,
    last_beat: u8,
    last_beat_time: Time,
    config_digest: u32,
    next_status_time: Time,
    /// As the puppet program keeps them: what is on each port, and the state
    /// each pulse motor was last pulsed to.
    port_device_kinds: [u8; puppet::PORTS],
    last_pulse_states: [u8; puppet::PORTS],
    /// As the pilot hub program keeps its epoch and its leg queue.
    epoch: u8,
    leg_queue: FakeLegQueue,
    /// When the train the hub is on next passes a marker by itself.
    next_marker_pass_time: Option<Time>,
}

/// A hub as the tests see it and set it up.
#[derive(Clone, Debug)]
pub struct FakeHub {
    pub profile_version: &'static str,
    pub max_write_size: u16,
    /// The valid program the hub holds.
    pub stored_program: Option<Vec<u8>>,
    /// The hub rejects every write.
    pub rejects_writes: bool,
    /// The hub's program never takes a configuration.
    pub ignores_config: bool,
    /// The hub's program sends no status.
    pub sends_no_status: bool,
    /// How many programs were started on the hub.
    pub program_start_count: u8,
    /// Why the program last ended, as storage keeps it.
    pub last_end_reason: u8,
    /// How many beats the running program saw change.
    pub beat_count: u32,
    /// The duty each port's train motor is to reach, in percent, as the
    /// hub's program set it. A fake hub's motors reach it at once.
    pub motor_duties: [i8; puppet::PORTS],
    /// Every pulse a puppet hub's program gave: the port's index and the
    /// signed strength.
    pub pulses: Vec<(usize, i8)>,
    /// The train a pilot hub is on rolls by itself: while the hub's program
    /// drives a leg, its sensor passes the marker the leg has next, this
    /// long after the one before. `None` for a train that passes a marker
    /// only when a test says so.
    pub marker_pass_interval: Option<Duration>,
    powered: bool,
    in_range: bool,
    connected: bool,
    advertising_since: Time,
    program_being_downloaded: Vec<u8>,
    running_program: Option<RunningProgram>,
}

impl Default for FakeHub {
    fn default() -> Self {
        FakeHub {
            profile_version: "1.7.0",
            max_write_size: 155,
            stored_program: None,
            rejects_writes: false,
            ignores_config: false,
            sends_no_status: false,
            program_start_count: 0,
            last_end_reason: 0,
            beat_count: 0,
            motor_duties: [0; puppet::PORTS],
            pulses: vec![],
            marker_pass_interval: None,
            powered: true,
            in_range: true,
            connected: false,
            advertising_since: Time::ZERO,
            program_being_downloaded: vec![],
            running_program: None,
        }
    }
}

impl FakeHub {
    pub fn holding_program(program: &HubProgram) -> FakeHub {
        FakeHub {
            stored_program: Some(program.blob.to_vec()),
            ..FakeHub::default()
        }
    }

    pub fn is_program_running(&self) -> bool {
        self.running_program.is_some()
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    fn is_advertising(&self) -> bool {
        self.powered && !self.connected && self.running_program.is_none()
    }

    fn is_reachable(&self) -> bool {
        self.powered && self.in_range
    }

    /// The desired state the running program last read.
    pub fn desired_state(&self) -> Option<&[u8]> {
        Some(&self.running_program.as_ref()?.app_data_buffer[1..link::DESIRED_SIZE])
    }

    /// The configuration the running program has, if it has one.
    pub fn config(&self) -> Option<&[u8]> {
        let running = self.running_program.as_ref()?;
        (running.config_digest != 0)
            .then(|| &running.app_data_buffer[link::CONFIG_OFFSET as usize + 4..])
    }

    /// What `puppet_hub.py` does with its configuration and desired state.
    fn run_puppet_program(&mut self) {
        let running = self.running_program.as_mut().expect("a running program");
        let config = &running.app_data_buffer[link::CONFIG_OFFSET as usize + 4..];
        for port in 0..puppet::PORTS {
            let [kind, flags, _, strength] = config[4 * port..4 * port + 4] else {
                unreachable!()
            };
            if kind != running.port_device_kinds[port] {
                running.port_device_kinds[port] = kind;
                running.last_pulse_states[port] = 0;
                self.motor_duties[port] = 0;
            }
            let sign: i8 = if flags & 1 != 0 { -1 } else { 1 };
            let value = running.app_data_buffer[1 + port];
            match kind {
                1 => self.motor_duties[port] = sign * value as i8,
                2 if (value == 1 || value == 2) && value != running.last_pulse_states[port] => {
                    running.last_pulse_states[port] = value;
                    let direction = if value == 1 { 1 } else { -1 };
                    self.pulses.push((port, sign * direction * strength as i8));
                }
                _ => {}
            }
        }
    }

    /// What `pilot_hub.py` does with its configuration and desired state, and
    /// with a marker its sensor has passed, when there is one.
    fn run_pilot_program(&mut self, now: Time, passed_marker_color: Option<u8>) {
        let Some(running) = self.running_program.as_mut() else {
            return;
        };
        if running.build_digest != Some(PILOT_HUB.build_digest) || running.config_digest == 0 {
            return;
        }
        let config = &running.app_data_buffer[link::CONFIG_OFFSET as usize + 4..];
        let kinds: Vec<u8> = (0..puppet::PORTS).map(|port| config[4 * port]).collect();
        let speeds = &config[4 * puppet::PORTS..4 * puppet::PORTS + 3];
        let before = running.pilot_report();
        running.leg_queue.standing_fault = if kinds.contains(&3) { 0 } else { 2 };
        if running.leg_queue.fault == 0 {
            running.leg_queue.fault = running.leg_queue.standing_fault;
        }
        if running.app_data_buffer[1] != running.epoch {
            running.epoch = running.app_data_buffer[1];
            running.leg_queue.reset();
        }
        running
            .leg_queue
            .take_leg_window(&running.app_data_buffer[2..link::DESIRED_SIZE]);
        if let Some(colour) = passed_marker_color {
            running.leg_queue.pass_marker(colour);
        }
        let duty = match running.leg_queue.speed_code_and_direction() {
            None => 0,
            Some((speed, backward)) => {
                let duty = speeds[speed as usize] as i8;
                if backward { -duty } else { duty }
            }
        };
        for port in 0..puppet::PORTS {
            let sign = if config[4 * port + 1] & 1 != 0 { -1 } else { 1 };
            self.motor_duties[port] = if kinds[port] == 1 { sign * duty } else { 0 };
        }
        if passed_marker_color.is_some() || duty == 0 {
            running.next_marker_pass_time = None;
        }
        if duty != 0 && running.next_marker_pass_time.is_none() {
            running.next_marker_pass_time =
                self.marker_pass_interval.map(|interval| now + interval);
        }
        if running.pilot_report() != before {
            // A status follows every change.
            running.next_status_time = running.next_status_time.min(now);
        }
    }

    fn hub_info(&self) -> HubInfo {
        let mut capabilities = self.max_write_size.to_le_bytes().to_vec();
        capabilities.extend_from_slice(&0b10u32.to_le_bytes());
        capabilities.extend_from_slice(&16232u32.to_le_bytes());
        capabilities.push(1);
        HubInfo {
            firmware: b"4.1.3".to_vec(),
            profile: self.profile_version.as_bytes().to_vec(),
            capabilities,
        }
    }

    fn firmware_status_notification(&self) -> Vec<u8> {
        let flags = if self.running_program.is_some() {
            StatusFlags::USER_PROGRAM_RUNNING
        } else {
            0
        };
        [&[0u8][..], &flags.to_le_bytes(), &[0, 0]].concat()
    }

    fn start_program(&mut self, now: Time) {
        let blob = self.stored_program.as_ref().expect("a program to start");
        self.program_start_count = self.program_start_count.wrapping_add(1);
        self.running_program = Some(RunningProgram {
            build_digest: build_digest_of(blob),
            start_id: self.program_start_count,
            previous_end_reason: self.last_end_reason,
            app_data_buffer: vec![0; APP_DATA_BUFFER_SIZE],
            last_beat: 0,
            last_beat_time: now,
            config_digest: 0,
            next_status_time: now + BOOT_TAKES,
            port_device_kinds: [0; puppet::PORTS],
            last_pulse_states: [0; puppet::PORTS],
            epoch: 0,
            leg_queue: FakeLegQueue::default(),
            next_marker_pass_time: None,
        });
        self.last_end_reason = 0;
    }

    fn end_program(&mut self, now: Time, reason: u8) {
        if self.running_program.take().is_some() {
            // A program that ends stops its motors.
            self.motor_duties = [0; puppet::PORTS];
            self.last_end_reason = reason;
            self.advertising_since = now;
        }
    }

    /// When the running program next does something by itself.
    fn next_program_action_time(&self) -> Option<Time> {
        let running = self.running_program.as_ref()?;
        running.build_digest?;
        let beat = running.last_beat_time + BEAT_TIMEOUT + ms(1);
        let beat_or_marker = running
            .next_marker_pass_time
            .map_or(beat, |marker| beat.min(marker));
        Some(if self.sends_no_status {
            beat_or_marker
        } else {
            beat_or_marker.min(running.next_status_time)
        })
    }

    fn program_status_notification(&self) -> Option<Vec<u8>> {
        let running = self.running_program.as_ref()?;
        let status = ProgramStatus {
            build_digest: running.build_digest?,
            start_id: running.start_id,
            previous_end_reason: running.previous_end_reason,
            config_digest: running.config_digest,
            report: if running.build_digest == Some(PILOT_HUB.build_digest) {
                running.pilot_report()
            } else {
                vec![]
            },
        };
        Some([&[2u8][..], &status.encode()].concat())
    }
}

impl RunningProgram {
    /// The pilot hub program's report: its epoch, then its leg queue's.
    fn pilot_report(&self) -> Vec<u8> {
        [&[self.epoch][..], &self.leg_queue.encode_report()].concat()
    }
}

#[derive(Debug)]
enum ScheduledStep {
    Event(TransportEvent),
    Connect(String),
    Write(String, Vec<u8>),
}

/// The fake transport and the hubs it reaches.
#[derive(Debug, Default)]
pub struct FakeAir {
    hubs: BTreeMap<String, FakeHub>,
    /// The hubs being looked for.
    wanted_hub_names: BTreeSet<String>,
    /// The hubs told of in the discovery under way, or `None` with none.
    discovered_hub_names: Option<BTreeSet<String>>,
    /// What happens later, in the order it was scheduled.
    scheduled_steps: Vec<(Time, ScheduledStep)>,
    /// The hubs with a write the transport has not answered.
    hubs_with_unanswered_write: BTreeSet<String>,
    /// Every request the transport was given.
    pub requests: Vec<(Time, TransportRequest)>,
}

impl FakeAir {
    /// The hubs a discovery under way has yet to tell of: those that
    /// advertise within reach.
    fn undiscovered_hubs(&self) -> impl Iterator<Item = (&String, &FakeHub)> {
        let told = self.discovered_hub_names.as_ref();
        self.hubs.iter().filter(move |(name, hub)| {
            told.is_some_and(|told| !told.contains(*name))
                && hub.is_advertising()
                && hub.is_reachable()
        })
    }

    pub fn add_hub(&mut self, name: &str, hub: FakeHub) {
        self.hubs.insert(name.to_string(), hub);
    }

    pub fn hub(&self, name: &str) -> &FakeHub {
        &self.hubs[name]
    }

    pub fn hub_mut(&mut self, name: &str) -> &mut FakeHub {
        self.hubs.get_mut(name).expect("a fake hub of that name")
    }

    fn schedule(&mut self, time: Time, step: ScheduledStep) {
        self.scheduled_steps.push((time, step));
    }

    fn schedule_notification(&mut self, now: Time, name: &str, bytes: Vec<u8>) {
        let hub = &self.hubs[name];
        if hub.connected && hub.is_reachable() {
            let hub = name.to_string();
            self.schedule(
                now,
                ScheduledStep::Event(TransportEvent::Notification { hub, bytes }),
            );
        }
    }

    /// The hub is switched off: its program is gone at once and the
    /// connection ends.
    pub fn power_off(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        hub.powered = false;
        hub.running_program = None;
        hub.motor_duties = [0; puppet::PORTS];
        if std::mem::take(&mut hub.connected) {
            let hub = name.to_string();
            self.schedule(
                now,
                ScheduledStep::Event(TransportEvent::Disconnected { hub }),
            );
        }
    }

    pub fn power_on(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        hub.powered = true;
        hub.advertising_since = now;
    }

    /// The hub is carried out of range: nothing passes either way, and the
    /// radio gives the connection up only after a while.
    pub fn move_out_of_range(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        hub.in_range = false;
        if hub.connected {
            let hub = name.to_string();
            self.schedule(
                now + SUPERVISION_TIMEOUT,
                ScheduledStep::Event(TransportEvent::Disconnected { hub }),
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
        self.hub_mut(name).run_pilot_program(now, Some(colour));
    }

    /// The hub's program prints.
    pub fn print_from_program(&mut self, now: Time, name: &str, text: &str) {
        self.schedule_notification(now, name, [&[1u8][..], text.as_bytes()].concat());
    }

    pub fn handle_request(&mut self, now: Time, request: TransportRequest) {
        self.requests.push((now, request.clone()));
        match request {
            TransportRequest::Find { hub } => {
                self.wanted_hub_names.insert(hub);
            }
            TransportRequest::StopFinding { hub } => {
                self.wanted_hub_names.remove(&hub);
            }
            TransportRequest::Discover => self.discovered_hub_names = Some(BTreeSet::new()),
            TransportRequest::StopDiscovering => self.discovered_hub_names = None,
            TransportRequest::Connect { hub } => {
                self.schedule(now + CONNECT_TAKES, ScheduledStep::Connect(hub));
            }
            TransportRequest::Write { hub, bytes } => {
                assert!(
                    self.hubs_with_unanswered_write.insert(hub.clone()),
                    "{hub}: a second write before the first was answered"
                );
                self.schedule(now + WRITE_TAKES, ScheduledStep::Write(hub, bytes));
            }
            TransportRequest::Disconnect { hub } => {
                if let Some(fake) = self.hubs.get_mut(&hub) {
                    fake.connected = false;
                    fake.advertising_since = now;
                }
                self.hubs_with_unanswered_write.remove(&hub);
                self.scheduled_steps.retain(|(_, pending)| {
                    !matches!(pending, ScheduledStep::Write(name, _) | ScheduledStep::Connect(name) if *name == hub)
                });
                self.schedule(
                    now,
                    ScheduledStep::Event(TransportEvent::Disconnected { hub }),
                );
            }
        }
    }

    /// When the air next has something to say or a hub something to do.
    pub fn next_event_time(&self) -> Option<Time> {
        let found = self.wanted_hub_names.iter().filter_map(|name| {
            let hub = self.hubs.get(name)?;
            (hub.is_advertising() && hub.is_reachable())
                .then_some(hub.advertising_since + FOUND_AFTER)
        });
        let programs = self
            .hubs
            .values()
            .filter_map(FakeHub::next_program_action_time);
        let pending = self.scheduled_steps.iter().map(|(time, _)| *time);
        let discovered = self
            .undiscovered_hubs()
            .map(|(_, hub)| hub.advertising_since + FOUND_AFTER);
        found.chain(programs).chain(pending).chain(discovered).min()
    }

    /// Everything that happens at `now`, as the events the transport emits.
    /// The caller steps from one `next_event_time` to the next, so nothing is due
    /// earlier.
    pub fn advance_to_time(&mut self, now: Time) -> Vec<TransportEvent> {
        let mut events = vec![];

        let due: Vec<String> = self
            .hubs
            .iter()
            .filter(|(_, hub)| {
                hub.next_program_action_time()
                    .is_some_and(|time| time <= now)
            })
            .map(|(name, _)| name.clone())
            .collect();
        for name in due {
            self.run_program_timers(now, &name);
        }

        let found: Vec<String> = self
            .wanted_hub_names
            .iter()
            .filter(|name| {
                self.hubs.get(*name).is_some_and(|hub| {
                    hub.is_advertising()
                        && hub.is_reachable()
                        && hub.advertising_since + FOUND_AFTER <= now
                })
            })
            .cloned()
            .collect();
        for hub in found {
            self.wanted_hub_names.remove(&hub);
            events.push(TransportEvent::Found { hub });
        }

        let discovered: Vec<String> = self
            .undiscovered_hubs()
            .filter(|(_, hub)| hub.advertising_since + FOUND_AFTER <= now)
            .map(|(name, _)| name.clone())
            .collect();
        for hub in discovered {
            let told = self.discovered_hub_names.as_mut().expect("discovering");
            told.insert(hub.clone());
            events.push(TransportEvent::Discovered { hub });
        }

        // What a step schedules for this same instant is delivered in it.
        while let Some(index) = self
            .scheduled_steps
            .iter()
            .position(|(time, _)| *time <= now)
        {
            match self.scheduled_steps.remove(index).1 {
                ScheduledStep::Event(event) => events.push(event),
                ScheduledStep::Connect(name) => events.push(self.finish_connect(now, name)),
                ScheduledStep::Write(name, bytes) => {
                    self.hubs_with_unanswered_write.remove(&name);
                    if let Some(event) = self.deliver_write(now, name, &bytes) {
                        events.push(event);
                    }
                }
            }
        }
        events
    }

    fn finish_connect(&mut self, now: Time, name: String) -> TransportEvent {
        let Some(hub) = self
            .hubs
            .get_mut(&name)
            .filter(|hub| hub.is_advertising() && hub.is_reachable())
        else {
            return TransportEvent::Disconnected { hub: name };
        };
        hub.connected = true;
        let info = hub.hub_info();
        let status = hub.firmware_status_notification();
        // The firmware reports its status unasked, and telemetry besides.
        self.schedule_notification(now, &name, status);
        self.schedule_notification(now, &name, vec![3, 0, 0]);
        TransportEvent::Connected { hub: name, info }
    }

    fn deliver_write(&mut self, now: Time, name: String, bytes: &[u8]) -> Option<TransportEvent> {
        let accepted = TransportEvent::WriteAccepted { hub: name.clone() };
        let rejected = TransportEvent::WriteRejected { hub: name.clone() };
        let hub = self.hubs.get_mut(&name)?;
        if !hub.connected {
            return Some(rejected);
        }
        if !hub.is_reachable() {
            // Nobody answers; the connection ends when the radio gives up.
            return None;
        }
        if hub.rejects_writes {
            return Some(rejected);
        }
        let (&kind, body) = bytes.split_first()?;
        let was_running = hub.running_program.is_some();
        let ok = match kind {
            0 => {
                hub.end_program(now, 0);
                true
            }
            1 if hub.stored_program.is_some() && !was_running => {
                hub.start_program(now);
                true
            }
            3 if !was_running => {
                let size = u32::from_le_bytes(body.try_into().ok()?) as usize;
                hub.stored_program =
                    (size > 0).then(|| hub.program_being_downloaded[..size].to_vec());
                if size == 0 {
                    hub.program_being_downloaded.clear();
                }
                true
            }
            4 if !was_running => {
                let (offset, data) = body.split_first_chunk::<4>()?;
                let offset = u32::from_le_bytes(*offset) as usize;
                hub.program_being_downloaded.resize(
                    hub.program_being_downloaded.len().max(offset + data.len()),
                    0,
                );
                hub.program_being_downloaded[offset..offset + data.len()].copy_from_slice(data);
                true
            }
            7 => Self::write_app_data(hub, now, body),
            _ => false,
        };
        if hub.running_program.is_some() != was_running {
            let status = hub.firmware_status_notification();
            self.schedule_notification(now, &name, status);
        }
        Some(if ok { accepted } else { rejected })
    }

    fn write_app_data(hub: &mut FakeHub, now: Time, body: &[u8]) -> bool {
        let Some((offset, data)) = body.split_first_chunk::<2>() else {
            return false;
        };
        let offset = u16::from_le_bytes(*offset) as usize;
        let ignores_config = hub.ignores_config;
        // A program that is no hub program opened no buffer.
        let Some(running) = hub
            .running_program
            .as_mut()
            .filter(|running| running.build_digest.is_some())
        else {
            return false;
        };
        if offset + data.len() > APP_DATA_BUFFER_SIZE {
            return false;
        }
        running.app_data_buffer[offset..offset + data.len()].copy_from_slice(data);
        if running.app_data_buffer[0] != running.last_beat {
            running.last_beat = running.app_data_buffer[0];
            running.last_beat_time = now;
            hub.beat_count += 1;
        }
        let offset = link::CONFIG_OFFSET as usize;
        let digest = u32::from_le_bytes(
            running.app_data_buffer[offset..offset + 4]
                .try_into()
                .unwrap(),
        );
        if digest != running.config_digest && !ignores_config {
            running.config_digest = digest;
            // A status follows every change.
            running.next_status_time = now;
        }
        if running.config_digest != 0 {
            if running.build_digest == Some(PUPPET_HUB.build_digest) {
                hub.run_puppet_program();
            } else if running.build_digest == Some(PILOT_HUB.build_digest) {
                hub.run_pilot_program(now, None);
            }
        }
        true
    }

    /// The running program's own doing: it ends without a beat or a host,
    /// and sends its status.
    fn run_program_timers(&mut self, now: Time, name: &str) {
        let hub = self.hub_mut(name);
        let Some(running) = hub.running_program.as_mut() else {
            return;
        };
        if now > running.last_beat_time + BEAT_TIMEOUT {
            hub.end_program(now, END_BEAT_SILENT);
            let status = hub.firmware_status_notification();
            return self.schedule_notification(now, name, status);
        }
        if running
            .next_marker_pass_time
            .is_some_and(|time| time <= now)
        {
            let color = running.leg_queue.next_marker_color().unwrap_or(0);
            // A marker the leg takes in any colour is passed as a red one.
            hub.run_pilot_program(now, Some(color.max(1)));
        }
        let running = hub.running_program.as_mut().expect("a running program");
        if hub.sends_no_status || running.next_status_time > now {
            return;
        }
        if !hub.connected {
            return hub.end_program(now, END_HOST_GONE);
        }
        running.next_status_time = now + STATUS_INTERVAL;
        if let Some(status) = hub.program_status_notification() {
            self.schedule_notification(now, name, status);
        }
    }
}

/// An in-memory host of the hardware component: it carries requests to the fake
/// air and events back, keeps the record of downloads, and holds the clock.
#[derive(Debug, Default)]
pub struct HardwareHarness {
    pub hardware: Hardware,
    pub air: FakeAir,
    pub now: Time,
    /// The host's record of the hubs that were downloaded to.
    pub download_record: BTreeSet<String>,
    /// Everything the component emitted, with its time.
    pub outputs: Vec<(Time, HardwareOutput)>,
    /// A hardware mirror that took every status change the component
    /// emitted.
    pub mirror: HardwareMirror,
    wake_at: Option<Time>,
}

impl HardwareHarness {
    pub fn new() -> HardwareHarness {
        HardwareHarness::default()
    }

    /// A harness with one hub on the air and held by the component, as a
    /// puppet hub with an empty configuration.
    pub fn with_hub(name: &str, hub: FakeHub) -> HardwareHarness {
        let mut harness = HardwareHarness::new();
        harness.air.add_hub(name, hub);
        harness.set_hub(name, &PUPPET_HUB, vec![]);
        harness
    }

    /// The hub the component holds under a Bluetooth name.
    pub fn hub_id(&self, hub_name: &str) -> HubID {
        self.hardware
            .hub_named(hub_name)
            .expect("a hub the component holds")
    }

    /// Adds a hub by hand, under an id of its own, or gives a hub the
    /// component already has another configuration.
    pub fn set_hub(&mut self, hub_name: &str, program: &'static HubProgram, config: Vec<u8>) {
        let hub = self.hardware.hub_named(hub_name).unwrap_or_else(|| {
            let greatest = self.hardware.hubs().last().map_or(0, |hub| hub.0);
            HubID(greatest + 1)
        });
        let outcome = self
            .hardware
            .set_hub(self.now, hub, hub_name, program, config);
        self.carry_out_outcome(outcome);
    }

    pub fn remove_hub(&mut self, hub_name: &str) {
        let outcome = self.hardware.remove_hub(self.now, self.hub_id(hub_name));
        self.carry_out_outcome(outcome);
    }

    pub fn set_layout(&mut self, layout: &Layout) {
        let outcome = self.hardware.set_layout(self.now, layout);
        self.carry_out_outcome(outcome);
    }

    pub fn set_desired_state(&mut self, hub_name: &str, desired_state: Vec<u8>) {
        let hub = self.hub_id(hub_name);
        let outcome = self
            .hardware
            .set_desired_state(self.now, hub, desired_state);
        self.carry_out_outcome(outcome);
    }

    /// The report of a ready hub's latest status.
    pub fn latest_report(&self, hub_name: &str) -> Option<&[u8]> {
        self.hardware.latest_report(self.hub_id(hub_name))
    }

    /// Asks for the bound hardware to be made ready, with the record of
    /// downloads as it is.
    pub fn make_bound_hardware_ready(&mut self) {
        self.hardware
            .set_download_record(self.download_record.clone());
        self.handle_input(HardwareInput::MakeBoundHardwareReady);
    }

    pub fn carry_out_outcome(&mut self, outcome: HardwareOutcome) {
        outcome.reply.expect("an input the component carries out");
        self.wake_at = outcome.wake_at;
        for output in outcome.outputs {
            match &output {
                HardwareOutput::Transport(request) => {
                    self.air.handle_request(self.now, request.clone())
                }
                HardwareOutput::Downloaded { hub_name } => {
                    self.download_record.insert(hub_name.clone());
                }
                HardwareOutput::StateChanged(change) => self.mirror.apply_change(change),
                HardwareOutput::Log { .. }
                | HardwareOutput::MarkerHit(_)
                | HardwareOutput::TrainFaulted { .. }
                | HardwareOutput::HubLost { .. } => {}
            }
            self.outputs.push((self.now, output));
        }
    }

    pub fn handle_input(&mut self, input: HardwareInput) {
        let outcome = self.hardware.handle_input(self.now, input);
        self.carry_out_outcome(outcome);
    }

    /// The user connects the hub; the record says whether it was downloaded
    /// to.
    pub fn connect(&mut self, hub: &str) {
        self.hardware
            .set_download_record(self.download_record.clone());
        self.handle_input(HardwareInput::Command(HubCommand::Connect {
            hub: self.hub_id(hub),
        }));
    }

    pub fn disconnect(&mut self, hub: &str) {
        self.handle_input(HardwareInput::Command(HubCommand::Disconnect {
            hub: self.hub_id(hub),
        }));
    }

    /// Lets time pass, delivering everything that falls within it at its
    /// own instant.
    pub fn run_for(&mut self, duration: Duration) {
        let end = self.now + duration;
        let mut steps = 0;
        loop {
            let next = [self.wake_at, self.air.next_event_time()]
                .into_iter()
                .flatten()
                .min();
            let Some(next) = next.filter(|next| *next <= end) else {
                break;
            };
            steps += 1;
            assert!(steps < 1_000_000, "time does not pass at {:?}", self.now);
            self.now = self.now.max(next);
            let events = self.air.advance_to_time(self.now);
            let woken = self.wake_at.is_some_and(|time| time <= self.now);
            if events.is_empty() && woken {
                self.handle_input(HardwareInput::AdvanceTime);
            }
            for event in events {
                self.handle_input(HardwareInput::Transport(event));
            }
        }
        self.now = end;
    }

    /// Runs until the hub is in `state`, and panics if it is not within
    /// `within`.
    pub fn run_until_state(&mut self, hub: &str, state: HubState, within: Duration) {
        let end = self.now + within;
        while self.hub_state(hub) != state {
            assert!(
                self.now < end,
                "{hub} is {:?} with {:?}, not {state:?}, after {within:?}",
                self.hub_state(hub),
                self.hub_failure(hub)
            );
            self.run_for(ms(10));
        }
    }

    pub fn hub_state(&self, hub: &str) -> HubState {
        self.hub_status(hub).state
    }

    pub fn hub_failure(&self, hub: &str) -> Option<HubFailure> {
        self.hub_status(hub).failure
    }

    pub fn hub_status(&self, hub: &str) -> HubStatus {
        self.hardware
            .hub_status(self.hub_id(hub))
            .expect("a hub the component holds")
    }

    /// The states the hub went through, in order, as the component reported
    /// them.
    pub fn reported_states(&self, hub: &str) -> Vec<HubState> {
        let hub = self.hub_id(hub);
        self.outputs
            .iter()
            .filter_map(|(_, output)| match output {
                HardwareOutput::StateChanged(
                    crate::hardware::HardwareStateChange::HubStatusChanged(change),
                ) if change.hub == hub => Some(change.status.state),
                _ => None,
            })
            .collect()
    }

    pub fn log_lines(&self, hub: &str) -> Vec<&str> {
        let hub = self.hub_id(hub);
        self.outputs
            .iter()
            .filter_map(|(_, output)| match output {
                HardwareOutput::Log { hub: id, line } if *id == hub => Some(line.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// The pilot hub program's leg queue, as `legs.py` has it.
#[derive(Clone, Debug, Default)]
struct FakeLegQueue {
    standing_fault: u8,
    /// Each leg is whether it faces backward and its markers.
    legs: VecDeque<(bool, Vec<u8>)>,
    marker_index: usize,
    accepted_legs: u16,
    passed_markers: u16,
    fault: u8,
}

impl FakeLegQueue {
    fn reset(&mut self) {
        *self = FakeLegQueue {
            standing_fault: self.standing_fault,
            fault: self.standing_fault,
            ..FakeLegQueue::default()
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
            if sequence == self.accepted_legs && self.fault == 0 {
                self.legs.push_back((head >> 7 != 0, markers.to_vec()));
                self.accepted_legs = self.accepted_legs.wrapping_add(1);
            }
            sequence = sequence.wrapping_add(1);
            offset = end;
        }
        self.drop_finished_legs();
    }

    fn drop_finished_legs(&mut self) {
        while self
            .legs
            .front()
            .is_some_and(|(_, markers)| markers.len() <= self.marker_index + 1)
        {
            self.legs.pop_front();
            self.marker_index = 0;
        }
    }

    /// The colour of the marker the front leg has next, by its code.
    fn next_marker_color(&self) -> Option<u8> {
        self.legs
            .front()
            .map(|(_, markers)| markers[self.marker_index + 1] & 0x0f)
    }

    fn pass_marker(&mut self, colour: u8) {
        if self.fault != 0 {
            return;
        }
        let expected = self.next_marker_color();
        match expected {
            Some(expected) if expected == 0 || expected == colour => {
                self.marker_index += 1;
                self.passed_markers = self.passed_markers.wrapping_add(1);
                self.drop_finished_legs();
            }
            _ => self.fault = 1,
        }
    }

    /// The speed, by its code, and whether the train drives backward.
    fn speed_code_and_direction(&self) -> Option<(u8, bool)> {
        if self.fault != 0 {
            return None;
        }
        let (backward, markers) = self.legs.front()?;
        let remaining = markers.len() - 1 - self.marker_index;
        let stands = self.legs.get(1).is_none_or(|(next, _)| next != backward);
        let speed = if stands && remaining <= 1 {
            0
        } else {
            markers[self.marker_index] >> 4
        };
        Some((speed, *backward))
    }

    fn encode_report(&self) -> Vec<u8> {
        let mut report = self.accepted_legs.to_le_bytes().to_vec();
        report.extend_from_slice(&self.passed_markers.to_le_bytes());
        report.push(self.fault);
        report
    }
}
