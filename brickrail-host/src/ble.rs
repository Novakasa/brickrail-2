//! The transport over Bluetooth: carries out the hardware component's
//! `TransportRequest`s with btleplug and turns what the radio does into
//! `TransportEvent`s. It reaches the Pybricks profile and gives the bytes no
//! meaning. See "The hardware component" in `docs/design/hubs.md`.

use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::time::Duration;

use brickrail_core::hardware::pybricks;
use brickrail_core::hardware::transport::{HubInfo, TransportEvent, TransportRequest};
use btleplug::api::{
    Central, CentralEvent, Characteristic, Manager as _, Peripheral as _, ScanFilter,
    ValueNotification, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use futures::{Stream, StreamExt};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::{AbortHandle, JoinSet};
use uuid::Uuid;

pub use btleplug::Error;

const PYBRICKS_SERVICE: Uuid = Uuid::from_u128(pybricks::SERVICE_UUID);
const COMMAND_EVENT_CHARACTERISTIC: Uuid = Uuid::from_u128(pybricks::COMMAND_EVENT_UUID);
const CAPABILITIES_CHARACTERISTIC: Uuid = Uuid::from_u128(pybricks::CAPABILITIES_UUID);
const FIRMWARE_REVISION_CHARACTERISTIC: Uuid = Uuid::from_u128(pybricks::FIRMWARE_REVISION_UUID);
const SOFTWARE_REVISION_CHARACTERISTIC: Uuid = Uuid::from_u128(pybricks::SOFTWARE_REVISION_UUID);

/// How long connecting, and then discovering services, may each take.
const CONNECT_STEP_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the radio has to let go of a hub before the transport stops
/// waiting for it. BlueZ takes two to three seconds.
const RELEASE_TIMEOUT: Duration = Duration::from_secs(6);
/// How often a scan that failed to start is tried again.
const SCAN_RETRY: Duration = Duration::from_secs(2);

type NotificationStream = Pin<Box<dyn Stream<Item = ValueNotification> + Send>>;

/// The handle of a running transport. Dropping it ends the transport.
pub struct BleTransport {
    request_sender: UnboundedSender<TransportRequest>,
}

impl BleTransport {
    /// Starts the transport on the first Bluetooth adapter. The events it
    /// emits arrive on the returned receiver.
    pub async fn start() -> Result<(BleTransport, UnboundedReceiver<TransportEvent>), Error> {
        let adapter = first_adapter().await?;
        let central_events = adapter.events().await?;
        let remembered_peripherals = remembered_peripherals(&adapter).await?;
        let (request_sender, request_receiver) = mpsc::unbounded_channel();
        let (event_sender, event_receiver) = mpsc::unbounded_channel();
        let (message_sender, message_receiver) = mpsc::unbounded_channel();
        let actor = BleTransportActor {
            adapter,
            event_sender,
            message_sender,
            wanted_hub_names: HashSet::new(),
            discovered_hub_names: None,
            is_scanning: false,
            unheard_peripherals: remembered_peripherals,
            found_peripherals: HashMap::new(),
            links: HashMap::new(),
            pending_release_numbers: HashMap::new(),
            release_tasks: JoinSet::new(),
            release_count: 0,
        };
        tokio::spawn(actor.run(request_receiver, message_receiver, central_events));
        Ok((BleTransport { request_sender }, event_receiver))
    }

    pub fn send_request(&self, request: TransportRequest) {
        // The transport ends only when this handle is dropped.
        let _ = self.request_sender.send(request);
    }
}

/// The names of the Pybricks hubs seen advertising within `duration`.
pub async fn scan_for_hub_names(duration: Duration) -> Result<Vec<String>, Error> {
    let adapter = first_adapter().await?;
    let mut central_events = adapter.events().await?;
    let mut unheard_peripherals = remembered_peripherals(&adapter).await?;
    adapter.start_scan(pybricks_scan_filter()).await?;
    let mut names = vec![];
    let deadline = tokio::time::sleep(duration);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            event = central_events.next() => {
                let Some(event) = event else { break };
                let Some(id) = advertising_peripheral(&event, &mut unheard_peripherals) else { continue };
                if let Some(name) = peripheral_name(&adapter, &id).await
                    && !names.contains(&name)
                {
                    names.push(name);
                }
            }
        }
    }
    adapter.stop_scan().await?;
    Ok(names)
}

async fn first_adapter() -> Result<Adapter, Error> {
    let manager = Manager::new().await?;
    manager
        .adapters()
        .await?
        .into_iter()
        .next()
        .ok_or(Error::NoAdapterAvailable)
}

fn pybricks_scan_filter() -> ScanFilter {
    ScanFilter {
        services: vec![PYBRICKS_SERVICE],
    }
}

/// The peripherals the system remembers from before. Being remembered says
/// nothing about advertising now, so they count as seen only once the radio
/// hears them.
async fn remembered_peripherals(adapter: &Adapter) -> Result<HashSet<PeripheralId>, Error> {
    Ok(adapter
        .peripherals()
        .await?
        .iter()
        .map(|peripheral| peripheral.id())
        .collect())
}

/// The peripheral an event shows to be advertising now, if any.
fn advertising_peripheral(
    event: &CentralEvent,
    unheard_peripherals: &mut HashSet<PeripheralId>,
) -> Option<PeripheralId> {
    match event {
        // Heard on the air.
        CentralEvent::RssiUpdate { id, .. }
        | CentralEvent::ManufacturerDataAdvertisement { id, .. }
        | CentralEvent::ServiceDataAdvertisement { id, .. } => {
            unheard_peripherals.remove(id);
            Some(id.clone())
        }
        // Also what the system reports of a peripheral it only remembers.
        CentralEvent::DeviceDiscovered(id) | CentralEvent::ServicesAdvertisement { id, .. } => {
            (!unheard_peripherals.contains(id)).then(|| id.clone())
        }
        _ => None,
    }
}

async fn peripheral_name(adapter: &Adapter, id: &PeripheralId) -> Option<String> {
    let peripheral = adapter.peripheral(id).await.ok()?;
    peripheral.properties().await.ok()??.local_name
}

/// A hub that is being connected to or is connected.
struct BleLink {
    peripheral_id: PeripheralId,
    peripheral: Peripheral,
    /// The writer task's queue, once connected.
    write_queue: Option<UnboundedSender<Vec<u8>>>,
    task_handles: Vec<AbortHandle>,
}

struct BleConnection {
    hub_info: HubInfo,
    command_characteristic: Characteristic,
    notification_stream: NotificationStream,
}

enum ActorMessage {
    ConnectFinished {
        hub: String,
        result: Result<BleConnection, Error>,
    },
    /// The radio let go of the hub, or ran out of time to.
    Released { hub: String, release_number: u64 },
}

struct BleTransportActor {
    adapter: Adapter,
    event_sender: UnboundedSender<TransportEvent>,
    message_sender: UnboundedSender<ActorMessage>,
    /// The hubs being looked for.
    wanted_hub_names: HashSet<String>,
    /// The hubs told of in the discovery under way, or `None` with none.
    discovered_hub_names: Option<HashSet<String>>,
    is_scanning: bool,
    unheard_peripherals: HashSet<PeripheralId>,
    /// Hubs found and not yet connected to.
    found_peripherals: HashMap<String, Peripheral>,
    links: HashMap<String, BleLink>,
    /// The hubs the radio is letting go of, each with the number of its
    /// release. `Disconnected` is emitted when the radio is done, since a
    /// connect made before that fails.
    pending_release_numbers: HashMap<String, u64>,
    release_tasks: JoinSet<()>,
    release_count: u64,
}

impl BleTransportActor {
    async fn run(
        mut self,
        mut requests: UnboundedReceiver<TransportRequest>,
        mut messages: UnboundedReceiver<ActorMessage>,
        mut central_events: Pin<Box<dyn Stream<Item = CentralEvent> + Send>>,
    ) {
        let mut scan_retry_interval = tokio::time::interval(SCAN_RETRY);
        loop {
            tokio::select! {
                request = requests.recv() => match request {
                    Some(request) => self.handle_request(request).await,
                    None => break,
                },
                Some(message) = messages.recv() => self.handle_actor_message(message),
                Some(_) = self.release_tasks.join_next() => {}
                event = central_events.next() => match event {
                    Some(event) => self.handle_central_event(event).await,
                    None => break,
                },
                _ = scan_retry_interval.tick() => self.start_or_stop_scan().await,
            }
        }
        let links: Vec<_> = self.links.drain().collect();
        for (hub, link) in links {
            self.release_link(hub, link);
        }
        if self.is_scanning {
            let _ = self.adapter.stop_scan().await;
        }
        // Leave the radio free for whoever comes next.
        while self.release_tasks.join_next().await.is_some() {}
    }

    /// Ends a link's tasks and lets go of its hub. `Disconnected` follows
    /// when the radio has let go.
    fn release_link(&mut self, hub: String, link: BleLink) {
        log::debug!("{hub}: letting go");
        for task in &link.task_handles {
            task.abort();
        }
        self.unheard_peripherals.insert(link.peripheral_id.clone());
        self.release_count += 1;
        let release_number = self.release_count;
        self.pending_release_numbers
            .insert(hub.clone(), release_number);
        let message_sender = self.message_sender.clone();
        self.release_tasks.spawn(async move {
            match tokio::time::timeout(RELEASE_TIMEOUT, link.peripheral.disconnect()).await {
                Ok(Ok(())) => log::debug!("{hub}: let go"),
                Ok(Err(error)) => log::debug!("{hub}: letting go failed: {error}"),
                Err(_) => log::warn!("{hub}: the radio did not let go in time"),
            }
            let _ = message_sender.send(ActorMessage::Released {
                hub,
                release_number,
            });
        });
    }

    fn send_event(&self, event: TransportEvent) {
        let _ = self.event_sender.send(event);
    }

    async fn handle_request(&mut self, request: TransportRequest) {
        match request {
            TransportRequest::Find { hub } => {
                self.found_peripherals.remove(&hub);
                self.wanted_hub_names.insert(hub);
                self.start_or_stop_scan().await;
            }
            TransportRequest::StopFinding { hub } => {
                self.wanted_hub_names.remove(&hub);
                self.found_peripherals.remove(&hub);
                self.start_or_stop_scan().await;
            }
            TransportRequest::Discover => {
                self.discovered_hub_names = Some(HashSet::new());
                self.start_or_stop_scan().await;
            }
            TransportRequest::StopDiscovering => {
                self.discovered_hub_names = None;
                self.start_or_stop_scan().await;
            }
            TransportRequest::Connect { hub } => self.begin_connect(hub),
            TransportRequest::Write { hub, bytes } => {
                let write_queue = self
                    .links
                    .get(&hub)
                    .and_then(|link| link.write_queue.as_ref());
                if write_queue.is_none_or(|write_queue| write_queue.send(bytes).is_err()) {
                    self.send_event(TransportEvent::WriteRejected { hub });
                }
            }
            TransportRequest::Disconnect { hub } => {
                self.found_peripherals.remove(&hub);
                match self.links.remove(&hub) {
                    Some(link) => self.release_link(hub, link),
                    None if self.pending_release_numbers.contains_key(&hub) => {}
                    None => self.send_event(TransportEvent::Disconnected { hub }),
                }
            }
        }
    }

    fn begin_connect(&mut self, hub: String) {
        let Some(peripheral) = self.found_peripherals.remove(&hub) else {
            log::warn!("{hub}: asked to connect to a hub that was not found");
            self.send_event(TransportEvent::Disconnected { hub });
            return;
        };
        let message_sender = self.message_sender.clone();
        let task = tokio::spawn({
            let hub = hub.clone();
            let peripheral = peripheral.clone();
            async move {
                let result = open_connection(&peripheral).await;
                let _ = message_sender.send(ActorMessage::ConnectFinished { hub, result });
            }
        });
        let link = BleLink {
            peripheral_id: peripheral.id(),
            peripheral,
            write_queue: None,
            task_handles: vec![task.abort_handle()],
        };
        // What is still owed for an earlier connection must not be taken
        // for the end of this one.
        self.pending_release_numbers.remove(&hub);
        if let Some(replaced_link) = self.links.insert(hub.clone(), link) {
            self.release_link(hub.clone(), replaced_link);
            self.pending_release_numbers.remove(&hub);
        }
    }

    fn handle_actor_message(&mut self, message: ActorMessage) {
        match message {
            ActorMessage::ConnectFinished { hub, result } => {
                // A link that ended meanwhile has been answered already.
                let Some(link) = self.links.get_mut(&hub) else {
                    return;
                };
                match result {
                    Ok(connection) => {
                        let (write_queue, queued_writes) = mpsc::unbounded_channel();
                        let writer_task = tokio::spawn(write_in_order(
                            hub.clone(),
                            link.peripheral.clone(),
                            connection.command_characteristic,
                            queued_writes,
                            self.event_sender.clone(),
                        ));
                        let notification_task = tokio::spawn(forward_notifications(
                            hub.clone(),
                            connection.notification_stream,
                            self.event_sender.clone(),
                        ));
                        link.write_queue = Some(write_queue);
                        link.task_handles =
                            vec![writer_task.abort_handle(), notification_task.abort_handle()];
                        self.send_event(TransportEvent::Connected {
                            hub,
                            info: connection.hub_info,
                        });
                    }
                    Err(error) => {
                        log::warn!("{hub}: connecting failed: {error}");
                        if let Some(link) = self.links.remove(&hub) {
                            self.release_link(hub, link);
                        }
                    }
                }
            }
            ActorMessage::Released {
                hub,
                release_number,
            } => {
                if self.pending_release_numbers.get(&hub) == Some(&release_number) {
                    self.pending_release_numbers.remove(&hub);
                    self.send_event(TransportEvent::Disconnected { hub });
                }
            }
        }
    }

    async fn handle_central_event(&mut self, event: CentralEvent) {
        if let CentralEvent::DeviceDisconnected(id) = &event {
            log::debug!("{id}: the radio reports it disconnected");
            self.unheard_peripherals.insert(id.clone());
            let hub = self
                .links
                .iter()
                .find(|(_, link)| &link.peripheral_id == id)
                .map(|(hub, _)| hub.clone());
            if let Some(hub) = hub
                && let Some(link) = self.links.remove(&hub)
            {
                self.release_link(hub, link);
            }
            return;
        }
        if self.wanted_hub_names.is_empty() && self.discovered_hub_names.is_none() {
            return;
        }
        let Some(id) = advertising_peripheral(&event, &mut self.unheard_peripherals) else {
            return;
        };
        let Some(name) = peripheral_name(&self.adapter, &id).await else {
            return;
        };
        if let Some(told) = &mut self.discovered_hub_names
            && told.insert(name.clone())
        {
            self.send_event(TransportEvent::Discovered { hub: name.clone() });
        }
        if !self.wanted_hub_names.remove(&name) {
            return;
        }
        log::debug!("{name}: found by {event:?}");
        match self.adapter.peripheral(&id).await {
            Ok(peripheral) => {
                self.found_peripherals.insert(name.clone(), peripheral);
                self.send_event(TransportEvent::Found { hub: name });
            }
            Err(error) => {
                log::warn!("{name}: seen and then gone: {error}");
                self.wanted_hub_names.insert(name);
            }
        }
        self.start_or_stop_scan().await;
    }

    /// Scans exactly while a hub is being looked for or hubs are discovered.
    async fn start_or_stop_scan(&mut self) {
        let any_hub_wanted =
            !self.wanted_hub_names.is_empty() || self.discovered_hub_names.is_some();
        if any_hub_wanted && !self.is_scanning {
            match self.adapter.start_scan(pybricks_scan_filter()).await {
                Ok(()) => self.is_scanning = true,
                Err(error) => log::warn!("scan did not start: {error}"),
            }
        } else if !any_hub_wanted && self.is_scanning {
            if let Err(error) = self.adapter.stop_scan().await {
                log::warn!("scan did not stop: {error}");
            }
            self.is_scanning = false;
        }
    }
}

/// Connects, reads what the hub says of itself and subscribes to its events.
async fn open_connection(peripheral: &Peripheral) -> Result<BleConnection, Error> {
    peripheral
        .connect_with_timeout(CONNECT_STEP_TIMEOUT)
        .await?;
    peripheral
        .discover_services_with_timeout(CONNECT_STEP_TIMEOUT)
        .await?;
    let characteristics = peripheral.characteristics();
    let find_characteristic = |uuid: Uuid| {
        characteristics
            .iter()
            .find(|characteristic| characteristic.uuid == uuid)
            .cloned()
            .ok_or(Error::NoSuchCharacteristic)
    };
    let command_characteristic = find_characteristic(COMMAND_EVENT_CHARACTERISTIC)?;
    let hub_info = HubInfo {
        firmware: peripheral
            .read(&find_characteristic(FIRMWARE_REVISION_CHARACTERISTIC)?)
            .await?,
        profile: peripheral
            .read(&find_characteristic(SOFTWARE_REVISION_CHARACTERISTIC)?)
            .await?,
        capabilities: peripheral
            .read(&find_characteristic(CAPABILITIES_CHARACTERISTIC)?)
            .await?,
    };
    // The stream first, so no event after subscribing is missed.
    let notification_stream = peripheral.notifications().await?;
    peripheral.subscribe(&command_characteristic).await?;
    Ok(BleConnection {
        hub_info,
        command_characteristic,
        notification_stream,
    })
}

/// Writes one at a time, each acknowledged by the hub, and answers each.
async fn write_in_order(
    hub: String,
    peripheral: Peripheral,
    command_characteristic: Characteristic,
    mut queued_writes: UnboundedReceiver<Vec<u8>>,
    event_sender: UnboundedSender<TransportEvent>,
) {
    while let Some(bytes) = queued_writes.recv().await {
        let hub = hub.clone();
        let event = match peripheral
            .write(&command_characteristic, &bytes, WriteType::WithResponse)
            .await
        {
            Ok(()) => TransportEvent::WriteAccepted { hub },
            Err(error) => {
                log::debug!("{hub}: write rejected: {error}");
                TransportEvent::WriteRejected { hub }
            }
        };
        let _ = event_sender.send(event);
    }
}

async fn forward_notifications(
    hub: String,
    mut notification_stream: NotificationStream,
    event_sender: UnboundedSender<TransportEvent>,
) {
    while let Some(notification) = notification_stream.next().await {
        if notification.uuid == COMMAND_EVENT_CHARACTERISTIC {
            let _ = event_sender.send(TransportEvent::Notification {
                hub: hub.clone(),
                bytes: notification.value,
            });
        }
    }
}
