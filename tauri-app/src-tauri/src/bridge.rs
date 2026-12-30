//! Desktop adapter for the existing StarRiver / DFile implementation.
//! This is the only module that knows the helper's wire format and executable.
use crate::model::*;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::Duration,
};

type Listener = Arc<dyn Fn(TransferEvent) + Send + Sync>;
type Pending = Arc<Mutex<HashMap<u64, mpsc::Sender<Res<Value>>>>>;

pub struct Bridge {
    program: PathBuf,
    identity_dir: PathBuf,
    listener: Listener,
    process: Mutex<Option<Arc<Process>>>,
}

struct Process {
    child: Mutex<Child>,
    input: Mutex<ChildStdin>,
    pending: Pending,
    next: AtomicU64,
    closed: Arc<AtomicBool>,
}

impl Process {
    fn spawn(program: &PathBuf, listener: Listener) -> Res<Arc<Self>> {
        let mut command = Command::new(program);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "找不到传输组件，请检查安装包是否完整。")?;
        let input = child.stdin.take().ok_or("无法写入传输组件。")?;
        let output = child.stdout.take().ok_or("无法读取传输组件。")?;
        let pending: Pending = Default::default();
        let closed = Arc::new(AtomicBool::new(false));
        let process = Arc::new(Self {
            child: Mutex::new(child),
            input: Mutex::new(input),
            next: AtomicU64::new(1),
            pending: pending.clone(),
            closed: closed.clone(),
        });
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let Ok(mut packet) = serde_json::from_str::<Value>(&line) else {
                    break;
                };
                if let Some(id) = packet["id"].as_u64() {
                    let tx = pending.lock().unwrap().remove(&id);
                    if let Some(tx) = tx {
                        let result = if packet["ok"] == true {
                            Ok(packet["data"].take())
                        } else {
                            Err(packet["error"].as_str().unwrap_or("本次操作失败。").into())
                        };
                        let _ = tx.send(result);
                    }
                } else if !closed.load(Ordering::Acquire) {
                    if let Ok(event) = serde_json::from_value(packet) {
                        listener(event);
                    }
                }
            }
            for (_, tx) in pending.lock().unwrap().drain() {
                let _ = tx.send(Err("传输组件已退出。".into()));
            }
            if !closed.swap(true, Ordering::AcqRel) {
                listener(TransferEvent::Disconnected);
            }
        });
        Ok(process)
    }

    fn call(&self, mut body: Value) -> Res<Value> {
        if self.closed.load(Ordering::Acquire) {
            return Err("传输服务已停止。".into());
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.pending.lock().unwrap().insert(id, tx);
        body["id"] = json!(id);
        let timeout = match body["op"].as_str() {
            Some("send") => 24 * 3600,
            Some("start") => 45,
            Some("stop") => 3,
            _ => 12,
        };
        let result = if writeln!(self.input.lock().unwrap(), "{body}").is_err() {
            Err("无法连接传输组件。".into())
        } else {
            rx.recv_timeout(Duration::from_secs(timeout))
                .unwrap_or_else(|_| Err("等待传输组件响应超时。".into()))
        };
        self.pending.lock().unwrap().remove(&id);
        result
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        let mut child = self.child.lock().unwrap();
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.close();
    }
}

impl Bridge {
    pub fn new(identity_dir: PathBuf, listener: Listener) -> Res<Self> {
        let exe = std::env::current_exe().map_err(|_| "无法识别本机程序路径。")?;
        let file = format!("fenxiang-bridge{}", std::env::consts::EXE_SUFFIX);
        Ok(Self {
            program: exe.with_file_name(file),
            identity_dir,
            listener,
            process: Mutex::new(None),
        })
    }

    fn call(&self, body: Value) -> Res<Value> {
        let process = self
            .process
            .lock()
            .unwrap()
            .clone()
            .ok_or("请先开启局域网分享。")?;
        process.call(body)
    }
}

impl Transport for Bridge {
    fn available(&self) -> bool {
        self.program.is_file()
    }

    fn start(&self, prefs: &Preferences) -> Res<()> {
        let process = Process::spawn(&self.program, self.listener.clone())?;
        *self.process.lock().unwrap() = Some(process.clone());
        let result = process.call(json!({"op":"start","name":prefs.name,
            "saveDir":prefs.save_dir,"identityDir":self.identity_dir}));
        if let Err(error) = result {
            self.process.lock().unwrap().take();
            process.close();
            return Err(error);
        }
        Ok(())
    }

    fn stop(&self) -> Res<()> {
        let slot = self.process.lock().unwrap().take();
        if let Some(process) = slot {
            let result = process.call(json!({"op":"stop"}));
            process.close();
            result?;
        }
        Ok(())
    }

    fn peers(&self) -> Res<Vec<Peer>> {
        serde_json::from_value(self.call(json!({"op":"peers"}))?)
            .map_err(|_| "无法读取附近设备。".into())
    }

    fn scan(&self) -> Res<()> {
        self.call(json!({"op":"scan"})).map(drop)
    }

    fn send(&self, peer: &Peer, files: &[FileGrant]) -> Res<Sent> {
        for grant in files {
            let meta = std::fs::symlink_metadata(&grant.resource)
                .map_err(|_| "文件不可用，请重新选择。")?;
            if !meta.is_file() || meta.len() != grant.size {
                return Err("文件已变化，请重新选择。".into());
            }
        }
        let paths: Vec<_> = files.iter().map(|file| &file.resource).collect();
        let reply = self.call(json!({"op":"send","peerId":peer.id,"files":paths}))?;
        serde_json::from_value(reply).map_err(|_| "无法确认发送结果。".into())
    }

    fn cancel(&self) -> Res<()> {
        self.call(json!({"op":"cancel"})).map(drop)
    }

    fn answer(&self, id: &str, accept: bool) -> Res<()> {
        self.call(json!({"op":"answer","offerId":id,"accept":accept}))
            .map(drop)
    }
}
