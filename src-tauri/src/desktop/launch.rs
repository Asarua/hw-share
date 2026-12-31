//! Windows shell launches only populate the existing file picker queue.
use super::grant;
use crate::platform::notify;
use hw_share_contracts::{check_file_count, ipc::Change, FileGrant, Res};
use hw_share_platform::Session;
use std::{
    collections::HashSet,
    ffi::OsStr,
    path::{Component, Path, PathBuf, Prefix},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    Storage::FileSystem::GetDriveTypeW,
    System::WindowsProgramming::{DRIVE_CDROM, DRIVE_FIXED, DRIVE_RAMDISK, DRIVE_REMOVABLE},
};

const INVALID: &str = "请在资源管理器中选择本机可读取的普通文件。";

// The single-instance plugin includes argv[0] and decodes forwarded arguments
// lossily. Neither the claimed executable nor the forwarded cwd is authoritative.
fn parse(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Option<Res<Vec<PathBuf>>> {
    let mut args = args.into_iter().skip(1);
    if args.next()?.as_ref() != "--send" {
        return None;
    }
    Some(paths(args))
}

fn paths(args: impl Iterator<Item = impl AsRef<OsStr>>) -> Res<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut units = 0;
    for arg in args {
        check_file_count(paths.len() + 1)?;
        let value = arg.as_ref().to_str().ok_or(INVALID)?;
        units += value.encode_utf16().count() + 1;
        let bytes = value.as_bytes();
        // Require a drive-rooted path. Reject UNC, device namespaces, alternate
        // streams and ambiguous spellings before attempting any filesystem I/O.
        if units > 32_767
            || bytes.len() <= 3
            || !bytes[0].is_ascii_alphabetic()
            || bytes[1] != b':'
            || !matches!(bytes[2], b'\\' | b'/')
            || value[3..].split(['\\', '/']).any(|part| {
                part.is_empty()
                    || part.ends_with([' ', '.'])
                    || part.contains([':', '*', '?', '<', '>', '|', '"', '\u{fffd}'])
                    || part.chars().any(char::is_control)
            })
        {
            return Err(INVALID.into());
        }
        let mut path = value.replace('/', "\\");
        path[..1].make_ascii_uppercase();
        paths.push(PathBuf::from(path));
    }
    if paths.is_empty() {
        return Err(INVALID.into());
    }
    Ok(paths)
}

fn local_drive(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return false;
    };
    let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: root is a NUL-terminated UTF-16 drive root, valid for this call.
    matches!(
        unsafe { GetDriveTypeW(root.as_ptr()) },
        DRIVE_FIXED | DRIVE_REMOVABLE | DRIVE_CDROM | DRIVE_RAMDISK
    )
}

fn local_file(path: &Path) -> Res<PathBuf> {
    if !local_drive(path) || !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(INVALID.into());
    }
    // Allow local directory junctions but keep the resolved selection on a
    // local disk. Strip the Win32 prefix to match native picker resource IDs.
    let resolved = path.canonicalize().map_err(|_| INVALID)?;
    if !local_drive(&resolved) {
        return Err(INVALID.into());
    }
    let value = resolved.to_str().ok_or(INVALID)?;
    Ok(PathBuf::from(value.strip_prefix(r"\\?\").unwrap_or(value)))
}

// Explorer may launch once per file while the first instance is still loading.
// Keep one worker, one outstanding entry per path and at most one pending error.
#[derive(Default)]
struct Queue {
    ready: bool,
    running: bool,
    pending: Vec<PathBuf>,
    outstanding: HashSet<PathBuf>,
    error: Option<String>,
    skipped: usize,
}

impl Queue {
    fn enqueue(&mut self, batch: Res<Vec<PathBuf>>) {
        let result = batch.and_then(|mut paths| {
            let mut fresh = HashSet::new();
            paths.retain(|p| !self.outstanding.contains(p) && fresh.insert(p.clone()));
            check_file_count(self.outstanding.len() + fresh.len())?;
            if !paths.is_empty() {
                self.outstanding.extend(fresh);
                self.pending.extend(paths);
            }
            Ok(())
        });
        if let Err(error) = result {
            self.error = Some(error);
        }
    }

    fn start(&mut self) -> bool {
        let idle = self.pending.is_empty() && self.error.is_none() && self.skipped == 0;
        if !self.ready || self.running || idle {
            return false;
        }
        self.running = true;
        true
    }

    fn next(&mut self) -> Option<Res<Vec<PathBuf>>> {
        if self.ready {
            if !self.pending.is_empty() {
                return Some(Ok(std::mem::take(&mut self.pending)));
            }
            // Report once for the entire burst, including files that arrived
            // while the preceding batch was being read.
            let mut error = self.error.take();
            let skipped = std::mem::take(&mut self.skipped);
            if skipped > 0 {
                let summary =
                    format!("已跳过 {skipped} 个无法读取或不支持的文件，请核对待发列表。");
                error.get_or_insert_with(String::new).push_str(&summary);
            }
            if let Some(message) = error {
                return Some(Err(message));
            }
        }
        self.running = false;
        None
    }

    fn finish(&mut self, batch: &[PathBuf], result: Res<usize>) {
        for path in batch {
            self.outstanding.remove(path);
        }
        match result {
            Ok(skipped) => self.skipped += skipped,
            Err(error) => self.error = Some(error),
        }
    }
}

pub struct Launches(Mutex<Queue>);

impl Launches {
    pub fn new(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        let mut queue = Queue::default();
        if let Some(batch) = parse(args) {
            queue.enqueue(batch);
        }
        Self(Mutex::new(queue))
    }

    fn drain(&self, session: &Session, wait: impl FnOnce(), mut report: impl FnMut(String)) {
        // Keep sending disabled from the first wait until every queued batch
        // has been accounted for. Publishing core state can reenter the queue.
        let guard = session.core.begin_import();
        if guard.is_ok() {
            wait();
        }
        loop {
            let next = self.0.lock().unwrap().next();
            match next {
                None => break,
                Some(Err(error)) => report(error),
                Some(Ok(paths)) => {
                    let result = guard.as_ref().map_err(Clone::clone).and_then(|guard| {
                        let files = readable_files(&paths);
                        let skipped = paths.len() - files.len();
                        guard.add_files(files)?;
                        Ok(skipped)
                    });
                    self.0.lock().unwrap().finish(&paths, result);
                }
            }
        }
    }
}

pub fn loading(app: &AppHandle) {
    app.state::<Launches>().0.lock().unwrap().ready = false;
}

pub fn ready(app: &AppHandle) {
    update(app, |queue| queue.ready = true);
}

pub fn forward(app: &AppHandle, args: Vec<String>) {
    if let Some(batch) = parse(args) {
        update(app, |queue| queue.enqueue(batch));
    }
}

fn update(app: &AppHandle, apply: impl FnOnce(&mut Queue)) {
    let launches = app.state::<Launches>();
    {
        let mut queue = launches.0.lock().unwrap();
        apply(&mut queue);
        if !queue.start() {
            return;
        }
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let launches = app.state::<Launches>();
        let session = app.state::<Arc<Session>>();
        launches.drain(
            &session,
            || std::thread::sleep(std::time::Duration::from_millis(200)),
            |error| notify(&app, Change::Error(error.into())),
        );
    });
}

fn readable_files(paths: &[PathBuf]) -> Vec<FileGrant> {
    // Explorer invokes the verb separately for each file. A failed read must
    // not discard other selections or expose the failed path in a notification.
    paths
        .iter()
        .filter_map(|path| local_file(path).and_then(grant).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hw_share_contracts::{Platform, Snapshot};
    use hw_share_platform::{Capabilities, Environment, View};
    use hw_share_protocol::Lan;

    #[test]
    fn only_explicit_send_arguments_are_files() {
        for args in [
            vec!["app"],
            vec!["app", "--autostart"],
            vec!["app", r"C:\a.txt"],
            vec!["app", "--ignored", "--send", r"C:\a.txt"],
            vec!["--send", r"C:\a.txt"],
        ] {
            assert!(parse(args).is_none());
        }
        assert!(parse(["app", "--send"]).unwrap().is_err());
        assert_eq!(
            parse(["app", "--send", r"d:\Photo 1.jpg", "C:/中文/报表.pdf"])
                .unwrap()
                .unwrap(),
            [
                PathBuf::from(r"D:\Photo 1.jpg"),
                PathBuf::from(r"C:\中文\报表.pdf")
            ]
        );
    }

    #[test]
    fn ambiguous_or_remote_arguments_reject_the_whole_batch_without_disclosing_paths() {
        for value in [
            "",
            "--autostart",
            "relative.txt",
            r"\root.txt",
            r"C:relative.txt",
            r"C:\",
            r"C:\folder\..\file.txt",
            r"C:\file.txt:stream",
            r"C:\file.txt.",
            r"\\server\share\file.txt",
            r"\\?\C:\file.txt",
            r"\\.\pipe\share",
            "file:///C:/file.txt",
            "C:\\lossy\u{fffd}.txt",
            "C:\\line\nbreak",
        ] {
            let result = parse(["app", "--send", r"C:\private.txt", value]).unwrap();
            assert_eq!(result.unwrap_err(), INVALID);
        }
        let oversized = format!("C:\\{}", "a".repeat(32_768));
        assert!(parse(["app", "--send", &oversized]).unwrap().is_err());
    }

    #[test]
    fn cold_and_forwarded_selections_wait_for_the_webview_and_share_one_worker() {
        let mut queue = Launches::new(["app", "--send", r"C:\a.txt", r"C:\a.txt"])
            .0
            .into_inner()
            .unwrap();
        queue.enqueue(parse(["app", "--send", "c:/a.txt", r"C:\b.txt"]).unwrap());
        assert!(!queue.start());
        queue.ready = true;
        assert!(queue.start());
        assert!(!queue.start());
        let first = queue.next().unwrap().unwrap();
        assert_eq!(
            first,
            [PathBuf::from(r"C:\a.txt"), PathBuf::from(r"C:\b.txt")]
        );
        queue.enqueue(parse(["app", "--send", r"C:\a.txt", r"C:\c.txt"]).unwrap());
        queue.ready = false;
        queue.finish(&first, Err(INVALID.into()));
        assert!(queue.next().is_none());
        queue.ready = true;
        assert!(queue.start());
        let second = queue.next().unwrap().unwrap();
        assert_eq!(second, [PathBuf::from(r"C:\c.txt")]);
        queue.finish(&second, Ok(0));
        assert_eq!(queue.next().unwrap().unwrap_err(), INVALID);
        assert!(queue.next().is_none());
        assert!(queue.outstanding.is_empty());
        assert!(!queue.start());
    }

    fn session(dir: &Path, publish: impl Fn(Snapshot) + Send + Sync + 'static) -> Session {
        struct Observer(Box<dyn Fn(Snapshot) + Send + Sync>);
        impl View for Observer {
            fn publish(&self, state: Snapshot) {
                (self.0)(state);
            }
            fn alert(&self, _: &str, _: bool) {}
        }
        Session::new(
            Environment {
                platform: Platform::Windows,
                config: dir.join("settings.json"),
                default_dir: dir.to_owned(),
                product: "HW Share".into(),
            },
            Box::new(Observer(Box::new(publish))),
            Capabilities::default(),
            Box::new(Lan::new(
                dir.to_owned(),
                Platform::Windows,
                Arc::new(|_| unreachable!()),
            )),
        )
    }

    #[test]
    fn a_burst_keeps_readable_files_and_holds_one_import_until_the_last_batch() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("我的 文件.txt");
        let second = dir.path().join("later.txt");
        let missing = dir.path().join("private-file.txt");
        std::fs::write(&first, b"test").unwrap();
        std::fs::write(&second, b"later").unwrap();
        let launches = Arc::new(Launches::new(["app", "--send", first.to_str().unwrap()]));
        {
            let mut queue = launches.0.lock().unwrap();
            queue.enqueue(Ok(vec![missing]));
            queue.ready = true;
            assert!(queue.start());
        }
        let observed = launches.clone();
        let folder = dir.path().to_owned();
        let session = session(dir.path(), move |snapshot| {
            let mut queue = observed
                .0
                .try_lock()
                .expect("published while holding queue");
            if snapshot.state.files.len() == 1 {
                // A second invocation arrives during the first state update.
                assert_eq!(snapshot.state.pending_imports, 1);
                queue.enqueue(Ok(vec![first.clone(), folder.clone(), second.clone()]));
                assert!(!queue.start());
            }
        });
        let mut reports = Vec::new();
        launches.drain(
            &session,
            || assert_eq!(session.core.snapshot().pending_imports, 1),
            |message| reports.push(message),
        );
        assert_eq!(
            reports,
            ["已跳过 2 个无法读取或不支持的文件，请核对待发列表。"]
        );
        let state = session.core.snapshot();
        assert_eq!(state.pending_imports, 0);
        assert_eq!(state.files.len(), 2);
        assert_eq!(state.files[0].name, "我的 文件.txt");
        assert_eq!(state.files[0].size, 4);
        assert_eq!(state.files[1].name, "later.txt");
        assert!(!state.running && !state.sending && state.history.is_empty());
        assert!(state.peers.is_empty());
    }

    #[test]
    fn a_failed_import_releases_the_selection_and_can_be_retried() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("private.txt");
        let session = session(dir.path(), |_| {});
        let launches = Launches::new(["app", "--send", file.to_str().unwrap()]);
        {
            let mut queue = launches.0.lock().unwrap();
            queue.ready = true;
            assert!(queue.start());
        }
        let mut reports = Vec::new();
        launches.drain(&session, || {}, |message| reports.push(message));
        assert_eq!(reports.len(), 1);
        assert!(!reports[0].contains("private"));
        assert!(session.core.snapshot().files.is_empty());
        assert_eq!(session.core.snapshot().pending_imports, 0);
        std::fs::write(&file, b"new").unwrap();
        for _ in 0..2 {
            {
                let mut queue = launches.0.lock().unwrap();
                queue.enqueue(Ok(vec![file.clone()]));
                assert!(queue.start());
            }
            launches.drain(&session, || {}, |_| panic!("retry failed"));
            assert_eq!(session.core.snapshot().files.len(), 1);
        }
    }
}
