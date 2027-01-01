//! The host of one open layout: a session, the layout store it is opened
//! from and written to, and the download record. It is what a client's
//! socket reaches. It does no radio and no network: what the session asks
//! of the transport is handed to the caller. See "Core and hosts" and "The
//! layout store" in `docs/design/architecture.md`.

use std::io;
use std::path::PathBuf;

use brickrail_core::client_protocol::{Listing, Opened, StoreRejection, StoreReply, StoreRequest};
use brickrail_core::hardware::transport::TransportRequest;
use brickrail_core::hardware::{HubCommand, HubState};
use brickrail_core::layout::Layout;
use brickrail_core::session::{Session, SessionInput, SessionMode, SessionOutcome, SessionUpdate};
use brickrail_core::stored;
use brickrail_core::time::Time;

use crate::record::DownloadRecord;
use crate::store::LayoutStore;

/// The file in the store's folder that holds the download record.
const DOWNLOAD_RECORD: &str = "downloaded-hubs.txt";
/// The name of the layout made when the store has none. A client that
/// shows it can rename it.
const FIRST_LAYOUT_NAME: &str = "Untitled";
const LONGEST_NAME: usize = 80;

/// What a store request produced.
#[derive(Debug)]
pub struct StoreOutcome {
    /// For the sender of the request.
    pub reply: Result<StoreReply, StoreRejection>,
    /// The layout the host opened, for every client.
    pub opened: Option<Opened>,
    /// The name the open layout got, for every client.
    pub renamed: Option<String>,
    /// For the transport: the hubs of a layout that is no longer open are
    /// disconnected.
    pub transport_requests: Vec<TransportRequest>,
}

pub struct LayoutHost {
    store: LayoutStore,
    record: DownloadRecord,
    has_transport: bool,
    session: Session,
    name: String,
}

impl LayoutHost {
    /// Opens the store in `store_dir` and the layout that was open last,
    /// else any the store has, else a new one: a host always has a layout
    /// open. `has_transport` says whether the caller carries out transport
    /// requests.
    pub fn open(store_dir: PathBuf, has_transport: bool) -> io::Result<LayoutHost> {
        let store = LayoutStore::open(store_dir)?;
        let record = DownloadRecord::open(store.dir().join(DOWNLOAD_RECORD))?;
        let (name, session) = open_any_layout(&store, &record, has_transport)?;
        Ok(LayoutHost {
            store,
            record,
            has_transport,
            session,
            name,
        })
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The open layout as a client that connects starts from it.
    pub fn opened(&self) -> Opened {
        Opened {
            name: self.name.clone(),
            snapshot: self.session.snapshot(),
        }
    }

    /// Hands the session an input and writes what changed to the store. A
    /// write that fails is logged: the session goes on with what it holds.
    pub fn handle_input(&mut self, now: Time, input: SessionInput) -> SessionOutcome {
        let outcome = self.session.handle_input(now, input);
        if !outcome.virtual_marker_hit_errors.is_empty() {
            log::error!(
                "marker hits the simulation could not account for: {:?}",
                outcome.virtual_marker_hit_errors
            );
        }
        let layout_changed = outcome
            .updates
            .iter()
            .any(|update| matches!(update, SessionUpdate::LayoutChanges(_)));
        let mut written = Ok(());
        if layout_changed {
            // A layout undone back to its saved copy has no unsaved changes.
            written = written.and(if self.session.has_unsaved_changes() {
                let layout = stored::encode_layout(self.session.layout());
                self.store.write_working(&self.name, &layout)
            } else {
                self.store.drop_working(&self.name)
            });
        }
        if outcome.persistent_state_changed {
            let state = stored::encode_state(&self.session.persistent_state());
            written = written.and(self.store.write_state(&self.name, &state));
        }
        for hub_name in &outcome.downloaded_hub_names {
            written = written.and(self.record.insert(hub_name));
        }
        if let Err(error) = written {
            log::error!("the layout store was not written: {error}");
        }
        outcome
    }

    pub fn handle_store_request(&mut self, now: Time, request: StoreRequest) -> StoreOutcome {
        let mut outcome = StoreOutcome {
            reply: Ok(StoreReply::Done),
            opened: None,
            renamed: None,
            transport_requests: vec![],
        };
        outcome.reply = self.carry_out_store_request(now, request, &mut outcome);
        outcome
    }

    fn carry_out_store_request(
        &mut self,
        now: Time,
        request: StoreRequest,
        outcome: &mut StoreOutcome,
    ) -> Result<StoreReply, StoreRejection> {
        match request {
            StoreRequest::Layouts => Ok(StoreReply::Listing(Listing {
                names: self.store.names().map_err(store_failed)?,
                open: self.name.clone(),
            })),
            StoreRequest::Open { name } => {
                if name != self.name {
                    self.require_edit_mode()?;
                    let session = self.session_on_layout(&name)?;
                    self.replace_session(now, name, session, outcome)?;
                }
                Ok(StoreReply::Done)
            }
            StoreRequest::Create { name } => {
                let name = self.new_name(&name)?;
                let empty = stored::encode_layout(&Layout::default());
                self.store.create(&name, &empty).map_err(store_failed)?;
                Ok(StoreReply::Named(name))
            }
            StoreRequest::Rename { name, to } => {
                self.require_layout(&name)?;
                let to = self.new_name(&to)?;
                self.store.rename(&name, &to).map_err(store_failed)?;
                if name == self.name {
                    self.name = to.clone();
                    outcome.renamed = Some(to);
                }
                Ok(StoreReply::Done)
            }
            StoreRequest::Remove { name } => {
                self.require_layout(&name)?;
                if name != self.name {
                    self.store.remove(&name).map_err(store_failed)?;
                    return Ok(StoreReply::Done);
                }
                self.require_edit_mode()?;
                self.store.remove(&name).map_err(store_failed)?;
                let (name, session) =
                    open_any_layout(&self.store, &self.record, self.has_transport)
                        .map_err(store_failed)?;
                self.replace_session(now, name, session, outcome)?;
                Ok(StoreReply::Done)
            }
            StoreRequest::Save => {
                let layout = stored::encode_layout(self.session.layout());
                self.store.save(&self.name, &layout).map_err(store_failed)?;
                self.session.mark_layout_saved();
                Ok(StoreReply::Done)
            }
            StoreRequest::Revert => {
                self.require_edit_mode()?;
                let name = self.name.clone();
                let before = self.store.read(&name).map_err(store_failed)?;
                // The working copy is given back if the saved copy cannot
                // be read: the layout then stays as it is.
                self.store.drop_working(&name).map_err(store_failed)?;
                match self.session_on_layout(&name) {
                    Ok(session) => self.replace_session(now, name, session, outcome)?,
                    Err(rejection) => {
                        if let Some(before) = before.filter(|before| before.has_unsaved_changes) {
                            self.store
                                .write_working(&name, &before.layout)
                                .map_err(store_failed)?;
                        }
                        return Err(rejection);
                    }
                }
                Ok(StoreReply::Done)
            }
            StoreRequest::ExportLayout { name } => {
                let stored = self.store.read(&name).map_err(store_failed)?;
                let stored = stored.ok_or(StoreRejection::Missing { name })?;
                Ok(StoreReply::Document(stored.layout))
            }
            StoreRequest::ImportLayout { name, document } => {
                stored::decode_layout(&document).map_err(|error| StoreRejection::NotImported {
                    reason: error.to_string(),
                })?;
                let wanted: String = name.trim().chars().take(LONGEST_NAME).collect();
                if wanted.is_empty() {
                    return Err(StoreRejection::Unnamed);
                }
                let name = self.store.free_name(&wanted);
                self.store.create(&name, &document).map_err(store_failed)?;
                Ok(StoreReply::Named(name))
            }
        }
    }

    fn require_edit_mode(&self) -> Result<(), StoreRejection> {
        match self.session.mode() {
            SessionMode::Edit => Ok(()),
            _ => Err(StoreRejection::NotInEditMode),
        }
    }

    fn require_layout(&self, name: &str) -> Result<(), StoreRejection> {
        if self.store.has(name) {
            Ok(())
        } else {
            Err(StoreRejection::Missing {
                name: name.to_string(),
            })
        }
    }

    /// `name` as a new layout may be called, or why it may not.
    fn new_name(&self, name: &str) -> Result<String, StoreRejection> {
        let name = name.trim();
        if name.is_empty() {
            Err(StoreRejection::Unnamed)
        } else if name.chars().count() > LONGEST_NAME {
            Err(StoreRejection::NameTooLong)
        } else if self.store.has(name) {
            Err(StoreRejection::Taken {
                name: name.to_string(),
            })
        } else {
            Ok(name.to_string())
        }
    }

    fn session_on_layout(&self, name: &str) -> Result<Session, StoreRejection> {
        session_on_layout(&self.store, &self.record, self.has_transport, name)
    }

    /// Puts a session on another layout in place of the one held. The hubs
    /// of the layout that was open are disconnected.
    fn replace_session(
        &mut self,
        now: Time,
        name: String,
        session: Session,
        outcome: &mut StoreOutcome,
    ) -> Result<(), StoreRejection> {
        let hardware = self.session.hardware();
        let connected: Vec<_> = hardware
            .hubs()
            .filter(|hub| {
                hardware
                    .hub_status(*hub)
                    .is_some_and(|status| status.state != HubState::Disconnected)
            })
            .collect();
        for hub in connected {
            let disconnect = SessionInput::HubCommand(HubCommand::Disconnect { hub });
            let disconnected = self.session.handle_input(now, disconnect);
            outcome
                .transport_requests
                .extend(disconnected.transport_requests);
        }
        self.session = session;
        self.name = name;
        self.store.set_last_open(&self.name).map_err(store_failed)?;
        outcome.opened = Some(self.opened());
        Ok(())
    }
}

fn store_failed(error: io::Error) -> StoreRejection {
    StoreRejection::StoreFailed {
        reason: error.to_string(),
    }
}

/// A session on a layout of the store, in edit mode. Persistent state that
/// cannot be read is left out, as the cache it is.
fn session_on_layout(
    store: &LayoutStore,
    record: &DownloadRecord,
    has_transport: bool,
    name: &str,
) -> Result<Session, StoreRejection> {
    let name = name.to_string();
    let stored = store.read(&name).map_err(store_failed)?;
    let Some(stored) = stored else {
        return Err(StoreRejection::Missing { name });
    };
    let layout = match stored::decode_layout(&stored.layout) {
        Ok(layout) => layout,
        Err(error) => {
            let reason = error.to_string();
            return Err(StoreRejection::NotOpened { name, reason });
        }
    };
    let state = stored
        .state
        .and_then(|state| stored::decode_state(&state).ok())
        .unwrap_or_default();
    let session = if stored.has_unsaved_changes {
        Session::new_with_unsaved_layout(layout, state)
    } else {
        Session::new(layout, state)
    };
    Ok(if has_transport {
        session.with_transport(record.hub_names().clone())
    } else {
        session
    })
}

/// Opens the layout that was open last, else any the store has, else a new
/// one. A layout that cannot be read is left in the store as it is.
fn open_any_layout(
    store: &LayoutStore,
    record: &DownloadRecord,
    has_transport: bool,
) -> io::Result<(String, Session)> {
    let candidates = store.last_open()?.into_iter().chain(store.names()?);
    for name in candidates {
        match session_on_layout(store, record, has_transport, &name) {
            Ok(session) => {
                store.set_last_open(&name)?;
                return Ok((name, session));
            }
            Err(StoreRejection::Missing { .. }) => {}
            Err(rejection) => log::error!("the layout {name:?} was not opened: {rejection:?}"),
        }
    }
    let name = store.free_name(FIRST_LAYOUT_NAME);
    store.create(&name, &stored::encode_layout(&Layout::default()))?;
    store.set_last_open(&name)?;
    let session = session_on_layout(store, record, has_transport, &name)
        .map_err(|rejection| io::Error::other(format!("{rejection:?}")))?;
    Ok((name, session))
}
