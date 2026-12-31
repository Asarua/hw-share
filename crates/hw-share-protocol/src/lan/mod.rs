//! In-process StarRiver LAN transport shared by desktop and mobile.
//! PolyForm Noncommercial 1.0.0, see LICENSES/HiShare-LICENSE.md.
// Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)
mod auth;
mod channels;
mod dfile;
mod discovery;
mod wire;

use anyhow::{ensure, Context, Result};
use channels::Control;
use discovery::Discovery;
use hw_share_contracts::*;
use std::{
    io::ErrorKind,
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, Weak,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use wire::Identity;

type Events = Arc<dyn Fn(TransferEvent) + Send + Sync>;
const WINDOW: Duration = Duration::from_millis(OFFER_TIMEOUT_MS);
// Huawei Share can open account probes and the transfer on separate sockets.
const MAX_INCOMING: usize = 8;

pub struct Lan {
    private_dir: PathBuf,
    events: Events,
    mobile: bool,
    active: Mutex<Option<Arc<Active>>>,
}
struct Active {
    endpoint: Arc<Endpoint>,
    discovery: Arc<Discovery>,
    listener: Mutex<Option<JoinHandle<()>>>,
}
struct Endpoint {
    prefs: Preferences,
    identity: Identity,
    mobile: bool,
    events: Events,
    stopped: AtomicBool,
    pending: Mutex<Option<Decision>>,
    incoming: Mutex<Vec<Weak<Job>>>,
    receiving: Mutex<()>,
    outgoing: Mutex<Outgoing>,
}

/// Registration and cancellation share one lock, including the gap between
/// publishing the sending state and opening the first socket.
#[derive(Default)]
struct Outgoing {
    active: Option<(u64, Arc<Job>)>,
    cancelled_through: u64,
}

impl Outgoing {
    fn begin(&mut self, id: u64) -> Res<Arc<Job>> {
        if id <= self.cancelled_through {
            return Err("已取消发送。".into());
        }
        if self.active.is_some() {
            return Err("当前无法发送。".into());
        }
        let job = Arc::new(Job::default());
        self.active = Some((id, job.clone()));
        Ok(job)
    }

    fn cancel(&mut self, id: u64) {
        self.cancelled_through = self.cancelled_through.max(id);
        if let Some((current, job)) = &self.active {
            if *current == id {
                job.cancel();
            }
        }
    }
}

struct Decision {
    id: String,
    expires: Instant,
    response: mpsc::Sender<bool>,
}

// Cancel through the same socket that is doing I/O. On Windows, shutdown on
// a duplicated handle can report NotConnected while the original is still
// waiting for a reply. Weak references never keep finished channels open.
#[derive(Default)]
struct Job {
    cancelled: AtomicBool,
    sockets: Mutex<Vec<Weak<TcpStream>>>,
}
impl Job {
    fn track(&self, socket: TcpStream) -> Result<Arc<TcpStream>> {
        // Accepted sockets inherit nonblocking mode on Windows.
        socket.set_nonblocking(false)?;
        socket.set_nodelay(true)?;
        socket.set_read_timeout(Some(Duration::from_secs(20)))?;
        socket.set_write_timeout(Some(Duration::from_secs(20)))?;
        let mut sockets = self.sockets.lock().unwrap();
        self.check()?;
        let socket = Arc::new(socket);
        sockets.push(Arc::downgrade(&socket));
        Ok(socket)
    }
    fn connect(&self, addr: SocketAddr) -> Result<Arc<TcpStream>> {
        self.check()?;
        self.track(TcpStream::connect_timeout(&addr, Duration::from_secs(8))?)
    }
    fn check(&self) -> Result<()> {
        ensure!(!self.cancelled.load(Ordering::Acquire), "已取消发送。");
        Ok(())
    }
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        let sockets = std::mem::take(&mut *self.sockets.lock().unwrap());
        for socket in sockets.into_iter().filter_map(|socket| socket.upgrade()) {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}
// Discovery and channel metadata must advertise the same device class.
const COMPUTER: u64 = 12;
const PHONE: u64 = 14;
const TABLET: u64 = 17;

fn device_type(mobile: bool) -> u64 {
    if mobile {
        PHONE
    } else {
        COMPUTER
    }
}

fn label(name: &str) -> String {
    let visible: String = name
        .chars()
        .filter(|&c| allowed_label_char(c))
        .take(80)
        .collect();
    if has_label_text(&visible) {
        visible.trim().to_owned()
    } else {
        String::new()
    }
}

impl Endpoint {
    fn new(prefs: Preferences, identity: Identity, mobile: bool, events: Events) -> Self {
        Self {
            prefs,
            identity,
            mobile,
            events,
            stopped: false.into(),
            pending: Mutex::new(None),
            incoming: Mutex::new(Vec::new()),
            receiving: Mutex::new(()),
            outgoing: Mutex::default(),
        }
    }
    fn alive(&self) -> bool {
        !self.stopped.load(Ordering::Acquire)
    }
    fn emit(&self, event: TransferEvent) {
        if self.alive() {
            (self.events)(event);
        }
    }
    fn shutdown(&self) {
        self.stopped.store(true, Ordering::Release);
        self.pending.lock().unwrap().take();
        let incoming = std::mem::take(&mut *self.incoming.lock().unwrap());
        for job in incoming.into_iter().filter_map(|weak| weak.upgrade()) {
            job.cancel();
        }
        if let Some((_, job)) = &self.outgoing.lock().unwrap().active {
            job.cancel();
        }
    }
    fn answer(&self, id: &str, accept: bool) -> Res<()> {
        let mut pending = self.pending.lock().unwrap();
        if pending.as_ref().is_none_or(|p| p.id != id) {
            return Err("这次分享已结束。".into());
        }
        let p = pending.take().unwrap();
        let valid = self.alive() && Instant::now() < p.expires;
        if p.response.send(valid && accept).is_err() || !valid {
            return Err("确认已过期。".into());
        }
        Ok(())
    }
    fn confirm(
        &self,
        socket: &TcpStream,
        invite: &auth::Invitation,
        window: Duration,
    ) -> Result<bool> {
        let host = socket.peer_addr()?.ip().to_string();
        let id = hex::encode(wire::random::<16>());
        let (tx, rx) = mpsc::channel();
        let expires = Instant::now() + window;
        socket.set_read_timeout(Some(Duration::from_millis(35)))?;
        {
            let mut pending = self.pending.lock().unwrap();
            ensure!(self.alive() && pending.is_none(), "已有接收请求");
            *pending = Some(Decision {
                id: id.clone(),
                expires,
                response: tx,
            });
        }
        self.emit(TransferEvent::Offer(Offer {
            name: invite.name.clone(),
            host,
            count: invite.count,
            bytes: invite.bytes,
            offer_id: id.clone(),
            expires_at: now() + window.as_millis() as u64,
        }));
        let mut accepted = false;
        while self.alive() && Instant::now() < expires {
            // A peer must wait for our verdict. Drop stale prompts on EOF or early data.
            match socket.peek(&mut [0u8]) {
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
                _ => break,
            }
            match rx.recv_timeout(Duration::from_millis(60)) {
                Ok(value) => {
                    accepted = value;
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        }
        self.pending.lock().unwrap().take();
        self.emit(TransferEvent::OfferClosed { offer_id: id });
        socket.set_read_timeout(Some(Duration::from_secs(20)))?;
        Ok(accepted && self.alive() && Instant::now() < expires)
    }
    fn progress<'a>(
        &'a self,
        job: &'a Job,
        direction: Direction,
        peer: &'a str,
        total: u64,
    ) -> impl FnMut(&str, u64) -> Result<()> + 'a {
        // Do not charge discovery, negotiation or the user's decision to the transfer.
        let mut start = None;
        let mut last = None::<Instant>;
        move |file, bytes| {
            job.check()?;
            if bytes == total || last.is_none_or(|t| t.elapsed() >= Duration::from_millis(150)) {
                let now = Instant::now();
                let elapsed = now.duration_since(*start.get_or_insert(now));
                last = Some(now);
                self.emit(TransferEvent::Progress(Progress {
                    name: label(peer),
                    file: label(file),
                    direction,
                    bytes,
                    total,
                    speed: bytes as f64 / 1048576. / elapsed.as_secs_f64().max(0.05),
                }));
            }
            Ok(())
        }
    }
    fn receive(&self, job: &Job, socket: TcpStream, fallback: &str) -> Result<()> {
        let tcp = job.track(socket)?;
        let (session, invite) = auth::incoming(&tcp, &self.identity, fallback)?;
        let mut ctl = Control::new(
            &tcp,
            &self.identity,
            &self.prefs.name,
            self.mobile,
            job,
            session,
        )?;
        // Only a valid offer can hold the receive slot. Keep it through the
        // decision and the entire transfer so prompts and files cannot overlap.
        let Ok(_receiving) = self.receiving.try_lock() else {
            let _ = ctl.decide(false);
            return Ok(());
        };
        if !self.confirm(&tcp, &invite, WINDOW)? {
            let _ = ctl.decide(false);
            return Ok(());
        }
        let mut receipt = dfile::Receipt::new(Path::new(&self.prefs.save_dir));
        let result = ctl.decide(true).and_then(|_| {
            ctl.receive(
                &invite,
                &mut receipt,
                &mut self.progress(job, Direction::Recv, &invite.name, invite.bytes),
            )
        });
        let name = invite.name;
        let count = receipt.count;
        let bytes = receipt.bytes;
        let error = result.as_ref().err().map(|_| {
            if count == 0 {
                "接收失败，请检查网络和保存位置。".into()
            } else if count == invite.count {
                format!("已保存全部 {count} 个文件，但未收到传输完成确认。")
            } else {
                format!("接收中断，已保存 {count} 个文件，共 {} 个。", invite.count)
            }
        });
        // A stopped endpoint may have saved files before cancellation. Its late
        // receipt must not overwrite the status of a new transfer after restart.
        let event = if !self.alive() {
            if count == 0 {
                return result;
            }
            TransferEvent::SavedAfterStop {
                name,
                count,
                bytes,
                error,
            }
        } else if let Some(error) = error {
            TransferEvent::ReceiveFailed {
                name,
                count,
                bytes,
                error,
            }
        } else {
            TransferEvent::Received { name, count, bytes }
        };
        (self.events)(event);
        result
    }
    fn send(&self, job: &Job, peer: &Peer, expected: &str, files: &[FileGrant]) -> Result<Sent> {
        ensure!(
            (1..=MAX_FILES).contains(&files.len()),
            "请选择要发送的文件。"
        );
        let mut bytes = 0_u64;
        for file in files {
            job.check()?;
            ensure!(valid_file_name(&file.name), "无法传输该文件名");
            // Check the native grant before disclosing the manifest. Reopen it
            // for the actual transfer after the recipient has confirmed.
            file.open()
                .context("源文件已变化或无法读取，请重新选择。")?;
            bytes = bytes.checked_add(file.size).context("文件过大")?;
        }
        ensure!(bytes < (1 << 53), "文件过大");
        let mut progress = self.progress(job, Direction::Send, &peer.name, bytes);
        let tcp = job.connect((peer.host.parse::<std::net::IpAddr>()?, peer.port).into())?;
        let session = auth::outgoing(
            &tcp,
            &self.identity,
            expected,
            &self.prefs.name,
            files,
            bytes,
        )?;
        Control::new(
            &tcp,
            &self.identity,
            &self.prefs.name,
            self.mobile,
            job,
            session,
        )?
        .send(files, &mut progress)?;
        Ok(Sent {
            count: files.len() as u64,
            bytes,
        })
    }
    fn start_incoming(self: &Arc<Self>, socket: TcpStream, name: String) {
        let job = Arc::new(Job::default());
        {
            let mut incoming = self.incoming.lock().unwrap();
            incoming.retain(|weak| weak.strong_count() > 0);
            if !self.alive() || incoming.len() >= MAX_INCOMING {
                return;
            }
            // The worker owns the job. A finished worker or failed spawn
            // releases its slot without touching other connections.
            incoming.push(Arc::downgrade(&job));
        }
        let endpoint = self.clone();
        let _ = thread::Builder::new()
            .name("lan-recv".into())
            .spawn(move || {
                let _ = endpoint.receive(&job, socket, &name);
            });
    }
    fn listen(self: Arc<Self>, listener: TcpListener, discovery: Arc<Discovery>) {
        while self.alive() {
            match listener.accept() {
                Ok((socket, addr)) => {
                    if !discovery.allows(addr.ip()) {
                        continue;
                    }
                    let name = discovery
                        .name_for(addr.ip())
                        .unwrap_or_else(|| "附近设备".into());
                    self.start_incoming(socket, name);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(55))
                }
                Err(e)
                    if e.kind() == ErrorKind::Interrupted
                        || e.kind() == ErrorKind::ConnectionAborted =>
                {
                    continue
                }
                Err(_) => {
                    discovery.stop();
                    self.emit(TransferEvent::Disconnected);
                    self.shutdown();
                    break;
                }
            }
        }
    }
}

impl Lan {
    pub fn new(private_dir: PathBuf, platform: Platform, events: Events) -> Self {
        Self {
            private_dir,
            mobile: platform.is_mobile(),
            events,
            active: Mutex::new(None),
        }
    }
    fn active(&self) -> Res<Arc<Active>> {
        self.active
            .lock()
            .unwrap()
            .clone()
            .filter(|v| v.endpoint.alive())
            .ok_or_else(|| "共享已关闭。".into())
    }
}
impl Transport for Lan {
    fn available(&self) -> bool {
        true
    }
    fn start(&self, prefs: &Preferences) -> Res<()> {
        let mut active = self.active.lock().unwrap();
        if active.as_ref().is_some_and(|s| s.endpoint.alive()) {
            return Ok(());
        }
        let tcp = TcpListener::bind(("0.0.0.0", 5684))
            .map_err(|_| "无法监听 TCP 5684，请检查端口占用及局域网权限。")?;
        tcp.set_nonblocking(true).map_err(|_| "无法启用监听。")?;
        let identity = Identity::load(&self.private_dir.join("star-river/identity.pem"))
            .map_err(|_| "无法读取或保存本机设备身份。")?;
        let discovery = Arc::new(
            Discovery::start(&identity, &prefs.name, self.mobile)
                .map_err(|_| "无法启用 UDP 5684，请检查端口和局域网权限。")?,
        );
        let endpoint = Arc::new(Endpoint::new(
            prefs.clone(),
            identity,
            self.mobile,
            self.events.clone(),
        ));
        let (d, e) = (discovery.clone(), endpoint.clone());
        let thread = thread::Builder::new()
            .name("lan-listen".into())
            .spawn(move || e.listen(tcp, d))
            .map_err(|_| "无法启动接收线程。")?;
        *active = Some(Arc::new(Active {
            endpoint,
            discovery,
            listener: Mutex::new(Some(thread)),
        }));
        Ok(())
    }
    fn stop(&self) -> Res<()> {
        let current = self.active.lock().unwrap().take();
        if let Some(state) = current {
            state.endpoint.shutdown();
            state.discovery.stop();
            if let Some(thread) = state.listener.lock().unwrap().take() {
                let _ = thread.join();
            }
        }
        Ok(())
    }
    fn peers(&self) -> Res<Vec<Peer>> {
        Ok(self.active()?.discovery.peers())
    }
    fn scan(&self) -> Res<()> {
        self.active()?.discovery.scan();
        Ok(())
    }
    fn answer(&self, id: &str, accept: bool) -> Res<()> {
        self.active()?.endpoint.answer(id, accept)
    }
    fn cancel(&self, send_id: u64) -> Res<()> {
        if let Ok(state) = self.active() {
            state.endpoint.outgoing.lock().unwrap().cancel(send_id);
        }
        Ok(())
    }
    fn send(&self, send_id: u64, peer: &Peer, files: &[FileGrant]) -> Res<Sent> {
        let active = self.active()?;
        let endpoint = &active.endpoint;
        let job = {
            let mut outgoing = endpoint.outgoing.lock().unwrap();
            if !endpoint.alive() {
                return Err("当前无法发送。".into());
            }
            outgoing.begin(send_id)?
        };
        let result = active
            .discovery
            .resolve(peer)
            .context("设备选择已失效，请重新选择。")
            .and_then(|expected| endpoint.send(&job, peer, &expected, files));
        endpoint.outgoing.lock().unwrap().active = None;
        result.map_err(|err| {
            if job.cancelled.load(Ordering::Acquire) {
                return "已取消发送。".into();
            }
            // Don't forward filesystem paths, remote payloads or raw OS errors to the webview.
            let msg = err.to_string();
            if msg.ends_with('。') && msg.chars().count() < 64 {
                msg
            } else {
                "发送失败，请检查接收设备、文件和局域网连接。".into()
            }
        })
    }
}
impl Drop for Lan {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests;
