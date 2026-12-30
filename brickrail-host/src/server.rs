//! Serving clients: the embedded web UI over HTTP and, on the same port, the
//! socket a client reaches the layout host through. One task owns the
//! layout host and takes everything that happens in order: what clients
//! send, what the transport hears, and the time the session asked to be
//! woken at. See "Deployments" in `docs/design/architecture.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use axum::routing::get;
use brickrail_core::client_protocol::{ClientMessage, ClientRequest, HostMessage};
use brickrail_core::hardware::transport::{TransportEvent, TransportRequest};
use brickrail_core::session::{SessionInput, SessionRejection, SessionReply};
use brickrail_core::testing::hardware::{FakeAir, FakeHub};
use brickrail_core::time::{Duration, Time};
use futures::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::ble::{self, BleTransport};
use crate::layout_host::LayoutHost;
use crate::web_ui;

/// The path of the socket on the server.
/// The fake hubs there are before any is looked for: what a discovery hears.
const FAKE_HUB_NAMES: [&str; 3] = ["Fake hub red", "Fake hub green", "Fake hub blue"];

pub const SOCKET_PATH: &str = "/socket";

/// How long a train on a fake hub takes from one marker to the next.
const FAKE_MARKER_PASS_INTERVAL: Duration = Duration::from_secs(2);

fn fake_hub() -> FakeHub {
    let mut hub = FakeHub::default();
    hub.marker_pass_interval = Some(FAKE_MARKER_PASS_INTERVAL);
    hub
}

/// A transport as the server uses it: requests go in, events come out.
pub struct TransportLink {
    send_request: Box<dyn Fn(TransportRequest) + Send>,
    events: UnboundedReceiver<TransportEvent>,
}

impl TransportLink {
    /// The machine's Bluetooth radio.
    pub async fn bluetooth() -> Result<TransportLink, ble::Error> {
        let (transport, events) = BleTransport::start().await?;
        Ok(TransportLink {
            send_request: Box::new(move |request| transport.send_request(request)),
            events,
        })
    }

    /// Fake hubs in place of a radio: every hub that is looked for is there,
    /// powered and running no program, and a discovery hears a few more. A
    /// train on one rolls by itself, past a marker every so often. For
    /// trying the host and the UI with no hardware on the table.
    pub fn fake_hubs() -> TransportLink {
        let (send_request, mut requests) = unbounded_channel::<TransportRequest>();
        let (send_event, events) = unbounded_channel();
        tokio::spawn(async move {
            let began = Instant::now();
            let mut air = FakeAir::default();
            let mut hub_names = BTreeSet::new();
            for name in FAKE_HUB_NAMES {
                air.add_hub(name, fake_hub());
                hub_names.insert(name.to_string());
            }
            loop {
                let now = Time::from_millis(began.elapsed().as_millis() as u64);
                for event in air.advance_to_time(now) {
                    if send_event.send(event).is_err() {
                        return;
                    }
                }
                // The air records every request for tests to look at.
                air.requests.clear();
                let next_event = async {
                    match air.next_event_time() {
                        Some(time) => {
                            let at = began + std::time::Duration::from_millis(time.as_millis());
                            tokio::time::sleep_until(at.into()).await
                        }
                        None => std::future::pending().await,
                    }
                };
                tokio::select! {
                    request = requests.recv() => {
                        let Some(request) = request else { return };
                        if let TransportRequest::Find { hub } = &request
                            && hub_names.insert(hub.clone())
                        {
                            air.add_hub(hub, fake_hub());
                        }
                        let now = Time::from_millis(began.elapsed().as_millis() as u64);
                        air.handle_request(now, request);
                    }
                    _ = next_event => {}
                }
            }
        });
        TransportLink {
            send_request: Box::new(move |request| {
                // The task ends only with this link.
                let _ = send_request.send(request);
            }),
            events,
        }
    }
}

/// What reaches the task that owns the layout host.
enum ToHost {
    Connected {
        client: u64,
        messages: UnboundedSender<HostMessage>,
    },
    Message {
        client: u64,
        message: ClientMessage,
    },
    Disconnected {
        client: u64,
    },
}

#[derive(Clone)]
struct ServerState {
    to_host: UnboundedSender<ToHost>,
    next_client: Arc<AtomicU64>,
}

/// Serves clients on `listener` until the process ends: the socket, and
/// the embedded web UI to browsers.
pub async fn serve(
    listener: TcpListener,
    host: LayoutHost,
    transport: Option<TransportLink>,
) -> std::io::Result<()> {
    let (to_host, from_clients) = unbounded_channel();
    tokio::spawn(run_layout_host(host, transport, from_clients));
    let state = ServerState {
        to_host,
        next_client: Arc::new(AtomicU64::new(0)),
    };
    let router = Router::new()
        .route(SOCKET_PATH, get(upgrade_to_socket))
        .fallback(web_ui::serve_web_ui_file);
    axum::serve(listener, router.with_state(state)).await
}

async fn upgrade_to_socket(
    upgrade: WebSocketUpgrade,
    State(state): State<ServerState>,
) -> Response {
    upgrade.on_upgrade(move |socket| serve_client(socket, state))
}

/// Carries one client's messages to the layout host and the host's to the
/// client, until either side is gone.
async fn serve_client(socket: WebSocket, state: ServerState) {
    let client = state.next_client.fetch_add(1, Ordering::Relaxed);
    let (mut to_client, mut from_client) = socket.split();
    let (messages, mut host_messages) = unbounded_channel();
    if state
        .to_host
        .send(ToHost::Connected { client, messages })
        .is_err()
    {
        return;
    }
    let sending = tokio::spawn(async move {
        while let Some(message) = host_messages.recv().await {
            let text = serde_json::to_string(&message).expect("a host message is JSON");
            if to_client.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
    });
    while let Some(Ok(message)) = from_client.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        match serde_json::from_str::<ClientMessage>(text.as_str()) {
            Ok(message) => {
                let _ = state.to_host.send(ToHost::Message { client, message });
            }
            Err(error) => {
                log::warn!("client {client} sent what is no message: {error}");
                break;
            }
        }
    }
    let _ = state.to_host.send(ToHost::Disconnected { client });
    sending.abort();
}

/// The task that owns the layout host.
struct HostTask {
    host: LayoutHost,
    transport: Option<TransportLink>,
    clients: BTreeMap<u64, UnboundedSender<HostMessage>>,
    began: Instant,
    wake_at: Option<Time>,
}

async fn run_layout_host(
    host: LayoutHost,
    transport: Option<TransportLink>,
    mut from_clients: UnboundedReceiver<ToHost>,
) {
    let mut task = HostTask {
        host,
        transport,
        clients: BTreeMap::new(),
        began: Instant::now(),
        wake_at: None,
    };
    loop {
        let wake = async {
            match task.wake_at {
                Some(wake_at) => {
                    let at = task.began + std::time::Duration::from_millis(wake_at.as_millis());
                    tokio::time::sleep_until(at.into()).await
                }
                None => std::future::pending().await,
            }
        };
        let transport_event = async {
            match &mut task.transport {
                Some(transport) => transport.events.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            to_host = from_clients.recv() => match to_host {
                Some(to_host) => task.handle_client(to_host),
                // The server is gone.
                None => return,
            },
            event = transport_event => match event {
                Some(event) => {
                    task.handle_session_input(SessionInput::Transport(event))
                        .expect("what the transport says is not rejected");
                }
                None => {
                    log::error!("the transport ended");
                    task.transport = None;
                }
            },
            _ = wake => {
                task.handle_session_input(SessionInput::AdvanceTime)
                    .expect("time passing is not rejected");
            }
        }
    }
}

impl HostTask {
    fn now(&self) -> Time {
        Time::from_millis(self.began.elapsed().as_millis() as u64)
    }

    fn handle_client(&mut self, to_host: ToHost) {
        match to_host {
            ToHost::Connected { client, messages } => {
                let opened = HostMessage::Opened(Box::new(self.host.opened()));
                if messages.send(opened).is_ok() {
                    self.clients.insert(client, messages);
                }
            }
            ToHost::Disconnected { client } => {
                self.clients.remove(&client);
            }
            ToHost::Message { client, message } => {
                let ClientMessage { id, request } = message;
                let reply = match request {
                    // What the transport heard comes from the transport.
                    ClientRequest::Session(SessionInput::Transport(_)) => {
                        log::warn!("client {client} sent a transport event");
                        self.clients.remove(&client);
                        return;
                    }
                    ClientRequest::Session(input) => HostMessage::SessionReply {
                        id,
                        reply: self.handle_session_input(input),
                    },
                    ClientRequest::Store(request) => {
                        let outcome = self.host.handle_store_request(self.now(), request);
                        self.send_transport_requests(outcome.transport_requests);
                        if let Some(opened) = outcome.opened {
                            // Nothing is under way on a layout just opened.
                            self.wake_at = None;
                            self.send_to_all(HostMessage::Opened(Box::new(opened)));
                        }
                        HostMessage::StoreReply {
                            id,
                            reply: outcome.reply,
                        }
                    }
                };
                if let Some(messages) = self.clients.get(&client) {
                    let _ = messages.send(reply);
                }
            }
        }
    }

    /// Hands the session an input, carries out what it asks of the
    /// transport and tells every client what changed.
    fn handle_session_input(
        &mut self,
        input: SessionInput,
    ) -> Result<SessionReply, SessionRejection> {
        let outcome = self.host.handle_input(self.now(), input);
        self.wake_at = outcome.wake_at;
        self.send_transport_requests(outcome.transport_requests);
        for log_line in outcome.hub_log_lines {
            log::info!("hub {}: {}", log_line.hub.0, log_line.line);
        }
        if !outcome.updates.is_empty() {
            self.send_to_all(HostMessage::Updates(outcome.updates));
        }
        outcome.reply
    }

    fn send_transport_requests(&self, requests: Vec<TransportRequest>) {
        // A session on a host without a transport asks nothing of it.
        if let Some(transport) = &self.transport {
            for request in requests {
                (transport.send_request)(request);
            }
        }
    }

    fn send_to_all(&mut self, message: HostMessage) {
        self.clients
            .retain(|_, messages| messages.send(message.clone()).is_ok());
    }
}
