//! The layout host against a store on disk: what it opens, what it writes
//! as the session changes, and what each store request does. Then the
//! server, over a socket, with fake hubs for a transport.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use brickrail_core::client_protocol::{
    ClientMessage, ClientRequest, HostMessage, StoreRejection, StoreReply, StoreRequest,
};
use brickrail_core::editing::LayoutCommand;
use brickrail_core::hardware::{HardwareStateChange, HubCommand, HubState};
use brickrail_core::layout::Layout;
use brickrail_core::layout::hub::{Binding, HubData, PulseMotorData};
use brickrail_core::primitives::{HubID, Port, PulseMotorID};
use brickrail_core::session::{
    RunKind, SessionInput, SessionMode, SessionRejection, SessionReply, SessionUpdate,
};
use brickrail_core::stored;
use brickrail_core::time::Time;
use brickrail_host::layout_host::LayoutHost;
use brickrail_host::server::{self, SOCKET_PATH, TransportLink};
use brickrail_host::store::LayoutStore;
use futures::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const HUB: HubID = HubID(1);
const NOW: Time = Time::ZERO;

/// A folder of its own for one test's store, gone when the test ends.
struct StoreDir(PathBuf);

impl StoreDir {
    fn new() -> StoreDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("brickrail-store-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        StoreDir(dir)
    }

    fn host(&self) -> LayoutHost {
        LayoutHost::open(self.0.clone(), true).unwrap()
    }

    fn store(&self) -> LayoutStore {
        LayoutStore::open(self.0.clone()).unwrap()
    }
}

impl Drop for StoreDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn set_hub(name: &str) -> SessionInput {
    let name = name.to_string();
    SessionInput::LayoutCommand(LayoutCommand::SetHub {
        hub: HUB,
        data: Some(HubData { name }),
    })
}

/// A pulse motor on the hub: what makes the hub one the layout binds.
fn set_pulse_motor() -> SessionInput {
    let data = PulseMotorData {
        name: "points".to_string(),
        binding: Some(Binding {
            hub: HUB,
            port: Port::from_letter('A').unwrap(),
        }),
        inverted: false,
        pulse_length: brickrail_core::time::Duration::from_millis(200),
        pulse_strength: 80,
    };
    SessionInput::LayoutCommand(LayoutCommand::SetPulseMotor {
        pulse_motor: PulseMotorID(1),
        data: Some(data),
    })
}

fn request(host: &mut LayoutHost, request: StoreRequest) -> Result<StoreReply, StoreRejection> {
    host.handle_store_request(NOW, request).reply
}

fn names(host: &mut LayoutHost) -> Vec<String> {
    match request(host, StoreRequest::Layouts) {
        Ok(StoreReply::Listing(listing)) => listing.names,
        other => panic!("{other:?}"),
    }
}

fn create(host: &mut LayoutHost, name: &str) {
    let name = name.to_string();
    request(host, StoreRequest::Create { name }).unwrap();
}

#[test]
fn a_store_keeps_layouts_under_any_name() {
    let dir = StoreDir::new();
    let store = dir.store();
    for name in ["Loop", "loop", "a/b: ..\\c", "Übergang 2"] {
        store.create(name, name).unwrap();
    }
    assert_eq!(
        store.names().unwrap(),
        ["a/b: ..\\c", "Loop", "loop", "Übergang 2"]
    );
    assert_eq!(
        store.read("a/b: ..\\c").unwrap().unwrap().layout,
        "a/b: ..\\c"
    );
    assert_eq!(store.read("loop").unwrap().unwrap().layout, "loop");
    assert_eq!(store.read("missing").unwrap(), None);
    assert_eq!(store.free_name("Loop"), "Loop 2");
}

#[test]
fn a_host_with_an_empty_store_opens_a_new_layout() {
    let dir = StoreDir::new();
    let mut host = dir.host();
    let opened = host.opened();
    assert_eq!(opened.snapshot.layout, Layout::default());
    assert!(!opened.snapshot.has_unsaved_changes);
    assert_eq!(names(&mut host), [opened.name]);
}

#[test]
fn an_edit_is_kept_as_the_working_copy_and_found_by_the_next_host() {
    let dir = StoreDir::new();
    let mut host = dir.host();
    let name = host.opened().name;
    host.handle_input(NOW, set_hub("train hub")).reply.unwrap();

    let stored = dir.store().read(&name).unwrap().unwrap();
    assert!(stored.has_unsaved_changes);
    drop(host);
    let mut host = dir.host();
    let opened = host.opened();
    assert_eq!(opened.name, name);
    assert_eq!(opened.snapshot.layout.hubs[&HUB].name, "train hub");
    assert!(opened.snapshot.has_unsaved_changes);

    request(&mut host, StoreRequest::Save).unwrap();
    assert!(
        !dir.store()
            .read(&name)
            .unwrap()
            .unwrap()
            .has_unsaved_changes
    );
    assert!(!host.opened().snapshot.has_unsaved_changes);
}

#[test]
fn reverting_opens_the_saved_copy() {
    let dir = StoreDir::new();
    let mut host = dir.host();
    host.handle_input(NOW, set_hub("train hub")).reply.unwrap();

    let outcome = host.handle_store_request(NOW, StoreRequest::Revert);
    assert_eq!(outcome.reply, Ok(StoreReply::Done));
    let opened = outcome.opened.expect("the saved copy is opened");
    assert_eq!(opened.snapshot.layout, Layout::default());
    assert!(!opened.snapshot.has_unsaved_changes);
}

#[test]
fn layouts_are_created_renamed_opened_and_removed() {
    let dir = StoreDir::new();
    let mut host = dir.host();
    let first = host.opened().name;
    create(&mut host, " Loop ");
    assert_eq!(names(&mut host), ["Loop".to_string(), first.clone()]);

    let taken = StoreRequest::Create {
        name: "Loop".to_string(),
    };
    let taken_as = StoreRejection::Taken {
        name: "Loop".to_string(),
    };
    assert_eq!(request(&mut host, taken), Err(taken_as));
    let unnamed = StoreRequest::Rename {
        name: "Loop".to_string(),
        to: "  ".to_string(),
    };
    assert_eq!(request(&mut host, unnamed), Err(StoreRejection::Unnamed));

    let open = StoreRequest::Open {
        name: "Loop".to_string(),
    };
    let outcome = host.handle_store_request(NOW, open);
    assert_eq!(outcome.opened.unwrap().name, "Loop");

    // The open layout keeps being open under its new name.
    let rename = StoreRequest::Rename {
        name: "Loop".to_string(),
        to: "Oval".to_string(),
    };
    let outcome = host.handle_store_request(NOW, rename);
    assert_eq!(outcome.renamed.as_deref(), Some("Oval"));
    assert!(outcome.opened.is_none(), "it is the same layout");
    assert_eq!(host.opened().name, "Oval");
    drop(host);
    let mut host = dir.host();
    assert_eq!(host.opened().name, "Oval", "it was open last");

    // Removing the open layout opens another.
    let remove = StoreRequest::Remove {
        name: "Oval".to_string(),
    };
    let outcome = host.handle_store_request(NOW, remove);
    assert_eq!(outcome.opened.unwrap().name, first);
    assert_eq!(names(&mut host), [first]);
}

#[test]
fn a_layout_is_exported_and_imported_under_a_free_name() {
    let dir = StoreDir::new();
    let mut host = dir.host();
    let name = host.opened().name;
    host.handle_input(NOW, set_hub("train hub")).reply.unwrap();

    let export = StoreRequest::ExportLayout { name: name.clone() };
    let Ok(StoreReply::Document(document)) = request(&mut host, export) else {
        panic!("no document");
    };
    assert_eq!(
        stored::decode_layout(&document).unwrap().hubs[&HUB].name,
        "train hub"
    );

    let import = StoreRequest::ImportLayout {
        name: name.clone(),
        document,
    };
    assert_eq!(
        request(&mut host, import),
        Ok(StoreReply::Named(format!("{name} 2")))
    );
    let no_layout = StoreRequest::ImportLayout {
        name: "x".to_string(),
        document: "{}".to_string(),
    };
    assert!(matches!(
        request(&mut host, no_layout),
        Err(StoreRejection::NotImported { .. })
    ));
}

#[test]
fn another_layout_is_opened_in_edit_mode_only_and_its_hubs_are_disconnected() {
    let dir = StoreDir::new();
    let mut host = dir.host();
    create(&mut host, "Loop");
    host.handle_input(NOW, set_hub("train hub")).reply.unwrap();
    let connect = SessionInput::HubCommand(HubCommand::Connect { hub: HUB });
    let outcome = host.handle_input(NOW, connect);
    assert_eq!(outcome.transport_requests.len(), 1, "the hub is looked for");

    host.handle_input(NOW, SessionInput::BeginControl)
        .reply
        .unwrap();
    let open = StoreRequest::Open {
        name: "Loop".to_string(),
    };
    assert_eq!(
        request(&mut host, open.clone()),
        Err(StoreRejection::NotInEditMode)
    );

    host.handle_input(NOW, SessionInput::EndControl)
        .reply
        .unwrap();
    let outcome = host.handle_store_request(NOW, open);
    assert_eq!(outcome.reply, Ok(StoreReply::Done));
    assert_eq!(
        outcome.transport_requests.len(),
        1,
        "the looking is stopped"
    );
}

/// A client on a socket of a served host.
struct Client {
    socket: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    next_id: u32,
}

impl Client {
    async fn connect(address: std::net::SocketAddr) -> Client {
        let url = format!("ws://{address}{SOCKET_PATH}");
        let (socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        Client { socket, next_id: 0 }
    }

    async fn next_message(&mut self) -> HostMessage {
        let wait = tokio::time::timeout(Duration::from_secs(30), self.socket.next());
        match wait.await.expect("the host says something") {
            Some(Ok(Message::Text(text))) => serde_json::from_str(text.as_str()).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    /// Sends a session input and answers its reply with the updates that
    /// came before it.
    async fn send(
        &mut self,
        input: SessionInput,
    ) -> (Vec<SessionUpdate>, Result<SessionReply, SessionRejection>) {
        self.next_id += 1;
        let message = ClientMessage {
            id: self.next_id,
            request: ClientRequest::Session(input),
        };
        let text = serde_json::to_string(&message).unwrap();
        self.socket.send(Message::Text(text.into())).await.unwrap();
        let mut updates = vec![];
        loop {
            match self.next_message().await {
                HostMessage::Updates(more) => updates.extend(more),
                HostMessage::SessionReply { id, reply } if id == self.next_id => {
                    return (updates, reply);
                }
                other => panic!("{other:?}"),
            }
        }
    }
}

#[tokio::test]
async fn clients_edit_one_layout_and_a_real_run_begins_once_the_fake_hub_is_ready() {
    let dir = StoreDir::new();
    let host = dir.host();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let transport = Some(TransportLink::fake_hubs());
    tokio::spawn(server::serve(listener, host, transport));

    let mut first = Client::connect(address).await;
    let HostMessage::Opened(opened) = first.next_message().await else {
        panic!("a client is told what is open first");
    };
    assert_eq!(opened.snapshot.mode, SessionMode::Edit);

    // What one client edits, another is told, and one that connects later
    // starts from.
    let mut second = Client::connect(address).await;
    second.next_message().await;
    let (updates, reply) = first.send(set_hub("train hub")).await;
    assert!(matches!(reply, Ok(SessionReply::LayoutEdited(_))));
    assert_eq!(second.next_message().await, HostMessage::Updates(updates));
    first.send(set_pulse_motor()).await.1.unwrap();
    second.next_message().await;
    let mut third = Client::connect(address).await;
    let HostMessage::Opened(opened) = third.next_message().await else {
        panic!("a client is told what is open first");
    };
    assert_eq!(opened.snapshot.layout.hubs[&HUB].name, "train hub");

    // A real run waits for the hub, which every client watches come up.
    let begin = SessionInput::BeginControl;
    let (updates, reply) = first.send(begin).await;
    assert_eq!(reply, Ok(SessionReply::Done));
    assert_eq!(updates[0], SessionUpdate::ConnectingBegan);
    let mut states = vec![];
    loop {
        let HostMessage::Updates(updates) = second.next_message().await else {
            panic!("only updates are under way");
        };
        let mut began = false;
        for update in updates {
            match update {
                SessionUpdate::HardwareStateChanged(HardwareStateChange::HubStatusChanged(
                    change,
                )) => states.push(change.status.state),
                SessionUpdate::ControlBegan { run, .. } => {
                    assert_eq!(run, RunKind::Real);
                    began = true;
                }
                SessionUpdate::ConnectingBegan => {}
                SessionUpdate::HardwareStateChanged(
                    HardwareStateChange::HubDownloadProgressed { .. },
                ) => {}
                other => panic!("{other:?}"),
            }
        }
        if began {
            break;
        }
    }
    use HubState::*;
    assert_eq!(
        states,
        [
            Scanning,
            Connecting,
            Downloading,
            Starting,
            Configuring,
            Ready
        ]
    );
}

#[tokio::test]
async fn a_host_asked_to_end_stops_a_real_run_and_lets_go_of_its_hubs() {
    let dir = StoreDir::new();
    let host = dir.host();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let transport = Some(TransportLink::fake_hubs());
    let (ask_to_end, asked_to_end) = tokio::sync::oneshot::channel::<()>();
    let asked_to_end = async {
        let _ = asked_to_end.await;
    };
    let serving = tokio::spawn(server::serve_until(listener, host, transport, asked_to_end));

    let mut client = Client::connect(address).await;
    client.next_message().await;
    client.send(set_hub("train hub")).await.1.unwrap();
    client.send(set_pulse_motor()).await.1.unwrap();
    client.send(SessionInput::BeginControl).await.1.unwrap();
    loop {
        let HostMessage::Updates(updates) = client.next_message().await else {
            panic!("only updates are under way");
        };
        let began = |update: &SessionUpdate| matches!(update, SessionUpdate::ControlBegan { .. });
        if updates.iter().any(began) {
            break;
        }
    }

    ask_to_end.send(()).unwrap();
    let served = tokio::time::timeout(Duration::from_secs(10), serving).await;
    served
        .expect("the host ends in time")
        .unwrap()
        .expect("serving ended without a failure");

    // What it did on its way out, every client was told.
    let mut control_ended = false;
    let mut last_hub_state = None;
    let quiet = Duration::from_millis(300);
    while let Ok(Some(Ok(Message::Text(text)))) =
        tokio::time::timeout(quiet, client.socket.next()).await
    {
        let HostMessage::Updates(updates) = serde_json::from_str(text.as_str()).unwrap() else {
            panic!("only updates are under way");
        };
        for update in updates {
            match update {
                SessionUpdate::ControlEnded => control_ended = true,
                SessionUpdate::HardwareStateChanged(HardwareStateChange::HubStatusChanged(
                    change,
                )) => last_hub_state = Some(change.status.state),
                _ => {}
            }
        }
    }
    assert!(control_ended, "the real run ended");
    assert_eq!(last_hub_state, Some(HubState::Disconnected));
}
