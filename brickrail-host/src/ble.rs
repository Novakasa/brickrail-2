//! The transport over Bluetooth: carries out the hubs component's
//! `TransportRequest`s with btleplug and turns what the radio does into
//! `TransportEvent`s. It reaches the Pybricks profile and gives the bytes no
//! meaning. See "The hubs component" in `docs/design/hubs.md`.

use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::time::Duration;

use brickrail_core::hubs::pybricks;
use brickrail_core::hubs::transport::{HubInfo, TransportEvent, TransportRequest};
use btleplug::api::{
    Central, CentralEvent, Characteristic, Manager as _, Peripheral as _, ScanFilter,
    ValueNotification, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use futures::{Stream, StreamExt};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::AbortHandle;
use uuid::Uuid;

pub use btleplug::Error;

const SERVICE: Uuid = Uuid::from_u128(pybricks::SERVICE_UUID);
const COMMAND_EVENT: Uuid = Uuid::from_u128(pybricks::COMMAND_EVENT_UUID);
const CAPABILITIES: Uuid = Uuid::from_u128(pybricks::CAPABILITIES_UUID);
const FIRMWARE_REVISION: Uuid = Uuid::from_u128(pybricks::FIRMWARE_REVISION_UUID);
const SOFTWARE_REVISION: Uuid = Uuid::from_u128(pybricks::SOFTWARE_REVISION_UUID);

/// How long connecting, and then discovering services, may each take.
const CONNECT_STEP_TIMEOUT: Duration = Duration::from_secs(10);
/// How often a scan that failed to start is tried again.
const SCAN_RETRY: Duration = Duration::from_secs(2);

type Notifications = Pin<Box<dyn Stream<Item = ValueNotification> + Send>>;

/// The handle of a running transport. Dropping it ends the transport.
pub struct BleTransport {
    requests: UnboundedSender<TransportRequest>,
}

impl BleTransport {
    /// Starts the transport on the first Bluetooth adapter. The events it
    /// emits arrive on the returned receiver.
    pub async fn start() -> Result<(BleTransport, UnboundedReceiver<TransportEvent>), Error> {
        let adapter = first_adapter().await?;
        let central = adapter.events().await?;
        let stale = known_peripherals(&adapter).await?;
        let (requests, request_rx) = mpsc::unbounded_channel();
        let (events, event_rx) = mpsc::unbounded_channel();
        let (internal, internal_rx) = mpsc::unbounded_channel();
        let actor = Actor {
            adapter,
            events,
            internal,
            wanted: HashSet::new(),
            scanning: false,
            stale,
            found: HashMap::new(),
            links: HashMap::new(),
        };
        tokio::spawn(actor.run(request_rx, internal_rx, central));
        Ok((BleTransport { requests }, event_rx))
    }

    pub fn request(&self, request: TransportRequest) {
        // The transport ends only when this handle is dropped.
        let _ = self.requests.send(request);
    }
}

/// The names of the Pybricks hubs seen advertising within `duration`.
pub async fn scan(duration: Duration) -> Result<Vec<String>, Error> {
    let adapter = first_adapter().await?;
    let mut central = adapter.events().await?;
    let mut stale = known_peripherals(&adapter).await?;
    adapter.start_scan(pybricks_filter()).await?;
    let mut names = vec![];
    let deadline = tokio::time::sleep(duration);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            event = central.next() => {
                let Some(event) = event else { break };
                let Some(id) = sighting(&event, &mut stale) else { continue };
                if let Some(name) = name_of(&adapter, &id).await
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

fn pybricks_filter() -> ScanFilter {
    ScanFilter {
        services: vec![SERVICE],
    }
}

/// The peripherals the system remembers from before. Being remembered says
/// nothing about advertising now, so they count as seen only once the radio
/// hears them.
async fn known_peripherals(adapter: &Adapter) -> Result<HashSet<PeripheralId>, Error> {
    Ok(adapter
        .peripherals()
        .await?
        .iter()
        .map(|peripheral| peripheral.id())
        .collect())
}

/// The peripheral an event shows to be advertising now, if any.
fn sighting(event: &CentralEvent, stale: &mut HashSet<PeripheralId>) -> Option<PeripheralId> {
    match event {
        // Heard on the air.
        CentralEvent::RssiUpdate { id, .. }
        | CentralEvent::ManufacturerDataAdvertisement { id, .. }
        | CentralEvent::ServiceDataAdvertisement { id, .. } => {
            stale.remove(id);
            Some(id.clone())
        }
        // Also what the system reports of a peripheral it only remembers.
        CentralEvent::DeviceDiscovered(id) | CentralEvent::ServicesAdvertisement { id, .. } => {
            (!stale.contains(id)).then(|| id.clone())
        }
        _ => None,
    }
}

async fn name_of(adapter: &Adapter, id: &PeripheralId) -> Option<String> {
    let peripheral = adapter.peripheral(id).await.ok()?;
    peripheral.properties().await.ok()??.local_name
}

/// A hub that is being connected to or is connected.
struct Link {
    id: PeripheralId,
    peripheral: Peripheral,
    /// The writer task's queue, once connected.
    writes: Option<UnboundedSender<Vec<u8>>>,
    tasks: Vec<AbortHandle>,
}

struct Connection {
    info: HubInfo,
    command: Characteristic,
    notifications: Notifications,
}

enum Internal {
    ConnectDone {
        hub: String,
        result: Result<Connection, Error>,
    },
}

struct Actor {
    adapter: Adapter,
    events: UnboundedSender<TransportEvent>,
    internal: UnboundedSender<Internal>,
    /// The hubs being looked for.
    wanted: HashSet<String>,
    scanning: bool,
    stale: HashSet<PeripheralId>,
    /// Hubs found and not yet connected to.
    found: HashMap<String, Peripheral>,
    links: HashMap<String, Link>,
}

impl Actor {
    async fn run(
        mut self,
        mut requests: UnboundedReceiver<TransportRequest>,
        mut internal: UnboundedReceiver<Internal>,
        mut central: Pin<Box<dyn Stream<Item = CentralEvent> + Send>>,
    ) {
        let mut retry = tokio::time::interval(SCAN_RETRY);
        loop {
            tokio::select! {
                request = requests.recv() => match request {
                    Some(request) => self.handle_request(request).await,
                    None => break,
                },
                Some(message) = internal.recv() => self.handle_internal(message),
                event = central.next() => match event {
                    Some(event) => self.handle_central(event).await,
                    None => break,
                },
                _ = retry.tick() => self.update_scan().await,
            }
        }
        for (_, link) in self.links.drain() {
            close(link);
        }
        if self.scanning {
            let _ = self.adapter.stop_scan().await;
        }
    }

    fn emit(&self, event: TransportEvent) {
        let _ = self.events.send(event);
    }

    async fn handle_request(&mut self, request: TransportRequest) {
        match request {
            TransportRequest::Find { hub } => {
                self.found.remove(&hub);
                self.wanted.insert(hub);
                self.update_scan().await;
            }
            TransportRequest::StopFinding { hub } => {
                self.wanted.remove(&hub);
                self.found.remove(&hub);
                self.update_scan().await;
            }
            TransportRequest::Connect { hub } => self.connect(hub),
            TransportRequest::Write { hub, bytes } => {
                let queue = self.links.get(&hub).and_then(|link| link.writes.as_ref());
                if queue.is_none_or(|queue| queue.send(bytes).is_err()) {
                    self.emit(TransportEvent::WriteRefused { hub });
                }
            }
            TransportRequest::Disconnect { hub } => {
                self.found.remove(&hub);
                if let Some(link) = self.links.remove(&hub) {
                    self.stale.insert(link.id.clone());
                    close(link);
                }
                self.emit(TransportEvent::Disconnected { hub });
            }
        }
    }

    fn connect(&mut self, hub: String) {
        let Some(peripheral) = self.found.remove(&hub) else {
            log::warn!("{hub}: asked to connect to a hub that was not found");
            self.emit(TransportEvent::Disconnected { hub });
            return;
        };
        let internal = self.internal.clone();
        let task = tokio::spawn({
            let hub = hub.clone();
            let peripheral = peripheral.clone();
            async move {
                let result = open(&peripheral).await;
                let _ = internal.send(Internal::ConnectDone { hub, result });
            }
        });
        let link = Link {
            id: peripheral.id(),
            peripheral,
            writes: None,
            tasks: vec![task.abort_handle()],
        };
        if let Some(old) = self.links.insert(hub, link) {
            close(old);
        }
    }

    fn handle_internal(&mut self, message: Internal) {
        match message {
            Internal::ConnectDone { hub, result } => {
                // A link that ended meanwhile has been answered already.
                let Some(link) = self.links.get_mut(&hub) else {
                    return;
                };
                match result {
                    Ok(connection) => {
                        let (writes, queue) = mpsc::unbounded_channel();
                        let writer = tokio::spawn(write_in_order(
                            hub.clone(),
                            link.peripheral.clone(),
                            connection.command,
                            queue,
                            self.events.clone(),
                        ));
                        let pump = tokio::spawn(pump_notifications(
                            hub.clone(),
                            connection.notifications,
                            self.events.clone(),
                        ));
                        link.writes = Some(writes);
                        link.tasks = vec![writer.abort_handle(), pump.abort_handle()];
                        self.emit(TransportEvent::Connected {
                            hub,
                            info: connection.info,
                        });
                    }
                    Err(error) => {
                        log::warn!("{hub}: connecting failed: {error}");
                        if let Some(link) = self.links.remove(&hub) {
                            self.stale.insert(link.id.clone());
                            close(link);
                        }
                        self.emit(TransportEvent::Disconnected { hub });
                    }
                }
            }
        }
    }

    async fn handle_central(&mut self, event: CentralEvent) {
        if let CentralEvent::DeviceDisconnected(id) = &event {
            self.stale.insert(id.clone());
            let hub = self
                .links
                .iter()
                .find(|(_, link)| &link.id == id)
                .map(|(hub, _)| hub.clone());
            if let Some(hub) = hub {
                if let Some(link) = self.links.remove(&hub) {
                    close(link);
                }
                self.emit(TransportEvent::Disconnected { hub });
            }
            return;
        }
        if self.wanted.is_empty() {
            return;
        }
        let Some(id) = sighting(&event, &mut self.stale) else {
            return;
        };
        let Some(name) = name_of(&self.adapter, &id).await else {
            return;
        };
        if !self.wanted.remove(&name) {
            return;
        }
        match self.adapter.peripheral(&id).await {
            Ok(peripheral) => {
                self.found.insert(name.clone(), peripheral);
                self.emit(TransportEvent::Found { hub: name });
            }
            Err(error) => {
                log::warn!("{name}: seen and then gone: {error}");
                self.wanted.insert(name);
            }
        }
        self.update_scan().await;
    }

    /// Scans exactly while a hub is being looked for.
    async fn update_scan(&mut self) {
        let wanted = !self.wanted.is_empty();
        if wanted && !self.scanning {
            match self.adapter.start_scan(pybricks_filter()).await {
                Ok(()) => self.scanning = true,
                Err(error) => log::warn!("scan did not start: {error}"),
            }
        } else if !wanted && self.scanning {
            if let Err(error) = self.adapter.stop_scan().await {
                log::warn!("scan did not stop: {error}");
            }
            self.scanning = false;
        }
    }
}

/// Ends a link's tasks and lets go of its hub, without waiting for the radio.
fn close(link: Link) {
    for task in &link.tasks {
        task.abort();
    }
    tokio::spawn(async move {
        if let Err(error) = link.peripheral.disconnect().await {
            log::debug!("disconnect: {error}");
        }
    });
}

/// Connects, reads what the hub says of itself and subscribes to its events.
async fn open(peripheral: &Peripheral) -> Result<Connection, Error> {
    peripheral
        .connect_with_timeout(CONNECT_STEP_TIMEOUT)
        .await?;
    peripheral
        .discover_services_with_timeout(CONNECT_STEP_TIMEOUT)
        .await?;
    let characteristics = peripheral.characteristics();
    let find = |uuid: Uuid| {
        characteristics
            .iter()
            .find(|characteristic| characteristic.uuid == uuid)
            .cloned()
            .ok_or(Error::NoSuchCharacteristic)
    };
    let command = find(COMMAND_EVENT)?;
    let info = HubInfo {
        firmware: peripheral.read(&find(FIRMWARE_REVISION)?).await?,
        profile: peripheral.read(&find(SOFTWARE_REVISION)?).await?,
        capabilities: peripheral.read(&find(CAPABILITIES)?).await?,
    };
    // The stream first, so no event after subscribing is missed.
    let notifications = peripheral.notifications().await?;
    peripheral.subscribe(&command).await?;
    Ok(Connection {
        info,
        command,
        notifications,
    })
}

/// Writes one at a time, each acknowledged by the hub, and answers each.
async fn write_in_order(
    hub: String,
    peripheral: Peripheral,
    command: Characteristic,
    mut queue: UnboundedReceiver<Vec<u8>>,
    events: UnboundedSender<TransportEvent>,
) {
    while let Some(bytes) = queue.recv().await {
        let hub = hub.clone();
        let event = match peripheral
            .write(&command, &bytes, WriteType::WithResponse)
            .await
        {
            Ok(()) => TransportEvent::WriteTaken { hub },
            Err(error) => {
                log::debug!("{hub}: write refused: {error}");
                TransportEvent::WriteRefused { hub }
            }
        };
        let _ = events.send(event);
    }
}

async fn pump_notifications(
    hub: String,
    mut notifications: Notifications,
    events: UnboundedSender<TransportEvent>,
) {
    while let Some(notification) = notifications.next().await {
        if notification.uuid == COMMAND_EVENT {
            let _ = events.send(TransportEvent::Notification {
                hub: hub.clone(),
                bytes: notification.value,
            });
        }
    }
}
