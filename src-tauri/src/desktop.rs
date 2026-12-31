pub mod login;

use crate::{
    core::Core,
    model::*,
    platform::{notify, reveal, APP_EVENT},
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, DragDropEvent, Emitter, Manager, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
static NEXT: AtomicU64 = AtomicU64::new(1);

fn grants(paths: Vec<PathBuf>) -> Res<Vec<FileGrant>> {
    paths
        .into_iter()
        .map(|path| {
            let meta = path.symlink_metadata().map_err(|_| "所选文件无法读取。")?;
            if !meta.is_file() || !path.is_absolute() {
                return Err("请选择普通文件，目录和链接不支持发送。".into());
            }
            let name = path
                .file_name()
                .and_then(|f| f.to_str())
                .ok_or("文件名无法读取。")?
                .to_owned();
            Ok(FileGrant {
                id: NEXT.fetch_add(1, Ordering::Relaxed).to_string(),
                name,
                size: meta.len(),
                _lease: None,
                resource: path.to_str().ok_or("请选用有效的文件名。")?.into(),
            })
        })
        .collect()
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
        if let Err(e) = app.state::<Arc<Core>>().request(action) {
            reveal(&app);
            notify(&app, "error", &e);
        }
    });
}

struct TrayMenu {
    toggle: MenuItem<tauri::Wry>,
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let product = &app.package_info().name;
    let show = item("show", &format!("打开 {product}"))?;
    let pick = item("pick", "选择文件发送…")?;
    let folder = item("folder", "打开接收文件夹")?;
    let toggle = item("toggle", "开启局域网分享")?;
    let disable = item("disable", "关闭托盘并显示窗口")?;
    let exit = item("exit", "退出并停止分享")?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[&show, &pick, &folder, &sep, &toggle, &disable, &sep2, &exit],
    )?;
    let mut builder = TrayIconBuilder::with_id("share")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(product)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => reveal(app),
            "pick" => {
                reveal(app);
                dispatch(app, Action::Pick);
            }
            "folder" => dispatch(app, Action::OpenFolder),
            "toggle" => dispatch(app, Action::Toggle),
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
    app.manage(TrayMenu { toggle });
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

pub fn update_menu(app: &AppHandle, s: &Snapshot) {
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.toggle.set_enabled(s.available && !s.busy);
        let _ = menu.toggle.set_text(if s.running {
            "停止局域网分享"
        } else {
            "开启局域网分享"
        });
    }
}

pub fn window_event(window: &tauri::Window, event: &WindowEvent) {
    let app = window.app_handle();
    let Some(core) = app.try_state::<Arc<Core>>() else {
        return;
    };
    let dragging = |on: bool| {
        let _ = app.emit_to(
            "main",
            APP_EVENT,
            serde_json::json!({"type":"drag","data":on}),
        );
    };
    match event {
        WindowEvent::CloseRequested { api, .. } if core.snapshot().prefs.tray => {
            if window.hide().is_ok() {
                crate::platform::dismiss_pending(app);
                api.prevent_close();
            }
        }
        WindowEvent::Resized(_)
            if window.is_minimized().unwrap_or(false) && core.snapshot().prefs.tray =>
        {
            crate::platform::dismiss_pending(app);
            let _ = window.hide();
        }
        WindowEvent::DragDrop(DragDropEvent::Enter { .. }) => dragging(true),
        WindowEvent::DragDrop(DragDropEvent::Leave) => dragging(false),
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
            dragging(false);
            let paths = paths.clone();
            let core = core.inner().clone();
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Err(e) = grants(paths).and_then(|items| core.add_files(items)) {
                    notify(&app, "error", &e);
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
