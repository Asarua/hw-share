use crate::model::Res;
use std::ffi::OsStr;
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

pub const FLAG: &str = "--autostart";

pub fn from_login(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> bool {
    args.into_iter().skip(1).any(|arg| arg.as_ref() == FLAG)
}

// The plugin's Windows default can register for all users when elevated.
// Use its underlying library in per-user mode and limit removal to the
// current user too, since AutoLaunch::disable tries both registry hives.
#[cfg(windows)]
fn set_enabled(app: &AppHandle, enabled: bool) -> anyhow::Result<()> {
    use auto_launch::{AutoLaunch, WindowsEnableMode};
    use windows_registry::CURRENT_USER;

    let name = &app.package_info().name;
    if enabled {
        let exe = std::env::current_exe()?;
        let path = exe
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid executable path"))?;
        AutoLaunch::new(name, path, WindowsEnableMode::CurrentUser, &[FLAG]).enable()?;
    } else {
        let result = CURRENT_USER
            .options()
            .write()
            .open(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .and_then(|key| key.remove_value(name))
            .map_err(std::io::Error::from);
        if let Err(error) = result {
            if error.kind() != std::io::ErrorKind::NotFound {
                return Err(error.into());
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn set_enabled(app: &AppHandle, enabled: bool) -> anyhow::Result<()> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable()?;
    } else {
        manager.disable()?;
    }
    Ok(())
}

// Keep the executable, login arguments and OS details out of the webview.
// Query the OS on every read, including after a write. No second preference
// is persisted that could undo an external change on the next launch.
#[tauri::command]
pub async fn autostart(window: tauri::WebviewWindow, enabled: Option<bool>) -> Res<bool> {
    if window.label() != "main" {
        return Err("不支持的窗口。".into());
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(value) = enabled {
            set_enabled(&app, value).map_err(|_| "无法更改登录启动项。")?;
        }
        app.autolaunch()
            .is_enabled()
            .map_err(|_| "无法读取登录启动项。".to_owned())
    })
    .await
    .map_err(|_| "无法访问登录启动项。".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_login_argument_requests_tray_start() {
        assert!(from_login(["HW Share", FLAG]));
        assert!(!from_login(["HW Share"]));
        assert!(!from_login(["HW Share", "--autostart=false"]));
        assert!(!from_login([FLAG]));
    }
}
