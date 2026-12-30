use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub type Res<T> = Result<T, String>;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub name: String,
    pub save_dir: String,
    pub tray: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub offer_id: String,
    pub name: String,
    pub host: String,
    pub count: u64,
    pub bytes: u64,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Progress {
    pub direction: String,
    pub name: String,
    pub file: String,
    pub bytes: u64,
    pub total: u64,
    pub speed: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Record {
    pub id: String,
    pub direction: String,
    pub name: String,
    pub count: u64,
    pub bytes: u64,
    pub at: u64,
    pub ok: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct InboxItem {
    pub id: String,
    pub name: String,
    pub size: u64,
}

// The webview can reference native grants but cannot invent a path or content URI.
#[derive(Clone, Debug, Serialize)]
pub struct FileGrant {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(skip)]
    pub resource: String,
    // Snapshot clones retain a private picker import until the last transfer releases it.
    #[serde(skip)]
    pub _lease: Option<std::sync::Arc<tempfile::TempPath>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(flatten)]
    pub prefs: Preferences,
    pub platform: String,
    pub mobile: bool,
    pub available: bool,
    pub tray_supported: bool,
    pub running: bool,
    pub busy: bool,
    pub sending: bool,
    pub peers: Vec<Peer>,
    pub files: Vec<FileGrant>,
    pub offer: Option<Offer>,
    pub progress: Option<Progress>,
    pub history: Vec<Record>,
    pub revision: u64,
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    Snapshot,
    Toggle,
    Scan,
    Peers,
    Pick,
    ClearFiles,
    Cancel,
    ChooseFolder,
    OpenFolder,
    Export {
        id: String,
    },
    ClearHistory,
    Remove {
        id: String,
    },
    Send {
        peer_id: String,
        file_ids: Vec<String>,
    },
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

#[derive(Debug, Deserialize)]
#[serde(
    tag = "event",
    content = "data",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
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
        error: String,
    },
    Disconnected,
}

#[derive(Debug, Deserialize)]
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
    fn send(&self, peer: &Peer, files: &[FileGrant]) -> Res<Sent>;
    fn cancel(&self) -> Res<()>;
    fn answer(&self, id: &str, accept: bool) -> Res<()>;
}

pub trait Host: Send + Sync {
    fn publish(&self, state: Snapshot);
    fn alert(&self, message: &str, error: bool);
    fn reveal(&self);
    fn pick(&self) -> Res<Vec<FileGrant>>;
    fn folder(&self) -> Res<Option<String>>;
    fn open(&self, folder: &str) -> Res<()>;
    fn list_inbox(&self) -> Res<Vec<InboxItem>> {
        Err("请打开接收文件夹查看文件。".into())
    }
    fn export(&self, _id: &str) -> Res<bool> {
        Err("请打开接收文件夹查看文件。".into())
    }
    fn save(&self, prefs: &Preferences, old: &Preferences) -> Res<()>;
}
