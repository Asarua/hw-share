pub mod commands;
#[cfg(desktop)]
mod desktop;
#[cfg(mobile)]
mod mobile;
mod platform;

use hw_share_platform::{Environment, Session};
use hw_share_protocol::Lan;
use platform::NativeView;
use std::sync::Arc;
use tauri::Manager;

#[cfg(desktop)]
struct ShowWhenReady;

#[cfg(desktop)]
fn open_desktop(app: &tauri::AppHandle) {
    // On a cold login the single-instance callback can run while Tauri
    // is still creating the hidden webview. Remember that manual launch.
    if app.try_state::<Arc<Session>>().is_none() {
        app.manage(ShowWhenReady);
    }
    platform::reveal(app);
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let config = app.path().app_config_dir()?.join("preferences.json");
    let data_dir = app.path().app_local_data_dir()?;
    let sink = handle.clone();
    let engine = Lan::new(
        data_dir.clone(),
        platform::PLATFORM,
        Arc::new(move |event| {
            if let Some(session) = sink.try_state::<Arc<Session>>() {
                session.core.event(event);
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
    let services = platform::capabilities(&handle, &folder, tray);
    let session = Arc::new(Session::new(
        Environment {
            platform: platform::PLATFORM,
            config,
            default_dir: folder,
            product: app.package_info().name.clone(),
        },
        Box::new(NativeView(handle.clone())),
        services,
        Box::new(engine),
    ));
    #[cfg(desktop)]
    {
        let snapshot = session.snapshot();
        if tray && !snapshot.tray {
            let _ = desktop::set_tray(&handle, false);
        } else if !tray && desktop::login::from_login(std::env::args_os()) {
            platform::reveal(&handle);
        }
        desktop::update_menu(&handle, &snapshot.state);
    }
    app.manage(session);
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
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Focused(false)) {
                platform::dismiss_pending(window.app_handle());
            }
        });
    #[cfg(windows)]
    let builder = builder
        .manage(desktop::launch::Launches::new(std::env::args_os()))
        .on_page_load(|webview, payload| {
            if webview.label() == platform::MAIN_WINDOW
                && matches!(payload.event(), tauri::webview::PageLoadEvent::Started)
            {
                desktop::launch::loading(webview.app_handle());
            }
        });
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !desktop::login::from_login(&args) {
                #[cfg(windows)]
                desktop::launch::forward(app, args);
                open_desktop(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(desktop::login::FLAG)
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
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
            .find(|w| w.label == platform::MAIN_WINDOW)
        {
            if platform::WINDOW_CONTROLS {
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
        .invoke_handler(crate::app_commands!(tauri::generate_handler))
        .setup(setup)
        .build(context)
        .expect("HW Share initialization failed")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if matches!(event, tauri::RunEvent::Reopen { .. }) {
                open_desktop(app);
            }
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(session) = app.try_state::<Arc<Session>>() {
                    session.core.shutdown();
                }
            }
        });
}
