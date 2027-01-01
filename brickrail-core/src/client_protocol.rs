//! What a client and the host that owns the layout say to each other over
//! their socket: session inputs and layout store requests one way, replies,
//! session updates and opened layouts the other. See "Deployments" and "The
//! layout store" in `docs/design/architecture.md`.

use serde::{Deserialize, Serialize};

use crate::session::{
    SessionInput, SessionRejection, SessionReply, SessionSnapshot, SessionUpdate,
};

/// A layout a host opened: its name in the layout store and where it stands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Opened {
    pub name: String,
    pub snapshot: SessionSnapshot,
}

/// The layouts in a host's store and which of them is open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Listing {
    pub names: Vec<String>,
    pub open: String,
}

/// Something a client asks of the layout store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StoreRequest {
    /// The layouts in the store and which of them is open.
    Layouts,
    /// Open another layout, in edit mode only.
    Open {
        name: String,
    },
    /// Add an empty layout.
    Create {
        name: String,
    },
    Rename {
        name: String,
        to: String,
    },
    /// Remove a layout for good. Removing the open one, in edit mode only,
    /// opens another.
    Remove {
        name: String,
    },
    /// Make the open layout as it stands its saved copy.
    Save,
    /// Discard the unsaved changes of the open layout and open its saved
    /// copy, in edit mode only.
    Revert,
    /// A layout in its stored form, as it stands, saved or not.
    ExportLayout {
        name: String,
    },
    /// Add a layout from its stored form, under `name` or a name near it if
    /// that is taken.
    ImportLayout {
        name: String,
        document: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StoreReply {
    Done,
    Listing(Listing),
    /// The name a created or imported layout got.
    Named(String),
    /// A layout in its stored form.
    Document(String),
}

/// Why a store request was not carried out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum StoreRejection {
    NotInEditMode,
    Missing {
        name: String,
    },
    Unnamed,
    NameTooLong,
    Taken {
        name: String,
    },
    /// The layout cannot be read; `reason` is the decoder's own message.
    NotOpened {
        name: String,
        reason: String,
    },
    /// The document is no layout; `reason` is the decoder's own message.
    NotImported {
        reason: String,
    },
    /// The store could not be read or written; `reason` is the system's
    /// own message.
    StoreFailed {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum ClientRequest {
    Session(SessionInput),
    Store(StoreRequest),
}

/// Client → host. The host answers with a reply of the same `id`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ClientMessage {
    pub id: u32,
    pub request: ClientRequest,
}

/// Host → client. A client is sent `Opened` first, when it connects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum HostMessage {
    /// The host opened a layout, another or the same one anew: everything
    /// the client held is void and starts again from this.
    Opened(Box<Opened>),
    /// The open layout has this name now; nothing else about it changed.
    Renamed(String),
    /// Everything that changes the layout, control state or hardware
    /// state, in order, whoever caused it.
    Updates(Vec<SessionUpdate>),
    SessionReply {
        id: u32,
        reply: Result<SessionReply, SessionRejection>,
    },
    StoreReply {
        id: u32,
        reply: Result<StoreReply, StoreRejection>,
    },
}
