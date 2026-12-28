//! Hosting the hubs component: gives it the time, carries its requests to
//! the Bluetooth transport and the transport's events back, and keeps the
//! download record. See "Core and hosts" in `docs/design/architecture.md`.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use brickrail_core::hubs::transport::{TransportEvent, TransportRequest};
use brickrail_core::hubs::{HubCommand, Hubs, Input, Outcome, Output, Rejection};
use brickrail_core::time::Time;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::ble::{self, BleTransport};
use crate::record::DownloadRecord;

pub struct HubsHost {
    hubs: Hubs,
    transport: BleTransport,
    events: UnboundedReceiver<TransportEvent>,
    record: DownloadRecord,
    began: Instant,
    wake_at: Option<Time>,
    /// The hubs the radio was asked to connect to and has not let go of.
    held: BTreeSet<String>,
}

impl HubsHost {
    pub async fn start(record: DownloadRecord) -> Result<HubsHost, ble::Error> {
        let (transport, events) = BleTransport::start().await?;
        Ok(HubsHost {
            hubs: Hubs::new(),
            transport,
            events,
            record,
            began: Instant::now(),
            wake_at: None,
            held: BTreeSet::new(),
        })
    }

    pub fn now(&self) -> Time {
        Time::from_millis(self.began.elapsed().as_millis() as u64)
    }

    pub fn hubs(&self) -> &Hubs {
        &self.hubs
    }

    pub fn record_mut(&mut self) -> &mut DownloadRecord {
        &mut self.record
    }

    /// Does something to the component at the current time and carries out
    /// what it asks for. Returns what is left for the caller: state changes
    /// and logs.
    pub fn apply(
        &mut self,
        act: impl FnOnce(&mut Hubs, Time) -> Outcome,
    ) -> Result<Vec<Output>, Rejection> {
        let now = self.now();
        let outcome = act(&mut self.hubs, now);
        self.wake_at = outcome.wake_at;
        let mut rest = vec![];
        for output in outcome.outputs {
            match output {
                Output::Transport(request) => {
                    if let TransportRequest::Connect { hub } = &request {
                        self.held.insert(hub.clone());
                    }
                    self.transport.request(request)
                }
                Output::Downloaded { hub } => {
                    if let Err(error) = self.record.insert(&hub) {
                        log::warn!("{hub}: the download was not recorded: {error}");
                    }
                }
                output => rest.push(output),
            }
        }
        outcome.reply.map(|()| rest)
    }

    /// The user connects a hub. The record says whether it was downloaded
    /// to.
    pub fn connect(&mut self, hub: &str) -> Result<Vec<Output>, Rejection> {
        let command = HubCommand::Connect {
            hub: hub.to_string(),
            downloaded: self.record.contains(hub),
        };
        self.apply(|hubs, now| hubs.handle(now, Input::Command(command)))
    }

    pub fn disconnect(&mut self, hub: &str) -> Result<Vec<Output>, Rejection> {
        let command = HubCommand::Disconnect {
            hub: hub.to_string(),
        };
        self.apply(|hubs, now| hubs.handle(now, Input::Command(command)))
    }

    /// Waits for the next thing to happen, a transport event or the time
    /// the component asked to be woken at, and hands it to the component.
    pub async fn next(&mut self) -> Vec<Output> {
        let wake = async {
            match self.wake_at {
                Some(wake) => {
                    let wake = self.began + std::time::Duration::from_millis(wake.as_millis());
                    tokio::time::sleep_until(wake.into()).await
                }
                None => std::future::pending().await,
            }
        };
        let input = tokio::select! {
            event = self.events.recv() => match event {
                Some(event) => Input::Transport(event),
                // The transport lives as long as this host.
                None => std::future::pending().await,
            },
            _ = wake => Input::Advance,
        };
        if let Input::Transport(TransportEvent::Disconnected { hub }) = &input {
            self.held.remove(hub);
        }
        self.apply(|hubs, now| hubs.handle(now, input))
            .expect("events and time are not rejected")
    }

    /// Runs until the radio has let go of every hub, or `within` has passed.
    /// A host does this before it ends: a connect made while the radio still
    /// holds a hub fails, also from the next process.
    pub async fn released(&mut self, within: Duration) -> Vec<Output> {
        let mut outputs = vec![];
        let wait = async {
            while !self.held.is_empty() {
                outputs.extend(self.next().await);
            }
        };
        if tokio::time::timeout(within, wait).await.is_err() {
            log::warn!("the radio still holds {:?}", self.held);
        }
        outputs
    }
}
