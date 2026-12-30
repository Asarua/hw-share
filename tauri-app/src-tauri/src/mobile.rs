//! Mobile composition point. Never spawn a desktop binary or convert content://
//! permissions to guessed local paths. Retain native handles inside the host.
use crate::model::*;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, FilePath};

static NEXT: AtomicU64 = AtomicU64::new(1);
pub fn pick(app: &AppHandle) -> Res<Vec<FileGrant>> {
    let selected = app
        .dialog()
        .file()
        .blocking_pick_files()
        .unwrap_or_default();
    selected
        .into_iter()
        .map(|file| {
            let (resource, name, size) = match file {
                FilePath::Path(path) => {
                    let size = path.metadata().map_err(|_| "无法读取所选文件。")?.len();
                    let name = path
                        .file_name()
                        .ok_or("文件名无效。")?
                        .to_string_lossy()
                        .into_owned();
                    (path.to_string_lossy().into_owned(), name, size)
                }
                FilePath::Url(uri) => {
                    let name = uri
                        .path_segments()
                        .and_then(|mut parts| parts.next_back())
                        .unwrap_or("文件")
                        .to_owned();
                    (uri.to_string(), name, 0)
                }
            };
            Ok(FileGrant {
                id: NEXT.fetch_add(1, Ordering::Relaxed).to_string(),
                name,
                size,
                resource,
            })
        })
        .collect()
}
pub fn set_tray(_: &AppHandle, _: bool) -> Res<()> {
    Err("此设备不支持系统托盘。".into())
}
pub fn folder(_: &AppHandle) -> Res<Option<String>> {
    Err("移动端使用应用内接收目录。".into())
}
pub fn open(_: &AppHandle, _: &str) -> Res<()> {
    Err("此平台尚未接入系统文件管理器。".into())
}

// Replace only this adapter with a native plugin when platform transport, LAN
// permissions and background lifecycle have been integrated and tested.
pub struct MobileTransport;
fn unavailable<T>() -> Res<T> {
    Err("移动端暂未接入局域网传输。".into())
}
impl Transport for MobileTransport {
    fn available(&self) -> bool {
        false
    }
    fn start(&self, _: &Preferences) -> Res<()> {
        unavailable()
    }
    fn stop(&self) -> Res<()> {
        Ok(())
    }
    fn peers(&self) -> Res<Vec<Peer>> {
        unavailable()
    }
    fn scan(&self) -> Res<()> {
        unavailable()
    }
    fn send(&self, _: &Peer, _: &[FileGrant]) -> Res<Sent> {
        unavailable()
    }
    fn cancel(&self) -> Res<()> {
        unavailable()
    }
    fn answer(&self, _: &str, _: bool) -> Res<()> {
        unavailable()
    }
}
