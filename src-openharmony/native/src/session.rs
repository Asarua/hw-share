use hw_share_contracts::{
    ipc::{Change, ErrorCode, IpcError, NativeData, NativeReply, NativeRequest},
    Action, Platform, Res, Snapshot, MAX_OH_PICK_FILES,
};
use hw_share_platform::{
    files,
    inbox::{ExportGrant, Inbox},
    Capabilities, Environment, Session as AppSession, View,
};
use hw_share_protocol::Lan;
use std::{
    collections::VecDeque,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, Weak,
    },
};

const PICKER_REQUIRED: &str = "请使用系统文件选择器。";
const INACTIVE: &str = "应用已进入后台，请返回前台后重试。";

// Only a zero-argument nonblocking signal crosses the N-API thread boundary.
// Keep the latest state in the core and never hold file grants in the queue.
type Wake = Box<dyn Fn() -> bool + Send + Sync>;

#[derive(Default)]
struct Events {
    dirty: bool,
    notices: VecDeque<Change>,
    wake: Option<Wake>,
    scheduled: bool,
}

impl Events {
    fn schedule(&mut self) {
        if !self.scheduled && (self.dirty || !self.notices.is_empty()) {
            // This only enqueues work. Never call ArkTS synchronously while locked.
            self.scheduled = self.wake.as_ref().is_some_and(|wake| wake());
        }
    }

    fn listen(&mut self, wake: Option<Wake>) {
        self.wake = wake;
        self.scheduled = false;
        self.schedule();
    }

    fn changed(&mut self) {
        self.dirty = true;
        self.schedule();
    }

    fn alert(&mut self, message: &str, error: bool) {
        if self.notices.len() == 16 {
            self.notices.pop_front();
        }
        self.notices.push_back(if error {
            Change::Error(message.into())
        } else {
            Change::Notice(message.into())
        });
        self.schedule();
    }

    fn take(&mut self) -> (bool, VecDeque<Change>) {
        self.scheduled = false;
        (
            std::mem::take(&mut self.dirty),
            std::mem::take(&mut self.notices),
        )
    }
}

struct MobileView(Arc<Mutex<Events>>);

impl View for MobileView {
    fn publish(&self, _: Snapshot) {
        self.0.lock().expect("events").changed();
    }
    fn alert(&self, message: &str, error: bool) {
        self.0.lock().expect("events").alert(message, error);
    }
}

pub struct Session {
    app: Arc<AppSession>,
    // ArkTS permits a single picker. Keep its source private and independent
    // of future list refreshes, including while the picker is in the foreground.
    pending_export: Mutex<Option<(String, ExportGrant)>>,
    events: Arc<Mutex<Events>>,
    cache: PathBuf,
    next_id: AtomicU64,
    lifecycle: Mutex<()>,
    // Odd generations are inactive. Pending N-API tasks must not survive a suspend/resume.
    generation: AtomicU64,
}

impl Session {
    pub fn new(data: &Path, cache: &Path) -> Res<Self> {
        if !data.is_absolute() || !cache.is_absolute() {
            return Err("应用目录无效。".into());
        }
        let folder = data.join("Inbox");
        let cache = cache.join("outgoing");
        for dir in [&folder, &cache] {
            fs::create_dir_all(dir).map_err(|_| "无法创建应用目录。")?;
        }
        let inbox = Arc::new(Inbox::new(folder.clone()));
        let events = Arc::new(Mutex::new(Events::default()));
        let app = Arc::new_cyclic(|weak: &Weak<AppSession>| {
            let weak = weak.clone();
            let lan = Lan::new(
                data.to_path_buf(),
                Platform::OpenHarmony,
                Arc::new(move |event| {
                    if let Some(app) = weak.upgrade() {
                        app.core.event(event);
                    }
                }),
            );
            AppSession::new(
                Environment {
                    platform: Platform::OpenHarmony,
                    config: data.join("preferences.json"),
                    default_dir: folder,
                    product: "HW Share".into(),
                },
                Box::new(MobileView(events.clone())),
                // ArkTS mediates picking and exporting. Neither operation can be
                // invoked via the generic web request channel.
                Capabilities {
                    inbox: Some(inbox),
                    ..Capabilities::default()
                },
                Box::new(lan),
            )
        });
        Ok(Self {
            app,
            pending_export: Mutex::new(None),
            events,
            cache,
            next_id: AtomicU64::new(1),
            generation: AtomicU64::new(0),
            lifecycle: Mutex::new(()),
        })
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn foreground(&self, active: bool) {
        let _guard = self.lifecycle.lock().expect("lifecycle");
        if (self.generation() % 2 == 0) == active {
            return;
        }
        self.generation.fetch_add(1, Ordering::AcqRel);
        if !active {
            self.unsubscribe();
            self.app.core.suspend();
        }
        self.events.lock().expect("events").changed();
    }

    fn require_active(&self, generation: u64) -> Result<(), IpcError> {
        if generation % 2 != 0 || self.generation() != generation {
            return Err(IpcError::new(ErrorCode::Inactive, INACTIVE));
        }
        Ok(())
    }

    pub fn subscribe(&self, wake: impl Fn() -> bool + Send + Sync + 'static) -> Res<()> {
        let _guard = self.lifecycle.lock().expect("lifecycle");
        self.require_active(self.generation())
            .map_err(|error| error.message)?;
        self.events
            .lock()
            .expect("events")
            .listen(Some(Box::new(wake)));
        Ok(())
    }

    pub fn unsubscribe(&self) {
        self.events.lock().expect("events").listen(None);
    }

    pub fn drain(&self) -> String {
        if self.generation() % 2 != 0 {
            return "[]".into();
        }
        // Re-arm before serializing. A concurrent change gets its own wakeup.
        let (dirty, mut pending) = self.events.lock().expect("events").take();
        if dirty {
            pending.push_front(Change::State(Box::new(self.app.snapshot())));
        }
        serde_json::to_string(&pending).expect("serializable IPC events")
    }

    pub fn call(&self, generation: u64, json: &str) -> String {
        let reply = NativeReply::from(self.execute(generation, json));
        serde_json::to_string(&reply).expect("serializable native reply")
    }

    fn execute(&self, generation: u64, json: &str) -> Result<NativeData, IpcError> {
        // Only ArkTS constructs these commands. Web requests carry an Action, never a descriptor.
        let command: NativeRequest = serde_json::from_str(json)
            .map_err(|_| IpcError::new(ErrorCode::InvalidRequest, "无效的应用请求。"))?;
        // A failed or cancelled picker must also release its file when the
        // ability has just lost focus. No data is returned while inactive.
        let pending = match &command {
            NativeRequest::Export { id, .. } | NativeRequest::CancelExport { id } => self
                .pending_export
                .lock()
                .expect("export")
                .take_if(|(key, _)| key == id),
            _ => None,
        };
        self.require_active(generation)?;
        match command {
            NativeRequest::Request { action } => {
                // Never keep the lifecycle lock during send: cancel and suspend must run concurrently.
                let _guard = matches!(action, Action::SetSharing { .. })
                    .then(|| self.lifecycle.lock().expect("lifecycle"));
                self.require_active(generation)?;
                return Ok(NativeData::State(Box::new(self.app.request(action)?)));
            }
            NativeRequest::ListInbox {} => return Ok(NativeData::Inbox(self.app.list_inbox()?)),
            NativeRequest::Import { files } => {
                if files.is_empty() || files.len() > MAX_OH_PICK_FILES {
                    return Err(IpcError::new(
                        ErrorCode::InvalidRequest,
                        format!("每次请选择 1 到 {MAX_OH_PICK_FILES} 个文件。"),
                    ));
                }
                let import = self.app.core.begin_import()?;
                let mut grants = Vec::with_capacity(files.len());
                for file in files {
                    self.require_active(generation)?;
                    let source = duplicate(file.fd)?;
                    let id = self.next_id.fetch_add(1, Ordering::Relaxed);
                    grants.push(files::cache_file(source, &self.cache, file.name, id)?);
                }
                self.require_active(generation)?;
                import.add_files(grants)?;
            }
            NativeRequest::ExportName { id } => {
                let grant = self.app.prepare_export(&id)?;
                let name = grant.name().to_owned();
                self.require_active(generation)?;
                *self.pending_export.lock().expect("export") = Some((id, grant));
                return Ok(NativeData::Name(name));
            }
            NativeRequest::CancelExport { .. } => (),
            NativeRequest::Export { fd, .. } => {
                let (_, grant) = pending.ok_or("文件授权已失效，请重新选择。")?;
                let target = duplicate(fd)?;
                self.require_active(generation)?;
                self.app.export(grant, |_, source| {
                    export(source, target)?;
                    Ok(true)
                })?;
            }
        }
        Ok(NativeData::State(Box::new(self.app.snapshot())))
    }
}

// The system picker owns the original handle until the task resolves. Only drop the duplicate.
#[cfg(unix)]
fn duplicate(fd: i32) -> Result<File, IpcError> {
    use std::os::fd::FromRawFd;
    if fd < 0 {
        return Err(IpcError::new(ErrorCode::Forbidden, PICKER_REQUIRED));
    }
    // SAFETY: fcntl validates the descriptor and returns a fresh owned descriptor on success.
    let copy = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
    if copy < 0 {
        return Err(IpcError::new(ErrorCode::Forbidden, "文件授权已失效。"));
    }
    // SAFETY: the new descriptor has exactly one owner and was checked above.
    let file = unsafe { File::from_raw_fd(copy) };
    if !file.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err(IpcError::new(ErrorCode::Forbidden, "请仅选择普通文件。"));
    }
    Ok(file)
}

#[cfg(unix)]
fn export(mut source: File, mut target: File) -> Res<()> {
    use std::{
        io::{self, Seek, Write},
        os::unix::fs::MetadataExt,
    };
    let error = "另存失败，请检查文件授权和剩余空间。";
    let from = source.metadata().map_err(|_| error)?;
    let to = target.metadata().map_err(|_| error)?;
    if !from.is_file() || !to.is_file() || (from.dev(), from.ino()) == (to.dev(), to.ino()) {
        return Err("请选择其他文件位置。".into());
    }
    target.rewind().map_err(|_| error)?;
    target.set_len(0).map_err(|_| error)?;
    io::copy(&mut source, &mut target).map_err(|_| error)?;
    target.flush().map_err(|_| error.into())
}

#[cfg(not(unix))]
fn duplicate(_: i32) -> Result<File, IpcError> {
    Err(IpcError::new(ErrorCode::Forbidden, PICKER_REQUIRED))
}

#[cfg(not(unix))]
fn export(_: File, _: File) -> Res<()> {
    Err(PICKER_REQUIRED.into())
}

#[test]
fn drain_coalesces_state_and_preserves_the_last_sixteen_alerts_in_order() {
    use serde_json::{json, Value};

    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(dir.path(), dir.path()).unwrap();
    {
        let mut events = session.events.lock().unwrap();
        events.changed();
        for i in 0..16 {
            events.alert(&i.to_string(), false);
        }
        events.alert("failed", true);
        events.changed();
    }
    let batch: Vec<Value> = serde_json::from_str(&session.drain()).unwrap();
    assert_eq!(batch.len(), 17);
    assert_eq!(batch[0]["type"], "state");
    assert_eq!(batch[1], json!({"type":"notice","data":"1"}));
    assert_eq!(batch[15], json!({"type":"notice","data":"15"}));
    assert_eq!(
        batch[16],
        json!({"type":"error","data":{"code":ErrorCode::OperationFailed,"message":"failed"}})
    );
    assert_eq!(session.drain(), "[]");
}
