//! The daemon: the host library behind a port. Everything it does is in
//! `brickrail-host`.

use std::net::SocketAddr;
use std::path::PathBuf;

use brickrail_host::layout_host::LayoutHost;
use brickrail_host::server::{self, TransportLink};
use clap::{Parser, ValueEnum};
use tokio::net::TcpListener;

#[derive(Clone, Copy, ValueEnum)]
enum Hubs {
    /// Reach hubs over this machine's Bluetooth radio.
    Bluetooth,
    /// Fake hubs: every hub the layout names is there. No radio is used.
    Fake,
    /// No hubs: hub commands and real runs are rejected.
    None,
}

#[derive(Parser)]
#[command(about = "Hosts a brickrail layout and serves the web UI and its socket")]
struct Args {
    /// The folder of the layout store.
    #[arg(long, default_value = "layouts")]
    store: PathBuf,
    /// The folder of the built web UI, such as `web/dist`. Without it only
    /// the socket is served.
    #[arg(long)]
    web: Option<PathBuf>,
    /// The address to serve on. Every machine that reaches it can use the
    /// layout: there are no accounts and no encryption.
    #[arg(long, default_value = "0.0.0.0:4810")]
    listen: SocketAddr,
    #[arg(long, value_enum, default_value = "bluetooth")]
    hubs: Hubs,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args = Args::parse();
    let transport = match args.hubs {
        Hubs::Bluetooth => Some(TransportLink::bluetooth().await?),
        Hubs::Fake => Some(TransportLink::fake_hubs()),
        Hubs::None => None,
    };
    let host = LayoutHost::open(args.store, transport.is_some())?;
    let listener = TcpListener::bind(args.listen).await?;
    log::info!("serving on http://{}", listener.local_addr()?);
    server::serve(listener, host, transport, args.web).await?;
    Ok(())
}
