//! The daemon: the host library behind a command line. Everything it does
//! is in `brickrail-host`.

use brickrail_host::daemon::{DaemonError, DaemonOptions, start_daemon};
use clap::Parser;

#[derive(Parser)]
#[command(about = "Hosts a brickrail layout and serves the web UI and its socket")]
struct Args {
    #[command(flatten)]
    daemon: DaemonOptions,
}

#[tokio::main]
async fn main() -> Result<(), DaemonError> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let daemon = start_daemon(Args::parse().daemon).await?;
    daemon.wait_until_serving_ends().await
}
