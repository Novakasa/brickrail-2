//! hubctl: a hub on the bench, by hand. A thin host over the same transport
//! and core the daemon uses; it holds no protocol logic of its own.

use std::time::Duration;

use brickrail_core::hubs::programs::PUPPET;
use brickrail_core::hubs::pybricks::{Capabilities, Event, ProfileVersion};
use brickrail_core::hubs::transport::{TransportEvent, TransportRequest};
use brickrail_core::hubs::{HubState, Output};
use brickrail_host::ble::{self, BleTransport};
use brickrail_host::hubs::HubsHost;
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
}

type Failure = Box<dyn std::error::Error>;

/// How long the radio gets to let go of a hub before hubctl ends anyway.
const RELEASE_WITHIN: Duration = Duration::from_secs(8);

#[tokio::main]
async fn main() -> Result<(), Failure> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    match Cli::parse().command {
        Command::Scan { seconds } => scan(seconds).await,
        Command::Info { hub, seconds } => info(hub, seconds).await,
        Command::Connect { hub, download } => connect(hub, download).await,
    }
}

async fn scan(seconds: f32) -> Result<(), Failure> {
    let names = ble::scan(Duration::from_secs_f32(seconds)).await?;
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
    transport.request(TransportRequest::Find { hub: hub.clone() });

    let mut listen_until = None;
    loop {
        let deadline = async {
            match listen_until {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        let event = tokio::select! {
            event = events.recv() => event.ok_or("the transport ended")?,
            _ = deadline => break,
            _ = tokio::signal::ctrl_c() => break,
        };
        match event {
            TransportEvent::Found { hub } => {
                println!("found, connecting");
                transport.request(TransportRequest::Connect { hub });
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
                match Capabilities::decode(&info.capabilities) {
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
            TransportEvent::Notification { bytes, .. } => match Event::decode(&bytes) {
                Ok(Event::Status { flags }) => println!(
                    "status    {:#06x}{}",
                    flags.0,
                    if flags.program_running() {
                        " program running"
                    } else {
                        ""
                    }
                ),
                Ok(Event::Stdout(text)) => {
                    println!("stdout    {:?}", String::from_utf8_lossy(&text))
                }
                Ok(Event::AppData(data)) => println!("appdata   {data:?}"),
                Ok(Event::Other { kind }) => println!("event {kind}   {} bytes", bytes.len() - 1),
                Err(_) => println!("malformed {bytes:?}"),
            },
            TransportEvent::Disconnected { .. } => {
                println!("disconnected");
                return Ok(());
            }
            TransportEvent::WriteTaken { .. } | TransportEvent::WriteRefused { .. } => {}
        }
    }

    transport.request(TransportRequest::StopFinding { hub: hub.clone() });
    transport.request(TransportRequest::Disconnect { hub });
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

fn show(host: &HubsHost, outputs: Vec<Output>) {
    let at = host.now().as_millis() as f32 / 1000.0;
    for output in outputs {
        match output {
            Output::State {
                state,
                failure: Some(failure),
                ..
            } => {
                println!("{at:8.2}  {state:?}: {failure:?}")
            }
            Output::State { state, .. } => println!("{at:8.2}  {state:?}"),
            Output::Log { line, .. } => println!("{at:8.2}  | {line}"),
            Output::Transport(_) | Output::Downloaded { .. } => {}
        }
    }
}

async fn connect(hub: String, download: bool) -> Result<(), Failure> {
    let mut record = DownloadRecord::open(record_path())?;
    if download {
        record.remove(&hub)?;
    }
    let mut host = HubsHost::start(record).await?;
    host.apply(|hubs, now| hubs.set_hub(now, &hub, &PUPPET, vec![]))
        .map_err(|rejection| format!("{rejection:?}"))?;
    println!(
        "program {} build {:08x}; ctrl-c disconnects",
        PUPPET.name, PUPPET.build
    );
    let outputs = host
        .connect(&hub)
        .map_err(|rejection| format!("{rejection:?}"))?;
    show(&host, outputs);

    let mut connected = false;
    loop {
        tokio::select! {
            outputs = host.next() => show(&host, outputs),
            _ = tokio::signal::ctrl_c() => break,
        }
        let state = host.hubs().state(&hub).map(|(state, _)| state);
        connected |= state != Some(HubState::Disconnected);
        if connected && state == Some(HubState::Disconnected) {
            let outputs = host.released(RELEASE_WITHIN).await;
            show(&host, outputs);
            return Ok(());
        }
    }
    let outputs = host
        .disconnect(&hub)
        .map_err(|rejection| format!("{rejection:?}"))?;
    show(&host, outputs);
    let outputs = host.released(RELEASE_WITHIN).await;
    show(&host, outputs);
    Ok(())
}
