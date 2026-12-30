//! The daemon as a library: its options and how it starts. The daemon
//! binary is this behind a command line, and the desktop app is this with a
//! window. See "Core and hosts" in `docs/design/architecture.md`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::sync::{Notify, watch};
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
    shutdown: DaemonShutdown,
}

/// The way to end a running daemon from the program around it, as when its
/// window is closed.
#[derive(Clone)]
pub struct DaemonShutdown {
    requested: Arc<Notify>,
    has_ended: watch::Receiver<bool>,
}

impl DaemonShutdown {
    /// Asks the daemon to end and waits until it has: a real run is ended
    /// in an emergency stop and the radio has let go of every hub. Returns
    /// at once when the daemon has ended already.
    pub async fn shut_down(mut self) {
        self.requested.notify_one();
        // An error means the daemon's task is gone, which is as ended.
        let _ = self.has_ended.wait_for(|has_ended| *has_ended).await;
    }
}

/// Completes when the process is asked to end: by ctrl-c, or on Unix by
/// the signal that asks a process to terminate.
async fn asked_to_terminate() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await
        }
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => tokio::select! {
                _ = ctrl_c => {}
                _ = terminate.recv() => {}
            },
            Err(_) => ctrl_c.await,
        }
    }
    #[cfg(not(unix))]
    ctrl_c.await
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

    /// The way to end this daemon.
    pub fn shutdown(&self) -> DaemonShutdown {
        self.shutdown.clone()
    }

    /// Waits until the daemon has ended: on a failure, when the process is
    /// asked to terminate, or when its `DaemonShutdown` asks. However it
    /// ends, the radio has let go of the hubs by then.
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
    let requested = Arc::new(Notify::new());
    let (ended, has_ended) = watch::channel(false);
    let shutdown = DaemonShutdown {
        requested: requested.clone(),
        has_ended,
    };
    let serving = tokio::spawn(async move {
        let asked_to_end = async {
            tokio::select! {
                _ = requested.notified() => {}
                _ = asked_to_terminate() => {
                    log::info!("asked to end; once more ends at once");
                    // Whoever asks again does not wait for the radio.
                    tokio::spawn(async {
                        asked_to_terminate().await;
                        std::process::exit(130);
                    });
                }
            }
        };
        let served = server::serve_until(listener, host, transport, asked_to_end).await;
        // Nobody may be waiting.
        let _ = ended.send(true);
        served
    });
    Ok(RunningDaemon {
        listen_address,
        serving,
        shutdown,
    })
}
