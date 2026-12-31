//! Types shared by the protocol, session policy and native application hosts.
//! Only the IPC surface derives JSON Schema, and only when generating bindings.
pub mod ipc;
mod rules;
pub use rules::*;

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub type Res<T> = Result<T, String>;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub name: String,
    pub save_dir: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PeerKind {
    Phone,
    Tablet,
    Computer,
    Unknown,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Recv,
    Send,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub kind: PeerKind,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub offer_id: String,
    pub name: String,
    pub host: String,
    pub count: u64,
    pub bytes: u64,
    pub expires_at: u64,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub direction: Direction,
    pub name: String,
    pub file: String,
    pub bytes: u64,
    pub total: u64,
    // Only finite speeds are valid in our JSON transport.
    #[cfg_attr(feature = "typescript", specta(type = specta_typescript::Number))]
    pub speed: f64,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize)]
pub struct RecordItem {
    pub id: String,
    pub direction: Direction,
    pub name: String,
    pub count: u64,
    pub bytes: u64,
    #[cfg_attr(feature = "schema", schemars(range(max = 8.64e15)))]
    pub at: u64,
    pub ok: bool,
    pub error: Option<String>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize)]
pub struct InboxItem {
    pub id: String,
    pub name: String,
    pub size: u64,
}

// The webview can reference native grants but cannot invent a path or content URI.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Serialize)]
pub struct FileGrant {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(skip)]
    pub resource: String,
    #[serde(skip)]
    open: std::sync::Arc<OpenFile>,
}

// The host binds the reader and its lifetime to the grant. A transport must
// never reopen an unverified path in place of the authorized reader.
type OpenFile = dyn Fn(&str, u64) -> std::io::Result<Box<dyn std::io::Read>> + Send + Sync;

impl FileGrant {
    pub fn new(
        id: String,
        name: String,
        size: u64,
        resource: String,
        open: impl Fn(&str, u64) -> std::io::Result<Box<dyn std::io::Read>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            id,
            name,
            size,
            resource,
            open: std::sync::Arc::new(open),
        }
    }

    pub fn open(&self) -> std::io::Result<Box<dyn std::io::Read>> {
        (self.open)(&self.resource, self.size)
    }
}

impl std::fmt::Debug for FileGrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileGrant")
            .field("id", &self.id)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    #[serde(flatten)]
    pub prefs: Preferences,
    pub available: bool,
    pub running: bool,
    pub busy: bool,
    /// Native selections still being read. Sharing may change independently.
    pub pending_imports: u32,
    pub sending: bool,
    /// Identifies the current send, or the next one while idle. Retired at completion.
    pub send_id: u64,
    pub peers: Vec<Peer>,
    pub files: Vec<FileGrant>,
    pub offer: Option<Offer>,
    pub send_progress: Option<Progress>,
    pub receive_progress: Option<Progress>,
    pub history: Vec<RecordItem>,
    pub revision: u64,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Windows,
    Macos,
    Linux,
    Android,
    Ios,
    OpenHarmony,
    Web,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiCapabilities {
    pub autostart: bool,
    pub inbox: bool,
    pub folders: bool,
    pub drag_drop: bool,
    pub window_controls: bool,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(flatten)]
    pub state: State,
    pub actions: ActionAvailability,
    pub platform: Platform,
    pub mobile: bool,
    pub capabilities: UiCapabilities,
    pub tray_supported: bool,
    pub tray: bool,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    // Empty struct variants make Serde reject extra fields on argument-free actions.
    Snapshot {},
    // A late or repeated stop must never enable the listener.
    SetSharing {
        enabled: bool,
    },
    Scan {},
    Peers {},
    Pick {},
    ClearFiles {},
    #[serde(rename_all = "camelCase")]
    Cancel {
        send_id: u64,
    },
    ChooseFolder {},
    OpenFolder {},
    Export {
        id: String,
    },
    ClearHistory {},
    Remove {
        id: String,
    },
    #[serde(rename_all = "camelCase")]
    Send {
        send_id: u64,
        peer_id: String,
        file_ids: Vec<String>,
    },
    #[serde(rename_all = "camelCase")]
    Answer {
        offer_id: String,
        accept: bool,
    },
    SetTray {
        enabled: bool,
    },
    SaveName {
        name: String,
    },
}

#[derive(Debug)]
pub enum TransferEvent {
    Offer(Offer),
    OfferClosed {
        offer_id: String,
    },
    Progress(Progress),
    Received {
        name: String,
        count: u64,
        bytes: u64,
    },
    ReceiveFailed {
        name: String,
        /// Files already committed on disk, excluding any unfinished file.
        count: u64,
        bytes: u64,
        error: String,
    },
    /// An old endpoint settled after shutdown. Update history only.
    SavedAfterStop {
        name: String,
        count: u64,
        bytes: u64,
        error: Option<String>,
    },
    Disconnected,
}

#[derive(Debug)]
pub struct Sent {
    pub count: u64,
    pub bytes: u64,
}

// These ports keep session policy independent of the window toolkit, OS and wire protocol.
pub trait Transport: Send + Sync {
    fn available(&self) -> bool;
    fn start(&self, prefs: &Preferences) -> Res<()>;
    fn stop(&self) -> Res<()>;
    fn peers(&self) -> Res<Vec<Peer>>;
    fn scan(&self) -> Res<()>;
    fn send(&self, send_id: u64, peer: &Peer, files: &[FileGrant]) -> Res<Sent>;
    /// May arrive after the core has authorized a send but before the transport starts it.
    fn cancel(&self, send_id: u64) -> Res<()>;
    fn answer(&self, id: &str, accept: bool) -> Res<()>;
}

#[cfg(test)]
mod tests;
