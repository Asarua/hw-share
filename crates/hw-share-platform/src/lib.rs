//! Routes IPC commands to the shared session or an explicitly registered native capability.
//! No dependency on Tauri, ArkTS, the LAN protocol, or any particular window toolkit.
pub mod files;
pub mod inbox;
mod preferences;

use hw_share_contracts::*;
use hw_share_core::{Core, Observer};
use inbox::Inbox;
use ipc::{ErrorCode, IpcError};
use preferences::Settings;
use std::{
    fs::File,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

const UNSUPPORTED: &str = "当前环境不支持此操作。";

pub trait View: Send + Sync {
    fn publish(&self, snapshot: Snapshot);
    fn alert(&self, message: &str, error: bool);
}

pub trait FolderAccess: Send + Sync {
    fn choose(&self) -> Res<Option<String>>;
    fn open(&self, path: &str) -> Res<()>;
}

pub type Picker = Box<dyn Fn() -> Res<Vec<FileGrant>> + Send + Sync>;
pub type Exporter = Box<dyn Fn(&str, File) -> Res<bool> + Send + Sync>;
pub type Autostart = Box<dyn Fn(Option<bool>) -> Res<bool> + Send + Sync>;
pub type Tray = Box<dyn Fn(bool) -> Res<()> + Send + Sync>;

/// Unregistered commands fail before any native operation or state mutation.
/// Native pickers use Core::begin_import before reading the selection.
#[derive(Default)]
pub struct Capabilities {
    pub autostart: Option<Autostart>,
    pub drag_drop: bool,
    pub window_controls: bool,
    pub pick: Option<Picker>,
    pub folders: Option<Box<dyn FolderAccess>>,
    pub tray: Option<Tray>,
    pub reveal: Option<Box<dyn Fn() + Send + Sync>>,
    pub inbox: Option<Arc<Inbox>>,
    pub export: Option<Exporter>,
}

pub struct Environment {
    pub platform: Platform,
    pub config: PathBuf,
    pub default_dir: PathBuf,
    pub product: String,
}

struct Host {
    view: Box<dyn View>,
    capabilities: Capabilities,
    config: PathBuf,
    platform: Platform,
    tray: AtomicBool,
}

impl Host {
    fn snapshot(&self, mut state: State) -> Snapshot {
        // The transport keeps the actual destination. Never share private inbox paths with a webview.
        if self.capabilities.folders.is_none() {
            state.prefs.save_dir.clear();
        }
        Snapshot {
            actions: state.actions(),
            state,
            platform: self.platform,
            mobile: self.platform.is_mobile(),
            capabilities: UiCapabilities {
                autostart: self.capabilities.autostart.is_some(),
                inbox: self.capabilities.inbox.is_some(),
                folders: self.capabilities.folders.is_some(),
                drag_drop: self.capabilities.drag_drop,
                window_controls: self.capabilities.window_controls,
            },
            tray_supported: self.capabilities.tray.is_some(),
            tray: self.tray.load(Ordering::Acquire),
        }
    }

    fn persist(&self, prefs: &Preferences, tray: bool) -> Res<()> {
        preferences::persist(
            &self.config,
            &Settings {
                prefs: prefs.clone(),
                tray,
            },
        )
        .map_err(|_| "无法保存偏好设置，请检查应用目录权限。".into())
    }

    fn set_tray(&self, prefs: &Preferences, enabled: bool) -> Res<()> {
        let set = self.capabilities.tray.as_ref().ok_or(UNSUPPORTED)?;
        let old = self.tray.load(Ordering::Acquire);
        if enabled == old {
            return Ok(());
        }
        set(enabled)?;
        if let Err(error) = self.persist(prefs, enabled) {
            let _ = set(old);
            return Err(error);
        }
        self.tray.store(enabled, Ordering::Release);
        Ok(())
    }
}

impl Observer for Host {
    fn publish(&self, state: State) {
        self.view.publish(self.snapshot(state));
    }
    fn alert(&self, message: &str, error: bool) {
        self.view.alert(message, error);
    }
    fn incoming_offer(&self) {
        if let Some(reveal) = &self.capabilities.reveal {
            reveal();
        }
    }
    fn save(&self, prefs: &Preferences) -> Res<()> {
        self.persist(prefs, self.tray.load(Ordering::Acquire))
    }
}

pub struct Session {
    pub core: Core,
    host: Arc<Host>,
}

impl Session {
    pub fn new(
        env: Environment,
        view: Box<dyn View>,
        capabilities: Capabilities,
        engine: Box<dyn Transport>,
    ) -> Self {
        let settings = preferences::load(
            &env.config,
            env.default_dir,
            capabilities.tray.is_some(),
            &env.product,
            env.platform.is_mobile(),
        );
        let host = Arc::new(Host {
            view,
            capabilities,
            config: env.config,
            platform: env.platform,
            tray: AtomicBool::new(settings.tray),
        });
        Self {
            core: Core::new(host.clone(), engine, settings.prefs),
            host,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.host.snapshot(self.core.snapshot())
    }

    pub fn autostart(&self, enabled: Option<bool>) -> Result<bool, IpcError> {
        let service = self
            .host
            .capabilities
            .autostart
            .as_ref()
            .ok_or_else(|| IpcError::new(ErrorCode::Unsupported, UNSUPPORTED))?;
        Ok(service(enabled)?)
    }

    pub fn drag_drop_enabled(&self) -> bool {
        self.host.capabilities.drag_drop
    }

    pub fn list_inbox(&self) -> Result<Vec<InboxItem>, IpcError> {
        let inbox = self
            .host
            .capabilities
            .inbox
            .as_ref()
            .ok_or_else(|| IpcError::new(ErrorCode::Unsupported, UNSUPPORTED))?;
        Ok(inbox.list()?)
    }

    pub fn prepare_export(&self, id: &str) -> Res<inbox::ExportGrant> {
        self.host
            .capabilities
            .inbox
            .as_ref()
            .ok_or(UNSUPPORTED)?
            .resolve(id)
    }

    /// Both synchronous dialogs and async host pickers consume one checked
    /// source. Cancellation is successful but does not emit a saved notice.
    pub fn export(
        &self,
        grant: inbox::ExportGrant,
        write: impl FnOnce(&str, File) -> Res<bool>,
    ) -> Res<()> {
        let inbox = self.host.capabilities.inbox.as_ref().ok_or(UNSUPPORTED)?;
        let (name, source) = inbox.consume(grant)?;
        if write(&name, source)? {
            self.host.alert("文件已另存。", false);
        }
        Ok(())
    }

    pub fn request(&self, action: Action) -> Res<Snapshot> {
        let services = &self.host.capabilities;
        match action {
            Action::Snapshot {} => (),
            Action::SetSharing { enabled } => self.core.set_sharing(enabled)?,
            Action::SaveName { name } => self.core.rename(&name)?,
            Action::Remove { id } => self.core.remove(&id),
            Action::ClearFiles {} => self.core.clear_files(),
            Action::ClearHistory {} => self.core.clear_history(),
            Action::Peers {} => self.core.refresh(false)?,
            Action::Scan {} => self.core.refresh(true)?,
            Action::Send {
                send_id,
                peer_id,
                file_ids,
            } => self.core.send(send_id, peer_id, file_ids)?,
            Action::Cancel { send_id } => self.core.cancel(send_id)?,
            Action::Answer { offer_id, accept } => self.core.answer(&offer_id, accept)?,
            Action::Pick {} => {
                let pick = services.pick.as_ref().ok_or(UNSUPPORTED)?;
                let import = self.core.begin_import()?;
                import.add_files(pick()?)?;
            }
            Action::SetTray { enabled } => {
                if services.tray.is_none() {
                    return Err(UNSUPPORTED.into());
                }
                self.core
                    .edit_local(|prefs| self.host.set_tray(prefs, enabled))?;
            }
            Action::ChooseFolder {} => {
                let folders = services.folders.as_ref().ok_or(UNSUPPORTED)?;
                self.core.change_destination(|| folders.choose())?;
            }
            Action::OpenFolder {} => {
                let folders = services.folders.as_ref().ok_or(UNSUPPORTED)?;
                folders.open(&self.core.snapshot().prefs.save_dir)?;
            }
            Action::Export { id } => {
                let export = services.export.as_ref().ok_or(UNSUPPORTED)?;
                self.export(self.prepare_export(&id)?, export)?;
            }
        }
        Ok(self.snapshot())
    }
}

#[cfg(test)]
mod tests;
