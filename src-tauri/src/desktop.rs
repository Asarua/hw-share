#[cfg(windows)]
pub mod launch;
pub mod login;

use crate::platform::{notify, reveal};
use hw_share_contracts::{check_file_count, ipc::Change, Action, FileGrant, Res, State};
use hw_share_platform::{files::grant_file, Session};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, DragDropEvent, Manager, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
static NEXT: AtomicU64 = AtomicU64::new(1);

fn grant(path: PathBuf) -> Res<FileGrant> {
    grant_file(&path, NEXT.fetch_add(1, Ordering::Relaxed))
}

fn grants(paths: Vec<PathBuf>) -> Res<Vec<FileGrant>> {
    check_file_count(paths.len())?;
    paths.into_iter().map(grant).collect()
}

pub fn pick(app: &AppHandle) -> Res<Vec<FileGrant>> {
    let files = app
        .dialog()
        .file()
        .set_title("选择要发送的文件")
        .blocking_pick_files()
        .unwrap_or_default();
    let paths = files
        .into_iter()
        .map(|file| file.into_path())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "所选文件无法访问。")?;
    grants(paths)
}

pub fn folder(app: &AppHandle) -> Res<Option<String>> {
    app.dialog()
        .file()
        .set_title("选择接收目录")
        .blocking_pick_folder()
        .map(|file| {
            let path = file.into_path().map_err(|_| "所选目录无法访问。")?;
            if !path.is_dir() || !path.is_absolute() {
                return Err("请选择有效的接收目录。".into());
            }
            Ok(path.to_str().ok_or("目录名无法读取。")?.to_owned())
        })
        .transpose()
}

pub fn open(app: &AppHandle, folder: &str) -> Res<()> {
    let path = PathBuf::from(folder);
    if !path.is_absolute() {
        return Err("接收目录无效。".into());
    }
    std::fs::create_dir_all(&path).map_err(|_| "无法创建接收目录。")?;
    app.opener()
        .open_path(folder, None::<&str>)
        .map_err(|_| "无法打开接收目录。".into())
}

fn dispatch(app: &AppHandle, action: Action) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = app.state::<Arc<Session>>().request(action) {
            reveal(&app);
            notify(&app, Change::Error(e.into()));
        }
    });
}

const START_SHARING: &str = "start-sharing";
const STOP_SHARING: &str = "stop-sharing";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MenuState {
    running: bool,
    locked: bool,
    importing: bool,
}

#[derive(Default)]
struct MenuUpdates {
    revision: u64,
    latest: Option<MenuState>,
    queued: bool,
}

impl MenuUpdates {
    fn queue(&mut self, revision: u64, next: MenuState) -> bool {
        if revision < self.revision {
            return false;
        }
        // Even a progress-only update supersedes older snapshots.
        self.revision = revision;
        if self.latest == Some(next) {
            return false;
        }
        self.latest = Some(next);
        !std::mem::replace(&mut self.queued, true)
    }

    fn take(&mut self) -> Option<MenuState> {
        self.queued = false;
        self.latest
    }
}

struct TrayMenu {
    updates: Mutex<MenuUpdates>,
    menu: Menu<tauri::Wry>,
    start: MenuItem<tauri::Wry>,
    stop: MenuItem<tauri::Wry>,
    pick: MenuItem<tauri::Wry>,
    disable: MenuItem<tauri::Wry>,
}

impl TrayMenu {
    fn apply(&self, state: MenuState) -> tauri::Result<()> {
        let (target, old) = if state.running {
            (&self.stop, &self.start)
        } else {
            (&self.start, &self.stop)
        };
        self.pick.set_enabled(!state.locked && !state.importing)?;
        for item in [target, &self.disable] {
            item.set_enabled(!state.locked)?;
        }
        // Tauri queues menu events by ID. Preserve the action the user saw even
        // if the service changes before that event reaches our callback.
        if self.menu.get(target.id()).is_none() {
            self.menu.insert(target, 4)?; // Immediately after the first separator.
            if let Err(error) = self.menu.remove(old) {
                let _ = self.menu.remove(target);
                return Err(error);
            }
        }
        Ok(())
    }
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let product = &app.package_info().name;
    let show = item("show", &format!("打开 {product}"))?;
    let pick = item("pick", "选择文件发送…")?;
    let folder = item("folder", "打开接收文件夹")?;
    let start = item(START_SHARING, "开启局域网分享")?;
    let stop = item(STOP_SHARING, "停止局域网分享")?;
    let disable = item("disable", "关闭托盘并显示窗口")?;
    let exit = item("exit", "退出并停止分享")?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[&show, &pick, &folder, &sep, &start, &disable, &sep2, &exit],
    )?;
    let mut builder = TrayIconBuilder::with_id("share")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(product)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => reveal(app),
            "pick" => {
                reveal(app);
                dispatch(app, Action::Pick {});
            }
            "folder" => dispatch(app, Action::OpenFolder {}),
            START_SHARING => dispatch(app, Action::SetSharing { enabled: true }),
            STOP_SHARING => dispatch(app, Action::SetSharing { enabled: false }),
            "disable" => {
                reveal(app);
                dispatch(app, Action::SetTray { enabled: false });
            }
            "exit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if matches!(
                e,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                reveal(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(TrayMenu {
        updates: Mutex::default(),
        menu,
        start,
        stop,
        pick,
        disable,
    });
    Ok(())
}

pub fn set_tray(app: &AppHandle, enabled: bool) -> Res<()> {
    if !enabled {
        reveal(app);
    }
    app.tray_by_id("share")
        .ok_or("系统托盘不可用。")?
        .set_visible(enabled)
        .map_err(|_| "系统托盘操作失败。".into())
}

pub fn update_menu(app: &AppHandle, s: &State) {
    let Some(menu) = app.try_state::<TrayMenu>() else {
        return;
    };
    let next = MenuState {
        running: s.running,
        locked: s.actions().locked,
        importing: s.pending_imports > 0,
    };
    if !menu.updates.lock().unwrap().queue(s.revision, next) {
        return;
    }
    // The main thread may be joining the LAN listener during shutdown. Menu
    // setters wait for that thread, so never call them on the publishing thread.
    let handle = app.clone();
    let queued = app.run_on_main_thread(move || {
        let menu = handle.state::<TrayMenu>();
        let Some(state) = menu.updates.lock().unwrap().take() else {
            return;
        };
        if menu.apply(state).is_err() {
            let mut updates = menu.updates.lock().unwrap();
            if !updates.queued {
                updates.latest = None;
            }
        }
    });
    if queued.is_err() {
        let mut updates = menu.updates.lock().unwrap();
        updates.queued = false;
        updates.latest = None;
    }
}

pub fn window_event(window: &tauri::Window, event: &WindowEvent) {
    let app = window.app_handle();
    let Some(session) = app.try_state::<Arc<Session>>() else {
        return;
    };
    let dragging = |on| notify(app, Change::Drag(on));
    match event {
        WindowEvent::DragDrop(_) if !session.drag_drop_enabled() => (),
        WindowEvent::CloseRequested { api, .. } if session.snapshot().tray => {
            if window.hide().is_ok() {
                crate::platform::dismiss_pending(app);
                api.prevent_close();
            }
        }
        WindowEvent::Resized(_)
            if window.is_minimized().unwrap_or(false) && session.snapshot().tray =>
        {
            crate::platform::dismiss_pending(app);
            let _ = window.hide();
        }
        WindowEvent::DragDrop(DragDropEvent::Enter { .. }) => dragging(true),
        WindowEvent::DragDrop(DragDropEvent::Leave) => dragging(false),
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
            dragging(false);
            let paths = paths.clone();
            let session = session.inner().clone();
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let result = session
                    .core
                    .begin_import()
                    .and_then(|import| import.add_files(grants(paths)?));
                if let Err(e) = result {
                    notify(&app, Change::Error(e.into()));
                }
            });
        }
        _ => (),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_coalesces_changes_and_ignores_progress_and_stale_updates() {
        let mut updates = MenuUpdates::default();
        let off = MenuState {
            running: false,
            locked: false,
            importing: false,
        };
        let on = MenuState {
            running: true,
            locked: false,
            importing: false,
        };
        assert!(updates.queue(0, off));
        assert!(!updates.queue(1, on));
        assert_eq!(updates.take(), Some(on));
        assert!(!updates.queue(5, on));
        assert!(!updates.queue(4, off));
        assert!(updates.queue(6, MenuState { locked: true, ..on }));
        assert!(!updates.queue(7, off));
        assert_eq!(updates.take(), Some(off));
        let importing = MenuState {
            importing: true,
            ..off
        };
        assert!(updates.queue(8, importing));
        assert_eq!(updates.take(), Some(importing));
        assert!(updates.queue(9, off));
    }

    #[test]
    fn grants_reject_directories_and_do_not_expose_paths() {
        let dir = tempfile::tempdir().unwrap();
        assert!(grants(vec![dir.path().to_owned()]).is_err());
        let file = dir.path().join("chosen.txt");
        std::fs::write(&file, b"test").unwrap();
        let files = grants(vec![file]).unwrap();
        assert_eq!(files[0].size, 4);
        let public = serde_json::to_string(&files).unwrap();
        assert!(public.contains("chosen.txt"));
        assert!(!public.contains("resource"));
        assert!(!public.contains(dir.path().file_name().unwrap().to_str().unwrap()));
    }
}
