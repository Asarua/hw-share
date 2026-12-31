mod core;
#[cfg(desktop)]
mod desktop;
#[cfg(any(mobile, test))]
mod inbox;
mod lan;
#[cfg(mobile)]
mod mobile;
mod model;
mod platform;
#[cfg(test)]
mod tests;

use crate::{core::Core, model::*, platform::NativeHost};
use std::sync::Arc;
use tauri::Manager;

#[tauri::command]
async fn list_inbox(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Core>>,
) -> Res<Vec<InboxItem>> {
    if window.label() != "main" {
        return Err("不支持的窗口。".into());
    }
    let core = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.list_inbox())
        .await
        .map_err(|_| "读取收件箱失败。".to_owned())?
}

#[tauri::command]
async fn request(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<Core>>,
    action: Action,
) -> Res<Snapshot> {
    if window.label() != "main" {
        return Err("不支持的窗口。".into());
    }
    let core = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.request(action))
        .await
        .map_err(|_| "处理任务失败。".to_owned())?
}

#[cfg(desktop)]
struct ShowWhenReady;

#[cfg(desktop)]
fn open_desktop(app: &tauri::AppHandle) {
    // On a cold login the single-instance callback can run while Tauri
    // is still creating the hidden webview. Remember that manual launch.
    if app.try_state::<Arc<Core>>().is_none() {
        app.manage(ShowWhenReady);
    }
    platform::reveal(app);
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let config = app.path().app_config_dir()?.join("preferences.json");
    let data_dir = app.path().app_local_data_dir()?;
    let sink = handle.clone();
    let engine = lan::Lan::new(
        data_dir.clone(),
        cfg!(mobile),
        Arc::new(move |event| {
            if let Some(core) = sink.try_state::<Arc<Core>>() {
                core.event(event);
            }
        }),
    );
    #[cfg(desktop)]
    let (tray, folder) = (
        desktop::install_tray(&handle).is_ok(),
        app.path()
            .download_dir()
            .unwrap_or(data_dir)
            .join(&app.package_info().name),
    );
    #[cfg(mobile)]
    let (tray, folder) = (false, mobile::inbox(app.handle(), data_dir));
    #[cfg(mobile)]
    let inbox = inbox::Inbox::new(folder.clone());
    let prefs = platform::load(&config, folder, tray, &app.package_info().name);
    #[cfg(desktop)]
    if tray && !prefs.tray {
        let _ = desktop::set_tray(&handle, false);
    } else if !tray && desktop::login::from_login(std::env::args_os()) {
        platform::reveal(&handle);
    }
    let host = NativeHost {
        #[cfg(mobile)]
        inbox,
        app: handle.clone(),
        config,
    };
    let core = Arc::new(Core::new(
        Box::new(host),
        Box::new(engine),
        prefs,
        std::env::consts::OS,
        cfg!(mobile),
        tray,
    ));
    #[cfg(desktop)]
    desktop::update_menu(&handle, &core.snapshot());
    app.manage(core);
    #[cfg(desktop)]
    if app.try_state::<ShowWhenReady>().is_some() {
        platform::reveal(&handle);
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder
        .plugin(tauri_plugin_fs::init())
        .invoke_handler(tauri::generate_handler![request, list_inbox])
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Focused(false)) {
                platform::dismiss_pending(window.app_handle());
            }
        });
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !desktop::login::from_login(args) {
                open_desktop(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(desktop::login::FLAG)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            request,
            list_inbox,
            desktop::login::autostart
        ])
        .on_window_event(desktop::window_event);
    let context = tauri::generate_context!();
    #[cfg(desktop)]
    let context = {
        let mut context = context;
        if let Some(main) = context
            .config_mut()
            .app
            .windows
            .iter_mut()
            .find(|w| w.label == "main")
        {
            if cfg!(any(target_os = "windows", target_os = "linux")) {
                main.decorations = false;
            }
            if desktop::login::from_login(std::env::args_os()) {
                main.visible = false;
            }
        }
        context
    };
    builder
        .plugin(tauri_plugin_dialog::init())
        .setup(setup)
        .build(context)
        .expect("HW Share initialization failed")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if matches!(event, tauri::RunEvent::Reopen { .. }) {
                open_desktop(app);
            }
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(core) = app.try_state::<Arc<Core>>() {
                    core.shutdown();
                }
            }
        });
}
