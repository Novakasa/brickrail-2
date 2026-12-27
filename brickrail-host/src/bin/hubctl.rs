//! hubctl: a hub on the bench, by hand. A thin host over the same transport
//! and core the daemon uses; it holds no protocol logic of its own.

use std::time::Duration;

use brickrail_core::hubs::pybricks::{Capabilities, Event, ProfileVersion};
use brickrail_core::hubs::transport::{TransportEvent, TransportRequest};
use brickrail_host::ble::{self, BleTransport};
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
}

type Failure = Box<dyn std::error::Error>;

#[tokio::main]
async fn main() -> Result<(), Failure> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    match Cli::parse().command {
        Command::Scan { seconds } => scan(seconds).await,
        Command::Info { hub, seconds } => info(hub, seconds).await,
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

    transport.request(TransportRequest::Disconnect { hub: hub.clone() });
    transport.request(TransportRequest::StopFinding { hub });
    // Let the radio let go before the process ends.
    tokio::time::sleep(Duration::from_millis(500)).await;
    Ok(())
}
