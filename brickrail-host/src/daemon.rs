//! The daemon as a library: its options and how it starts. The daemon
//! binary is this behind a command line, and the desktop app is this with a
//! window. See "Core and hosts" in `docs/design/architecture.md`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::layout_host::LayoutHost;
use crate::server::{self, TransportLink};
use crate::web_ui;

/// How the daemon reaches hubs.
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum HubTransportChoice {
    /// Reach hubs over this machine's Bluetooth radio.
    Bluetooth,
    /// Fake hubs: every hub the layout names is there. No radio is used.
    Fake,
    /// No hubs: hub commands and real runs are rejected.
    None,
}

/// The options of the daemon, the same wherever it runs.
#[derive(clap::Args)]
pub struct DaemonOptions {
    /// The folder of the layout store. Without it, the folder `brickrail/layouts`
    /// among the user's data.
    #[arg(long)]
    pub store: Option<PathBuf>,
    /// The address to serve on. Every machine that reaches it can use the
    /// layout: there are no accounts and no encryption.
    #[arg(long, default_value = "0.0.0.0:4810")]
    pub listen: SocketAddr,
    #[arg(long, value_enum, default_value = "bluetooth")]
    pub hubs: HubTransportChoice,
}

/// The folder of the layout store when no option names one.
pub fn default_store_dir() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("brickrail").join("layouts"))
}

pub type DaemonError = Box<dyn std::error::Error + Send + Sync>;

/// A daemon that serves.
pub struct RunningDaemon {
    /// The address the daemon listens on.
    pub listen_address: SocketAddr,
    serving: JoinHandle<std::io::Result<()>>,
}

impl RunningDaemon {
    /// The URL of the web UI for a client on this machine.
    pub fn local_url(&self) -> String {
        let mut address = self.listen_address;
        if address.ip().is_unspecified() {
            address.set_ip(IpAddr::V4(Ipv4Addr::LOCALHOST));
        }
        format!("http://{address}")
    }

    /// Waits until the daemon stops serving, which it does on a failure
    /// only.
    pub async fn wait_until_serving_ends(self) -> Result<(), DaemonError> {
        Ok(self.serving.await??)
    }
}

/// Opens the layout store, begins to serve and returns.
pub async fn start_daemon(options: DaemonOptions) -> Result<RunningDaemon, DaemonError> {
    let transport = match options.hubs {
        HubTransportChoice::Bluetooth => Some(TransportLink::bluetooth().await?),
        HubTransportChoice::Fake => Some(TransportLink::fake_hubs()),
        HubTransportChoice::None => None,
    };
    let store_dir = match options.store {
        Some(store_dir) => store_dir,
        None => {
            default_store_dir().ok_or("this system names no folder for user data: pass --store")?
        }
    };
    log::info!("the layout store is {}", store_dir.display());
    let host = LayoutHost::open(store_dir, transport.is_some())?;
    let listener = TcpListener::bind(options.listen).await?;
    let listen_address = listener.local_addr()?;
    if web_ui::is_embedded() {
        log::info!("serving on http://{listen_address}");
    } else {
        log::warn!("serving the socket alone on {listen_address}: this build carries no web UI");
    }
    let serving = tokio::spawn(server::serve(listener, host, transport));
    Ok(RunningDaemon {
        listen_address,
        serving,
    })
}
