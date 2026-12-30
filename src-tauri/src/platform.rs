use crate::model::*;
use serde_json::json;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Emitter, Manager};

#[cfg(desktop)]
use crate::desktop as adapter;
#[cfg(mobile)]
use crate::mobile as adapter;

pub const APP_EVENT: &str = env!("CARGO_PKG_NAME");

pub struct NativeHost {
    #[cfg(mobile)]
    pub inbox: crate::inbox::Inbox,
    pub app: AppHandle,
    pub config: PathBuf,
}

pub fn notify(app: &AppHandle, kind: &str, message: &str) {
    let _ = app.emit_to("main", APP_EVENT, json!({"type":kind,"data":message}));
}

pub fn reveal(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(desktop)]
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn dismiss_pending(app: &AppHandle) {
    use std::sync::Arc;
    let Some(core) = app.try_state::<Arc<crate::core::Core>>() else {
        return;
    };
    if let Some(offer) = core.snapshot().offer {
        let core = core.inner().clone();
        tauri::async_runtime::spawn_blocking(move || core.dismiss(offer.offer_id));
    }
}

pub fn load(path: &Path, dir: PathBuf, has_tray: bool, product: &str) -> Preferences {
    let mut prefs = fs::read(path)
        .ok()
        .and_then(|v| serde_json::from_slice::<Preferences>(&v).ok())
        .filter(|p| !p.name.trim().is_empty() && Path::new(&p.save_dir).is_absolute())
        .unwrap_or_else(|| Preferences {
            name: format!("{product} {}", if cfg!(mobile) { "手机" } else { "电脑" }),
            save_dir: dir.to_string_lossy().into_owned(),
            tray: has_tray,
        });
    prefs.tray &= has_tray;
    #[cfg(mobile)]
    {
        prefs.save_dir = dir.to_string_lossy().into_owned();
    }
    prefs
}

fn persist(path: &Path, prefs: &Preferences) -> std::io::Result<()> {
    let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(temp.as_file_mut(), prefs)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

impl Host for NativeHost {
    fn publish(&self, state: Snapshot) {
        #[cfg(desktop)]
        crate::desktop::update_menu(&self.app, &state);
        let _ = self
            .app
            .emit_to("main", APP_EVENT, json!({"type":"state","data":state}));
    }

    fn alert(&self, message: &str, error: bool) {
        notify(&self.app, if error { "error" } else { "notice" }, message);
    }

    fn reveal(&self) {
        reveal(&self.app);
    }

    fn save(&self, prefs: &Preferences, old: &Preferences) -> Res<()> {
        let tray_change = prefs.tray != old.tray;
        if tray_change {
            adapter::set_tray(&self.app, prefs.tray)?;
        }
        if persist(&self.config, prefs).is_err() {
            if tray_change {
                let _ = adapter::set_tray(&self.app, old.tray);
            }
            return Err("无法保存偏好设置，请检查应用目录权限。".into());
        }
        Ok(())
    }

    fn pick(&self) -> Res<Vec<FileGrant>> {
        adapter::pick(&self.app)
    }
    fn folder(&self) -> Res<Option<String>> {
        adapter::folder(&self.app)
    }
    fn open(&self, folder: &str) -> Res<()> {
        adapter::open(&self.app, folder)
    }
    #[cfg(mobile)]
    fn list_inbox(&self) -> Res<Vec<InboxItem>> {
        self.inbox.list()
    }
    #[cfg(mobile)]
    fn export(&self, id: &str) -> Res<bool> {
        let (name, file) = self.inbox.resolve(id)?;
        adapter::export(&self.app, &name, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferences_are_local_and_tray_depends_on_capability() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        let fallback = root.path().join("inbox");
        let mut prefs = load(&path, fallback.clone(), true, "HW Share");
        assert!(prefs.tray);
        assert_eq!(prefs.name, "HW Share 电脑");
        prefs.name = "Book".into();
        persist(&path, &prefs).unwrap();
        assert!(!load(&path, fallback.clone(), false, "HW Share").tray);
        prefs.tray = false;
        persist(&path, &prefs).unwrap();
        let next = load(&path, fallback, true, "HW Share");
        assert!(!next.tray);
        assert_eq!(next.name, "Book");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
