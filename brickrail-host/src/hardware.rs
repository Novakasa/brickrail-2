//! Hosting the hardware component: gives it the time, carries its requests to
//! the Bluetooth transport and the transport's events back, and keeps the
//! download record. See "Core and hosts" in `docs/design/architecture.md`.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use brickrail_core::hardware::programs::HubProgram;
use brickrail_core::hardware::transport::{TransportEvent, TransportRequest};
use brickrail_core::hardware::{
    Hardware, HardwareInput, HardwareOutcome, HardwareOutput, HardwareRejection, HubCommand,
};
use brickrail_core::primitives::HubID;
use brickrail_core::time::Time;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::ble::{self, BleTransport};
use crate::record::DownloadRecord;

pub struct HardwareHost {
    hardware: Hardware,
    transport: BleTransport,
    events: UnboundedReceiver<TransportEvent>,
    record: DownloadRecord,
    began: Instant,
    wake_at: Option<Time>,
    /// The hubs the radio was asked to connect to and has not let go of.
    held: BTreeSet<String>,
}

impl HardwareHost {
    pub async fn start(record: DownloadRecord) -> Result<HardwareHost, ble::Error> {
        let (transport, events) = BleTransport::start().await?;
        let mut hardware = Hardware::new();
        hardware.set_download_record(record.hub_names().clone());
        Ok(HardwareHost {
            hardware,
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

    pub fn hardware(&self) -> &Hardware {
        &self.hardware
    }

    pub fn record_mut(&mut self) -> &mut DownloadRecord {
        &mut self.record
    }

    /// Carries out what the component asked for. Returns what is left for the
    /// caller: state changes and logs.
    fn carry_out(
        &mut self,
        outcome: HardwareOutcome,
    ) -> Result<Vec<HardwareOutput>, HardwareRejection> {
        self.wake_at = outcome.wake_at;
        let mut rest = vec![];
        for output in outcome.outputs {
            match output {
                HardwareOutput::Transport(request) => {
                    if let TransportRequest::Connect { hub } = &request {
                        self.held.insert(hub.clone());
                    }
                    self.transport.send_request(request)
                }
                HardwareOutput::Downloaded { hub_name } => {
                    if let Err(error) = self.record.insert(&hub_name) {
                        log::warn!("{hub_name}: the download was not recorded: {error}");
                    }
                }
                output => rest.push(output),
            }
        }
        outcome.reply.map(|()| rest)
    }

    fn handle(&mut self, input: HardwareInput) -> Result<Vec<HardwareOutput>, HardwareRejection> {
        let outcome = self.hardware.handle_input(self.now(), input);
        self.carry_out(outcome)
    }

    /// Adds a hub by hand, running `program` with `config`; a hub the
    /// component already has takes the configuration in place.
    pub fn set_hub(
        &mut self,
        hub: HubID,
        hub_name: &str,
        program: &'static HubProgram,
        config: Vec<u8>,
    ) -> Result<Vec<HardwareOutput>, HardwareRejection> {
        let outcome = self
            .hardware
            .set_hub(self.now(), hub, hub_name, program, config);
        self.carry_out(outcome)
    }

    /// Sets the desired state of a hub, as its program's protocol encodes it.
    pub fn set_desired_state(
        &mut self,
        hub: HubID,
        desired: Vec<u8>,
    ) -> Result<Vec<HardwareOutput>, HardwareRejection> {
        let outcome = self.hardware.set_desired_state(self.now(), hub, desired);
        self.carry_out(outcome)
    }

    /// The user connects a hub. The record says whether it was downloaded
    /// to.
    pub fn connect(&mut self, hub: HubID) -> Result<Vec<HardwareOutput>, HardwareRejection> {
        let command = HubCommand::Connect { hub };
        self.handle(HardwareInput::Command(command))
    }

    pub fn disconnect(&mut self, hub: HubID) -> Result<Vec<HardwareOutput>, HardwareRejection> {
        self.handle(HardwareInput::Command(HubCommand::Disconnect { hub }))
    }

    /// Waits for the next thing to happen, a transport event or the time
    /// the component asked to be woken at, and hands it to the component.
    pub async fn next_outputs(&mut self) -> Vec<HardwareOutput> {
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
                Some(event) => HardwareInput::Transport(event),
                // The transport lives as long as this host.
                None => std::future::pending().await,
            },
            _ = wake => HardwareInput::AdvanceTime,
        };
        if let HardwareInput::Transport(TransportEvent::Disconnected { hub }) = &input {
            self.held.remove(hub);
        }
        self.handle(input)
            .expect("events and time are not rejected")
    }

    /// Runs until the radio has let go of every hub, or `within` has passed.
    /// A host does this before it ends: a connect made while the radio still
    /// holds a hub fails, also from the next process.
    pub async fn wait_until_released(&mut self, within: Duration) -> Vec<HardwareOutput> {
        let mut outputs = vec![];
        let wait = async {
            while !self.held.is_empty() {
                outputs.extend(self.next_outputs().await);
            }
        };
        if tokio::time::timeout(within, wait).await.is_err() {
            log::warn!("the radio still holds {:?}", self.held);
        }
        outputs
    }
}
