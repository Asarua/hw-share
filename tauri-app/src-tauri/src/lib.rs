#[cfg(desktop)]
mod bridge;
mod core;
#[cfg(desktop)]
mod desktop;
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

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let config = app.path().app_config_dir()?.join("preferences.json");
    let data_dir = app.path().app_local_data_dir()?;
    #[cfg(desktop)]
    let (engine, tray, folder) = {
        let sink = handle.clone();
        let engine = bridge::Bridge::new(
            data_dir.clone(),
            Arc::new(move |event| {
                if let Some(core) = sink.try_state::<Arc<Core>>() {
                    core.event(event);
                }
            }),
        )?;
        let tray = desktop::install_tray(&handle).is_ok();
        let folder = app
            .path()
            .download_dir()
            .unwrap_or(data_dir)
            .join("Fenxiang");
        (engine, tray, folder)
    };
    #[cfg(mobile)]
    let (engine, tray, folder) = (mobile::MobileTransport, false, data_dir.join("Inbox"));
    let prefs = platform::load(&config, folder, tray);
    #[cfg(desktop)]
    if tray && !prefs.tray {
        let _ = desktop::set_tray(&handle, false);
    }
    let host = NativeHost {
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
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.on_window_event(|window, event| {
        if matches!(event, tauri::WindowEvent::Focused(false)) {
            platform::dismiss_pending(window.app_handle());
        }
    });
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            platform::reveal(app)
        }))
        .plugin(tauri_plugin_opener::init())
        .on_window_event(desktop::window_event);
    builder
        .plugin(tauri_plugin_dialog::init())
        .setup(setup)
        .invoke_handler(tauri::generate_handler![request])
        .build(tauri::generate_context!())
        .expect("Fenxiang initialization failed")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if matches!(event, tauri::RunEvent::Reopen { .. }) {
                platform::reveal(app);
            }
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(core) = app.try_state::<Arc<Core>>() {
                    core.shutdown();
                }
            }
        });
}
