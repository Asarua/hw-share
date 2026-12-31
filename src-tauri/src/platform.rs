#[cfg(desktop)]
use hw_share_contracts::Res;
use hw_share_contracts::{
    ipc::{Change, TAURI_EVENT},
    Platform, Snapshot,
};
use hw_share_platform::{Capabilities, Session, View};
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "windows")]
pub const PLATFORM: Platform = Platform::Windows;
#[cfg(target_os = "macos")]
pub const PLATFORM: Platform = Platform::Macos;
#[cfg(target_os = "linux")]
pub const PLATFORM: Platform = Platform::Linux;
#[cfg(target_os = "android")]
pub const PLATFORM: Platform = Platform::Android;
#[cfg(target_os = "ios")]
pub const PLATFORM: Platform = Platform::Ios;

// Keep the controls advertised to React in sync with native decorations.
#[cfg(desktop)]
pub const WINDOW_CONTROLS: bool = cfg!(any(target_os = "windows", target_os = "linux"));

pub const MAIN_WINDOW: &str = "main";

pub struct NativeView(pub AppHandle);

#[cfg(desktop)]
impl hw_share_platform::FolderAccess for NativeView {
    fn choose(&self) -> Res<Option<String>> {
        crate::desktop::folder(&self.0)
    }
    fn open(&self, path: &str) -> Res<()> {
        crate::desktop::open(&self.0, path)
    }
}

#[cfg(desktop)]
pub fn capabilities(app: &AppHandle, _: &Path, has_tray: bool) -> Capabilities {
    let picker = app.clone();
    let window = app.clone();
    let tray = app.clone();
    let login = app.clone();
    Capabilities {
        autostart: Some(Box::new(move |enabled| {
            crate::desktop::login::autostart(&login, enabled)
        })),
        drag_drop: true,
        window_controls: WINDOW_CONTROLS,
        pick: Some(Box::new(move || crate::desktop::pick(&picker))),
        folders: Some(Box::new(NativeView(app.clone()))),
        reveal: Some(Box::new(move || reveal(&window))),
        tray: if has_tray {
            Some(Box::new(move |enabled| {
                crate::desktop::set_tray(&tray, enabled)
            }))
        } else {
            None
        },
        ..Capabilities::default()
    }
}

#[cfg(mobile)]
pub fn capabilities(app: &AppHandle, folder: &Path, _: bool) -> Capabilities {
    use hw_share_platform::inbox::Inbox;
    let picker = app.clone();
    let exporter = app.clone();
    Capabilities {
        pick: Some(Box::new(move || crate::mobile::pick(&picker))),
        inbox: Some(std::sync::Arc::new(Inbox::new(folder.to_owned()))),
        export: Some(Box::new(move |name, source| {
            crate::mobile::export(&exporter, name, source)
        })),
        ..Capabilities::default()
    }
}

pub fn notify(app: &AppHandle, change: Change) {
    let _ = app.emit_to(MAIN_WINDOW, TAURI_EVENT, change);
}

#[cfg(desktop)]
pub fn reveal(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn dismiss_pending(app: &AppHandle) {
    use std::sync::Arc;
    let Some(session) = app.try_state::<Arc<Session>>() else {
        return;
    };
    if let Some(offer) = session.snapshot().state.offer {
        let session = session.inner().clone();
        tauri::async_runtime::spawn_blocking(move || session.core.dismiss(offer.offer_id));
    }
}

impl View for NativeView {
    fn publish(&self, state: Snapshot) {
        #[cfg(desktop)]
        crate::desktop::update_menu(&self.0, &state.state);
        notify(&self.0, Change::State(Box::new(state)));
    }

    fn alert(&self, message: &str, error: bool) {
        let change = if error {
            Change::Error(message.into())
        } else {
            Change::Notice(message.to_owned())
        };
        notify(&self.0, change);
    }
}

#[cfg(all(test, desktop))]
#[test]
fn main_window_and_native_controls_match_tauri_permissions() {
    use serde_json::{json, Value};
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(config["app"]["windows"][0]["label"], MAIN_WINDOW);
    for raw in [
        include_str!("../capabilities/main.json"),
        include_str!("../capabilities/desktop-drag.json"),
        include_str!("../capabilities/window-buttons.json"),
    ] {
        let policy: Value = serde_json::from_str(raw).unwrap();
        assert_eq!(policy["windows"], json!([MAIN_WINDOW]));
        if policy["identifier"] == "window-buttons" {
            let allowed = policy["platforms"].as_array().unwrap().iter().any(|value| {
                value
                    .as_str()
                    .unwrap()
                    .eq_ignore_ascii_case(std::env::consts::OS)
            });
            assert_eq!(allowed, WINDOW_CONTROLS);
        }
    }
}
