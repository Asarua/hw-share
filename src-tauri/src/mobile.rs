//! Mobile picker grants live only while the OS permits access. Snapshot each
//! document into app-private cache before handing a grant to the shared core.
use crate::model::{FileGrant, Res};
use std::{
    fs,
    io::{self, Read},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_fs::{FsExt, OpenOptions};

#[cfg(target_os = "android")]
mod android;

pub fn inbox(app: &AppHandle, data: std::path::PathBuf) -> std::path::PathBuf {
    #[cfg(target_os = "ios")]
    let data = app
        .path()
        .document_dir()
        .unwrap_or(data)
        .join(&app.package_info().name);
    #[cfg(not(target_os = "ios"))]
    let _ = app;
    data.join("Inbox")
}

static NEXT: AtomicU64 = AtomicU64::new(1);

// Fs::open starts access for iOS file URLs. Release it after the source
// descriptor closes, including when opening or copying the document fails.
#[cfg(target_os = "ios")]
struct Scope<'a>(&'a AppHandle, &'a FilePath);

#[cfg(target_os = "ios")]
impl Drop for Scope<'_> {
    fn drop(&mut self) {
        if matches!(self.1, FilePath::Url(url) if url.scheme() == "file") {
            let _ = self
                .0
                .fs()
                .stop_accessing_security_scoped_resource(self.1.clone());
        }
    }
}

fn display_name(file: &FilePath, provider_name: Option<String>, id: u64) -> String {
    // A content URI can contain a document ID, an account or a whole encoded
    // path. Never forward it as a file name when metadata is unavailable.
    let name = provider_name.or_else(|| {
        let path = file.clone().into_path().ok()?;
        Some(path.file_name()?.to_str()?.to_owned())
    });
    name.filter(|s| {
        !matches!(s.trim(), "" | "." | "..")
            && s.len() <= 255
            && !s.contains(['/', '\\'])
            && !s.chars().any(char::is_control)
    })
    .unwrap_or_else(|| format!("文件-{id}"))
}

fn cache_file(mut source: impl Read, dir: &Path, name: String, id: u64) -> Res<FileGrant> {
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "无法创建文件缓存。")?;
    let size = io::copy(&mut source, temp.as_file_mut())
        .map_err(|_| "无法导入文件，请检查读取权限和剩余空间。")?;
    let lease = temp.into_temp_path();
    let resource = lease.to_str().ok_or("缓存目录名无效。")?.to_owned();
    Ok(FileGrant {
        id: id.to_string(),
        name,
        size,
        resource,
        _lease: Some(Arc::new(lease)),
    })
}

pub fn pick(app: &AppHandle) -> Res<Vec<FileGrant>> {
    let selected = app
        .dialog()
        .file()
        .blocking_pick_files()
        .unwrap_or_default();
    if selected.is_empty() {
        return Ok(Vec::new());
    }
    if selected.len() > 4096 {
        return Err("每次最多发送 4096 个文件。".into());
    }
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|_| "无法访问应用缓存。")?
        .join("outgoing");
    fs::create_dir_all(&dir).map_err(|_| "无法创建文件缓存目录。")?;

    #[cfg(target_os = "android")]
    let resolver = android::Names::connect(app);
    selected
        .into_iter()
        .map(|file| {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            #[cfg(target_os = "android")]
            let provider_name = resolver.as_ref().and_then(|r| r.lookup(&file));
            #[cfg(not(target_os = "android"))]
            let provider_name = None;
            let name = display_name(&file, provider_name, id);
            let mut opts = OpenOptions::new();
            opts.read(true);
            #[cfg(target_os = "ios")]
            let _scope = Scope(app, &file);
            let source = app
                .fs()
                .open(file.clone(), opts)
                .map_err(|_| "所选文件无法读取。")?;
            cache_file(source, &dir, name, id)
        })
        .collect()
}

#[cfg(target_os = "android")]
pub fn export(app: &AppHandle, name: &str, mut source: fs::File) -> Res<bool> {
    let Some(dest) = app.dialog().file().set_file_name(name).blocking_save_file() else {
        return Ok(false);
    };
    if !matches!(&dest, FilePath::Url(url) if url.scheme() == "content") {
        return Err("请通过系统文件选择器指定保存位置。".into());
    }
    let mut opts = OpenOptions::new();
    opts.write(true).truncate(true);
    let mut output = app
        .fs()
        .open(dest, opts)
        .map_err(|_| "无法写入所选位置。")?;
    io::copy(&mut source, &mut output).map_err(|_| "保存失败，请检查可用空间。")?;
    Ok(true)
}

// Dialog 2.9 on iOS exports Documents/<fileName> via UIDocumentPicker.
// Pre-fill an exclusively created staging file so the system exports the
// selected bytes, not an empty placeholder or a pre-existing user document.
// The picker owns destination access. We never reopen the returned URL.
#[cfg(target_os = "ios")]
pub fn export(app: &AppHandle, name: &str, mut source: fs::File) -> Res<bool> {
    let docs = app
        .path()
        .document_dir()
        .map_err(|_| "无法访问文稿目录。")?;
    let mut stage = tempfile::Builder::new()
        .prefix(name)
        .rand_bytes(0)
        .tempfile_in(&docs)
        .or_else(|e| {
            if e.kind() != io::ErrorKind::AlreadyExists {
                return Err(e);
            }
            tempfile::Builder::new()
                .prefix("副本-")
                .suffix(name)
                .tempfile_in(&docs)
        })
        .map_err(|_| "无法创建导出副本。")?;
    io::copy(&mut source, stage.as_file_mut()).map_err(|_| "保存失败，请检查可用空间。")?;
    let stage = stage.into_temp_path();
    let title = stage
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("文件名无效。")?;
    Ok(app
        .dialog()
        .file()
        .set_file_name(title)
        .blocking_save_file()
        .is_some())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_keep_only_the_cache_and_display_name() {
        let file = FilePath::Url(
            "content://provider/document/private%2Fsecret"
                .parse()
                .unwrap(),
        );
        assert_eq!(display_name(&file, None, 3), "文件-3");
        assert_eq!(display_name(&file, Some("../private".into()), 3), "文件-3");
        let name = display_name(&file, Some("照片.jpg".into()), 3);
        let dir = tempfile::tempdir().unwrap();
        let grant = cache_file(&b"data"[..], dir.path(), name, 3).unwrap();
        assert_eq!(grant.name, "照片.jpg");
        assert_eq!(grant.size, 4);
        let path = grant.resource.clone();
        let sending = grant.clone();
        drop(grant);
        assert_eq!(fs::read(&path).unwrap(), b"data");
        drop(sending);
        assert!(!Path::new(&path).exists());
    }
}
