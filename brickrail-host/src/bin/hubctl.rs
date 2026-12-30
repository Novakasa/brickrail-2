//! hubctl: a hub on the bench, by hand. A thin host over the same transport
//! and core the daemon uses; it holds no protocol logic of its own.

use std::time::Duration;

use brickrail_core::driver::{DriverLeg, DriverMarker};
use brickrail_core::hardware::pilot::{self, LegWindow, MAX_MARKERS, PilotConfig};
use brickrail_core::hardware::programs::{HubProgram, PILOT_HUB, PUPPET_HUB};
use brickrail_core::hardware::puppet::{
    PortDesiredState, PuppetConfig, PuppetDesiredState, PuppetDevice,
};
use brickrail_core::hardware::pybricks::{HubCapabilities, ProfileVersion, PybricksEvent};
use brickrail_core::hardware::transport::{TransportEvent, TransportRequest};
use brickrail_core::hardware::{HardwareOutput, HardwareStateChange, HubState, HubStatus};
use brickrail_core::layout::train::{MarkerRecognition, SpeedConfiguration, assumed_hue};
use brickrail_core::primitives::{Facing, HubID, MarkerColor, Port, PulseState, TrainSpeed};
use brickrail_host::ble::{self, BleTransport};
use brickrail_host::hardware::HardwareHost;
use brickrail_host::record::DownloadRecord;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(about = "Reach Pybricks hubs by hand")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the Pybricks hubs that advertise.
    Scan {
        #[arg(long, default_value_t = 5.0)]
        seconds: f32,
    },
    /// Connect to a hub, show what it says of itself and what it sends.
    Info {
        /// The hub's Bluetooth name.
        hub: String,
        /// How long to listen to the hub's events.
        #[arg(long, default_value_t = 3.0)]
        seconds: f32,
    },
    /// Bring a hub to ready as a puppet hub with nothing on it and keep it
    /// there, showing its states and what its program prints, until ctrl-c.
    Connect {
        /// The hub's Bluetooth name.
        hub: String,
        /// Download the program even if the record has the hub.
        #[arg(long)]
        download: bool,
    },
    /// Drive a puppet hub by hand. Each line typed sets one port: `A 50` runs
    /// the train motor on A at 50 percent, `A -50` backward, `C a` and `C b`
    /// set the pulse motor on C, `stop` stops every train motor. Ctrl-d or
    /// ctrl-c disconnects.
    Puppet {
        /// The hub's Bluetooth name.
        hub: String,
        /// A port with a train motor, such as `A`.
        #[arg(long = "train", value_name = "PORT")]
        trains: Vec<String>,
        /// A port with a pulse motor, such as `C`, or `C:300:80` for pulses
        /// of 300 ms at 80 percent, which is what is assumed otherwise.
        #[arg(long = "pulse", value_name = "PORT[:MS[:PERCENT]]")]
        pulses: Vec<String>,
        /// A port whose motor turns the other way.
        #[arg(long = "invert", value_name = "PORT")]
        inverted: Vec<String>,
        /// How fast a train motor's duty rises, in percent per second; 0
        /// for at once.
        #[arg(long, default_value_t = 0)]
        acceleration: u8,
        /// How fast a train motor's duty falls, in percent per second; 0
        /// for at once.
        #[arg(long, default_value_t = 0)]
        deceleration: u8,
        /// Download the program even if the record has the hub.
        #[arg(long)]
        download: bool,
    },
    /// Drive a train on a pilot hub by hand. Each line typed is a leg:
    /// `f` or `b` for its facing, then its markers, each a speed (s, c, f)
    /// and a colour (r, y, g, b, c, or - for any), the first being the one
    /// the train stands at. `f c- fr sb` drives forward at cruise, fast
    /// past red and slow past blue, where it stops. `c-*20` is twenty of a
    /// marker. `stop` stops the train and clears a fault. Ctrl-d or ctrl-c
    /// disconnects.
    Drive {
        /// The hub's Bluetooth name.
        hub: String,
        /// The port with the sensor.
        #[arg(long, value_name = "PORT")]
        sensor: Option<String>,
        /// A port with a train motor, such as `A`.
        #[arg(long = "motor", value_name = "PORT")]
        motors: Vec<String>,
        /// A port whose motor turns the other way.
        #[arg(long = "invert", value_name = "PORT")]
        inverted: Vec<String>,
        /// The duty of slow, in percent.
        #[arg(long, default_value_t = SpeedConfiguration::default().slow)]
        slow: u8,
        /// The duty of cruise, in percent.
        #[arg(long, default_value_t = SpeedConfiguration::default().cruise)]
        cruise: u8,
        /// The duty of fast, in percent.
        #[arg(long, default_value_t = SpeedConfiguration::default().fast)]
        fast: u8,
        /// How fast the duty rises, in percent per second; 0 for at once.
        #[arg(long, default_value_t = SpeedConfiguration::default().acceleration)]
        acceleration: u8,
        /// How fast the duty falls, in percent per second; 0 for at once.
        #[arg(long, default_value_t = SpeedConfiguration::default().deceleration)]
        deceleration: u8,
        /// The marker colours on the track, such as `red,blue`.
        #[arg(long, value_delimiter = ',', default_value = "red,yellow,green,blue")]
        colors: Vec<String>,
        /// The chroma, saturation times value of 10000, from which a sample
        /// shows a marker.
        #[arg(long, default_value_t = MarkerRecognition::default().chroma_threshold)]
        chroma: u16,
        /// How far a sample's hue may be from a colour's, in degrees.
        #[arg(long, default_value_t = MarkerRecognition::default().hue_window)]
        hue_window: u8,
        /// Keep the samples around every marker the hub passes in this
        /// file, a line for each four: the time, then for each sample the
        /// ms since the one before, hue, saturation and value.
        #[arg(long, value_name = "FILE")]
        capture: Option<std::path::PathBuf>,
        /// Download the program even if the record has the hub.
        #[arg(long)]
        download: bool,
    },
}

type Failure = Box<dyn std::error::Error>;

/// The one hub hubctl holds.
const HUB: HubID = HubID(1);

/// How long the radio gets to let go of a hub before hubctl ends anyway.
const RELEASE_WITHIN: Duration = Duration::from_secs(8);

#[tokio::main]
async fn main() -> Result<(), Failure> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    match Cli::parse().command {
        Command::Scan { seconds } => scan(seconds).await,
        Command::Info { hub, seconds } => info(hub, seconds).await,
        Command::Connect { hub, download } => {
            let bench = PuppetBench {
                config: PuppetConfig::default(),
                desired: PuppetDesiredState::default(),
            };
            keep(hub, download, bench, false, None).await
        }
        Command::Puppet {
            hub,
            trains,
            pulses,
            inverted,
            acceleration,
            deceleration,
            download,
        } => {
            let config = puppet_config(&trains, &pulses, &inverted, acceleration, deceleration)?;
            let bench = PuppetBench {
                config,
                desired: PuppetDesiredState::default(),
            };
            keep(hub, download, bench, true, None).await
        }
        Command::Drive {
            hub,
            sensor,
            motors,
            inverted,
            slow,
            cruise,
            fast,
            acceleration,
            deceleration,
            colors,
            chroma,
            hue_window,
            capture,
            download,
        } => {
            let inverted: Vec<Port> = inverted.iter().map(|p| port(p)).collect::<Result<_, _>>()?;
            let mut recognition = MarkerRecognition {
                chroma_threshold: chroma,
                hue_window,
                colors: vec![],
            };
            for name in &colors {
                let color = color(name)?;
                if assumed_hue(color).is_none() {
                    return Err(format!("{name} cannot be told by its hue").into());
                }
                recognition = recognition.with_color(color);
            }
            let mut config = PilotConfig {
                speeds: SpeedConfiguration {
                    slow,
                    cruise,
                    fast,
                    acceleration,
                    deceleration,
                },
                recognition,
                capture: capture.is_some(),
                ..PilotConfig::default()
            };
            if let Some(sensor) = sensor {
                config = config.with_device(port(&sensor)?, pilot::PilotDevice::Sensor);
            }
            for motor in &motors {
                let port = port(motor)?;
                let inverted = inverted.contains(&port);
                config = config.with_device(port, pilot::PilotDevice::TrainMotor { inverted });
            }
            let captured = capture.map(std::fs::File::create).transpose()?;
            let bench = PilotBench {
                config,
                window: LegWindow::new(),
                markers: 0,
            };
            keep(hub, download, bench, true, captured).await
        }
    }
}

async fn scan(seconds: f32) -> Result<(), Failure> {
    let names = ble::scan_for_hub_names(Duration::from_secs_f32(seconds)).await?;
    if names.is_empty() {
        println!("no Pybricks hub advertises");
    }
    for name in names {
        println!("{name}");
    }
    Ok(())
}

async fn info(hub: String, seconds: f32) -> Result<(), Failure> {
    let (transport, mut events) = BleTransport::start().await?;
    println!("looking for {hub} (ctrl-c gives up)");
    transport.send_request(TransportRequest::Find { hub: hub.clone() });

    let mut listen_until = None;
    loop {
        let deadline = async {
            match listen_until {
                Some(deadline) => tokio::time::sleep_until(deadline).await,
                None => std::future::pending().await,
            }
        };
        let event = tokio::select! {
            event = events.recv() => event.ok_or("the transport ended")?,
            _ = deadline => break,
            _ = tokio::signal::ctrl_c() => break,
        };
        match event {
            TransportEvent::Discovered { .. } => {}
            TransportEvent::Found { hub } => {
                println!("found, connecting");
                transport.send_request(TransportRequest::Connect { hub });
            }
            TransportEvent::Connected { info, .. } => {
                println!("firmware  {}", String::from_utf8_lossy(&info.firmware));
                match ProfileVersion::decode(&info.profile) {
                    Ok(v) => println!(
                        "profile   {}.{}.{}{}",
                        v.major,
                        v.minor,
                        v.patch,
                        if v.has_app_data() {
                            ""
                        } else {
                            " (no AppData)"
                        }
                    ),
                    Err(_) => println!("profile   unreadable: {:?}", info.profile),
                }
                match HubCapabilities::decode(&info.capabilities) {
                    Ok(c) => println!(
                        "max write {} bytes, {} per AppData write\nprogram   up to {} bytes{}",
                        c.max_write_size,
                        c.max_app_data_write(),
                        c.max_program_size,
                        if c.takes_multi_mpy_v6() {
                            ""
                        } else {
                            " (no multi-mpy v6)"
                        }
                    ),
                    Err(_) => println!("capabilities unreadable: {:?}", info.capabilities),
                }
                listen_until = Some(tokio::time::Instant::now() + Duration::from_secs_f32(seconds));
            }
            TransportEvent::Notification { bytes, .. } => match PybricksEvent::decode(&bytes) {
                Ok(PybricksEvent::Status { flags }) => println!(
                    "status    {:#06x}{}",
                    flags.0,
                    if flags.program_running() {
                        " program running"
                    } else {
                        ""
                    }
                ),
                Ok(PybricksEvent::Stdout(text)) => {
                    println!("stdout    {:?}", String::from_utf8_lossy(&text))
                }
                Ok(PybricksEvent::AppData(data)) => println!("appdata   {data:?}"),
                Ok(PybricksEvent::Other { kind }) => {
                    println!("event {kind}   {} bytes", bytes.len() - 1)
                }
                Err(_) => println!("malformed {bytes:?}"),
            },
            TransportEvent::Disconnected { .. } => {
                println!("disconnected");
                return Ok(());
            }
            TransportEvent::WriteAccepted { .. } | TransportEvent::WriteRejected { .. } => {}
        }
    }

    transport.send_request(TransportRequest::StopFinding { hub: hub.clone() });
    transport.send_request(TransportRequest::Disconnect { hub });
    // The radio lets go before the process ends, or the next connect fails.
    let released = async {
        while let Some(event) = events.recv().await {
            if matches!(event, TransportEvent::Disconnected { .. }) {
                break;
            }
        }
    };
    let _ = tokio::time::timeout(RELEASE_WITHIN, released).await;
    Ok(())
}

/// The record of downloads that hubctl keeps, apart from any layout store.
fn record_path() -> std::path::PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))
        .unwrap_or_else(|| ".".into());
    state.join("brickrail/hubctl-downloaded-hubs")
}

fn port(text: &str) -> Result<Port, Failure> {
    let mut letters = text.chars();
    match (letters.next().and_then(Port::from_letter), letters.next()) {
        (Some(port), None) => Ok(port),
        _ => Err(format!("{text:?} is no port; ports are A to F").into()),
    }
}

fn puppet_config(
    trains: &[String],
    pulses: &[String],
    inverted: &[String],
    acceleration: u8,
    deceleration: u8,
) -> Result<PuppetConfig, Failure> {
    let inverted: Vec<Port> = inverted.iter().map(|p| port(p)).collect::<Result<_, _>>()?;
    let mut config = PuppetConfig::default();
    for train in trains {
        let port = port(train)?;
        let inverted = inverted.contains(&port);
        let device = PuppetDevice::TrainMotor {
            inverted,
            acceleration,
            deceleration,
        };
        config = config.with_device(port, device);
    }
    for pulse in pulses {
        let mut fields = pulse.split(':');
        let port = port(fields.next().unwrap_or_default())?;
        let length = fields.next().map(str::parse).transpose()?.unwrap_or(300);
        let strength = fields.next().map(str::parse).transpose()?.unwrap_or(80);
        let device = PuppetDevice::PulseMotor {
            inverted: inverted.contains(&port),
            length: Duration::from_millis(length),
            strength,
        };
        config = config.with_device(port, device);
    }
    Ok(config)
}

/// What hubctl keeps a hub ready as, and what typed lines and the hub's
/// reports do to its desired state.
trait Bench {
    fn program(&self) -> &'static HubProgram;
    fn config(&self) -> Vec<u8>;
    fn desired(&self) -> Vec<u8>;
    /// Takes a typed line.
    fn typed(&mut self, line: &str) -> Result<(), Failure>;
    /// Takes the hub's report, and says what is new in it.
    fn report(&mut self, _report: &[u8]) {}
}

struct PuppetBench {
    config: PuppetConfig,
    desired: PuppetDesiredState,
}

impl Bench for PuppetBench {
    fn program(&self) -> &'static HubProgram {
        &PUPPET_HUB
    }

    fn config(&self) -> Vec<u8> {
        self.config.encode()
    }

    fn desired(&self) -> Vec<u8> {
        self.desired.encode()
    }

    fn typed(&mut self, line: &str) -> Result<(), Failure> {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            [] => {}
            ["stop"] => {
                for slot in &mut self.desired.ports {
                    if matches!(slot, PortDesiredState::Speed(_)) {
                        *slot = PortDesiredState::Nothing;
                    }
                }
            }
            [letter, value] => {
                let port = port(letter)?;
                let wanted = match (self.config.ports[port.index()], value) {
                    (Some(PuppetDevice::TrainMotor { .. }), duty) => {
                        PortDesiredState::Speed(duty.parse()?)
                    }
                    (Some(PuppetDevice::PulseMotor { .. }), "a" | "A") => {
                        PortDesiredState::Pulse(PulseState::A)
                    }
                    (Some(PuppetDevice::PulseMotor { .. }), "b" | "B") => {
                        PortDesiredState::Pulse(PulseState::B)
                    }
                    (Some(PuppetDevice::PulseMotor { .. }), _) => {
                        return Err("a pulse motor takes a or b".into());
                    }
                    (None, _) => {
                        return Err(format!("nothing is configured on {}", port.letter()).into());
                    }
                };
                self.desired = self.desired.with_port(port, wanted);
            }
            _ => {
                return Err("type a port and a value, such as `A 50` or `C a`, or `stop`".into());
            }
        }
        Ok(())
    }
}

struct PilotBench {
    config: PilotConfig,
    window: LegWindow,
    markers: u32,
}

impl Bench for PilotBench {
    fn program(&self) -> &'static HubProgram {
        &PILOT_HUB
    }

    fn config(&self) -> Vec<u8> {
        self.config.encode()
    }

    fn desired(&self) -> Vec<u8> {
        self.window.desired_state()
    }

    fn typed(&mut self, line: &str) -> Result<(), Failure> {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            [] => {}
            ["stop"] => {
                self.window.begin_new_epoch();
                self.markers = 0;
                println!("epoch {}", self.window.epoch());
            }
            [facing @ ("f" | "b"), ref markers @ ..] => {
                let facing = if facing == "f" {
                    Facing::Forward
                } else {
                    Facing::Backward
                };
                let mut leg = DriverLeg {
                    facing,
                    markers: vec![],
                };
                for word in markers {
                    let (marker, times) = match word.split_once('*') {
                        Some((marker, times)) => (marker, times.parse()?),
                        None => (*word, 1),
                    };
                    leg.markers
                        .extend(std::iter::repeat_n(typed_marker(marker)?, times));
                }
                if leg.markers.len() > MAX_MARKERS {
                    return Err(format!("a leg holds {MAX_MARKERS} markers at most").into());
                }
                self.window.push_leg(&leg);
            }
            _ => return Err(LEG_HELP.into()),
        }
        Ok(())
    }

    fn report(&mut self, report: &[u8]) {
        let waiting = self.window.unaccepted_leg_count();
        let progress = self.window.take_report(report);
        if self.window.unaccepted_leg_count() < waiting {
            println!(
                "          leg accepted, {} waiting",
                self.window.unaccepted_leg_count()
            );
        }
        for _ in 0..progress.marker_hits {
            self.markers += 1;
            println!("          marker {} passed", self.markers);
        }
        if let Some(fault) = progress.fault {
            println!("          fault: {fault:?}; `stop` clears it");
        }
        if progress.legs_lost {
            println!("          the program began again and lost its legs; `stop` begins anew");
        }
    }
}

const LEG_HELP: &str = "type a leg: `f` or `b` for its facing, then its markers, each a speed \
    (s, c, f) and a colour (r, y, g, b, c, w, k, or - for any), the first being the one the \
    train stands at. `f c- fr sb` drives forward at cruise, fast past red and slow past blue. \
    `c-*20` is twenty of a marker. `stop` stops the train and clears a fault.";

fn typed_marker(word: &str) -> Result<DriverMarker, Failure> {
    let mut letters = word.chars();
    let speed = match letters.next() {
        Some('s') => TrainSpeed::Slow,
        Some('c') => TrainSpeed::Cruise,
        Some('f') => TrainSpeed::Fast,
        _ => return Err(LEG_HELP.into()),
    };
    let color = match (letters.next(), letters.next()) {
        (Some('-'), None) => MarkerColor::None,
        (Some(letter), None) => color(&letter.to_string())?,
        _ => return Err(LEG_HELP.into()),
    };
    Ok(DriverMarker {
        color,
        speed,
        position: 0.0,
    })
}

/// A marker colour by its name or its letter.
fn color(text: &str) -> Result<MarkerColor, Failure> {
    Ok(match text {
        "r" | "red" => MarkerColor::Red,
        "y" | "yellow" => MarkerColor::Yellow,
        "g" | "green" => MarkerColor::Green,
        "b" | "blue" => MarkerColor::Blue,
        "c" | "cyan" => MarkerColor::Cyan,
        "w" | "white" => MarkerColor::White,
        "k" | "black" => MarkerColor::Black,
        _ => return Err(format!("{text:?} is no marker colour").into()),
    })
}

/// Where the lines a capturing hub prints go, when they are kept.
type Captured = Option<std::fs::File>;

fn show(host: &HardwareHost, outputs: Vec<HardwareOutput>, captured: &mut Captured) {
    use std::io::Write;
    let seconds = host.now().as_millis() as f32 / 1000.0;
    for output in outputs {
        match output {
            HardwareOutput::StateChanged(HardwareStateChange::HubStatusChanged(change)) => {
                match change.status {
                    HubStatus {
                        state,
                        failure: Some(failure),
                    } => println!("{seconds:8.2}  {state:?}: {failure:?}"),
                    HubStatus { state, .. } => println!("{seconds:8.2}  {state:?}"),
                }
            }
            HardwareOutput::Log { line, .. } => match (line.strip_prefix('~'), captured.as_mut()) {
                (Some(sample), Some(file)) => {
                    if let Err(error) = writeln!(file, "{seconds:.2}{sample}") {
                        println!("the capture could not be written: {error}");
                    }
                }
                _ => println!("{seconds:8.2}  | {line}"),
            },
            HardwareOutput::Transport(_)
            | HardwareOutput::Downloaded { .. }
            | HardwareOutput::StateChanged(_)
            | HardwareOutput::MarkerHit(_)
            | HardwareOutput::TrainFaulted { .. }
            | HardwareOutput::HubLost { .. } => {}
        }
    }
}

/// Brings a hub to ready as what `bench` makes of it and keeps it there,
/// showing its states and what its program prints. With `typing`, lines
/// from standard input go to the bench.
async fn keep(
    hub: String,
    download: bool,
    mut bench: impl Bench,
    typing: bool,
    mut captured: Captured,
) -> Result<(), Failure> {
    let rejected = |rejection| format!("{rejection:?}");
    let mut record = DownloadRecord::open(record_path())?;
    if download {
        record.remove(&hub)?;
    }
    let mut host = HardwareHost::start(record).await?;
    let program = bench.program();
    host.set_hub(HUB, &hub, program, bench.config())
        .map_err(rejected)?;
    println!(
        "program {} build digest {:08x}; ctrl-c disconnects",
        program.name, program.build_digest
    );
    let outputs = host.connect(HUB).map_err(rejected)?;
    show(&host, outputs, &mut captured);

    // Typed lines come from a thread of their own: a read of the terminal
    // cannot be interrupted, and must not keep the process from ending.
    let (typed_lines, mut lines) = tokio::sync::mpsc::unbounded_channel();
    if typing {
        std::thread::spawn(move || {
            for line in std::io::stdin().lines().map_while(Result::ok) {
                if typed_lines.send(line).is_err() {
                    return;
                }
            }
        });
    }
    let mut desired = vec![];
    let mut connected = false;
    loop {
        tokio::select! {
            outputs = host.next_outputs() => show(&host, outputs, &mut captured),
            line = lines.recv(), if typing => {
                let Some(line) = line else { break };
                if let Err(error) = bench.typed(&line) {
                    println!("{error}");
                }
            }
            _ = tokio::signal::ctrl_c() => break,
        }
        let state = host.hardware().hub_status(HUB).map(|status| status.state);
        if state == Some(HubState::Ready)
            && let Some(report) = host.hardware().latest_report(HUB)
        {
            let report = report.to_vec();
            bench.report(&report);
        }
        if bench.desired() != desired {
            desired = bench.desired();
            let outputs = host
                .set_desired_state(HUB, desired.clone())
                .map_err(rejected)?;
            show(&host, outputs, &mut captured);
        }
        connected |= state != Some(HubState::Disconnected);
        if connected && state == Some(HubState::Disconnected) {
            break;
        }
    }
    let outputs = host.disconnect(HUB).map_err(rejected)?;
    show(&host, outputs, &mut captured);
    // The radio lets go before the process ends; a second ctrl-c does not
    // wait for it.
    println!("letting go of the hub");
    tokio::select! {
        outputs = host.wait_until_released(RELEASE_WITHIN) => show(&host, outputs, &mut captured),
        _ = tokio::signal::ctrl_c() => {}
    }
    // Not by returning: the thread reading the terminal would hold it up.
    std::process::exit(0)
}
