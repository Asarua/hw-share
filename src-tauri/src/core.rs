use crate::model::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, MutexGuard,
};

/// No OS bindings or IPC details here. A transport may deliver events reentrantly.
/// Never wait for a user, transport or native window while holding a state lock.
pub struct Core {
    host: Box<dyn Host>,
    engine: Box<dyn Transport>,
    state: Mutex<Snapshot>,
    cancel_requested: AtomicBool,
}

impl Snapshot {
    fn stopped(&mut self) {
        self.running = false;
        self.sending = false;
        self.peers.clear();
        self.offer = None;
        self.progress = None;
    }

    fn record(
        &mut self,
        direction: &str,
        name: String,
        count: u64,
        bytes: u64,
        error: Option<String>,
    ) {
        self.history.insert(
            0,
            Record {
                id: format!("{}-{}", now(), self.revision),
                direction: direction.to_owned(),
                name,
                count,
                bytes,
                at: now(),
                ok: error.is_none(),
                error,
            },
        );
        self.history.truncate(100);
        if self
            .progress
            .as_ref()
            .is_some_and(|p| p.direction == direction)
        {
            self.progress = None;
        }
    }
}

impl Core {
    pub fn new(
        host: Box<dyn Host>,
        engine: Box<dyn Transport>,
        prefs: Preferences,
        platform: &str,
        mobile: bool,
        tray_supported: bool,
    ) -> Self {
        let state = Snapshot {
            prefs,
            platform: platform.into(),
            mobile,
            available: engine.available(),
            tray_supported,
            running: false,
            busy: false,
            sending: false,
            peers: vec![],
            files: vec![],
            offer: None,
            progress: None,
            history: vec![],
            revision: 0,
        };
        Self {
            host,
            engine,
            state: Mutex::new(state),
            cancel_requested: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Snapshot> {
        self.state.lock().expect("share state")
    }

    pub fn snapshot(&self) -> Snapshot {
        self.lock().clone()
    }

    fn change(&self, update: impl FnOnce(&mut Snapshot) -> Res<()>) -> Res<()> {
        let next = {
            let mut state = self.lock();
            update(&mut state)?;
            state.revision += 1;
            state.clone()
        };
        self.host.publish(next);
        Ok(())
    }

    fn update(&self, update: impl FnOnce(&mut Snapshot)) {
        let _ = self.change(|s| {
            update(s);
            Ok(())
        });
    }

    pub fn add_files(&self, files: Vec<FileGrant>) -> Res<()> {
        if files.is_empty() {
            return Ok(());
        }
        self.change(|s| {
            if s.sending {
                return Err("正在发送，请稍后再添加文件。".into());
            }
            if s.files.len() + files.len() > 4096 {
                return Err("每次最多发送 4096 个文件。".into());
            }
            for file in files {
                if !s.files.iter().any(|f| f.resource == file.resource) {
                    s.files.push(file);
                }
            }
            Ok(())
        })
    }

    fn toggle(&self) -> Res<()> {
        self.change(|s| {
            if !s.available {
                return Err("此平台尚未接入传输服务。".into());
            }
            if s.busy {
                return Err("服务正在切换。".into());
            }
            s.busy = true;
            Ok(())
        })?;
        let before = self.snapshot();
        let result = if before.running {
            self.engine.stop()
        } else {
            self.engine.start(&before.prefs)
        };
        self.update(|s| {
            if before.running || result.is_err() {
                s.stopped();
            } else {
                s.running = true;
            }
            s.busy = false;
        });
        result
    }

    fn edit(&self, action: Action) -> Res<()> {
        self.change(|s| {
            if s.busy {
                return Err("设置正在保存。".into());
            }
            if !matches!(action, Action::SetTray { .. }) && s.running {
                return Err("请先关闭局域网分享再修改设置。".into());
            }
            s.busy = true;
            Ok(())
        })?;
        let before = self.snapshot();
        let mut prefs = before.prefs.clone();
        let result = (|| {
            match action {
                Action::SetTray { enabled } if before.tray_supported => prefs.tray = enabled,
                Action::SaveName { name } => {
                    let name = name.trim();
                    if name.is_empty()
                        || name.chars().count() > 32
                        || name.chars().any(char::is_control)
                    {
                        return Err("设备名称需为 1 到 32 个可见字符。".into());
                    }
                    prefs.name = name.to_owned();
                }
                Action::ChooseFolder => {
                    let Some(dir) = self.host.folder()? else {
                        return Ok(());
                    };
                    prefs.save_dir = dir;
                }
                _ => return Err("当前环境不支持此操作。".into()),
            }
            self.host.save(&prefs, &before.prefs)
        })();
        self.update(|s| {
            if result.is_ok() {
                s.prefs = prefs;
            }
            s.busy = false;
        });
        result
    }

    fn refresh(&self, rescan: bool) -> Res<()> {
        let before = self.snapshot();
        if !before.running || before.busy {
            return Ok(());
        }
        if rescan {
            if before.sending {
                return Err("发送过程中无法重新搜索。".into());
            }
            self.update(|s| s.peers.clear());
            return self.engine.scan();
        }
        let peers = self.engine.peers()?;
        if before.peers != peers {
            self.update(|s| {
                if s.running && !s.busy && s.peers == before.peers {
                    s.peers = peers;
                }
            });
        }
        Ok(())
    }

    fn send(&self, peer_id: String, file_ids: Vec<String>) -> Res<()> {
        let mut chosen = None;
        self.change(|s| {
            if !s.running || s.busy || s.sending || s.offer.is_some() {
                return Err("当前无法发送，请先确认服务和传输状态。".into());
            }
            if file_ids.is_empty() || !s.files.iter().map(|f| &f.id).eq(file_ids.iter()) {
                return Err("所选文件已变化，请重新确认。".into());
            }
            let mut matching = s
                .peers
                .iter()
                .filter(|p| !peer_id.is_empty() && p.id == peer_id);
            let peer = matching
                .next()
                .filter(|_| matching.next().is_none())
                .ok_or("设备选择已失效，请重新选择。")?;
            chosen = Some((peer.clone(), s.files.clone()));
            self.cancel_requested.store(false, Ordering::Release);
            s.sending = true;
            Ok(())
        })?;
        let (peer, files) = chosen.ok_or("请先选择设备。")?;
        let result = (|| {
            let live = self.engine.peers()?;
            let matching: Vec<_> = live.iter().filter(|item| item.id == peer.id).collect();
            if matching.as_slice() != [&peer] {
                return Err("接收设备已离线或发生变化，请重新选择。".into());
            }
            if !self.lock().sending || self.cancel_requested.load(Ordering::Acquire) {
                return Err("已取消发送。".into());
            }
            self.engine.send(&peer, &files)
        })();
        self.update(|s| {
            s.sending = false;
            match &result {
                Ok(sent) => {
                    s.files.clear();
                    s.record("send", peer.name, sent.count, sent.bytes, None);
                }
                Err(message) => s.record(
                    "send",
                    peer.name,
                    files.len() as u64,
                    files.iter().map(|f| f.size).sum(),
                    Some(message.clone()),
                ),
            }
        });
        if result.is_ok() {
            self.host.alert("文件已发送。", false);
        }
        result.map(|_| ())
    }

    pub fn list_inbox(&self) -> Res<Vec<InboxItem>> {
        self.host.list_inbox()
    }

    pub fn request(&self, action: Action) -> Res<Snapshot> {
        match action {
            Action::Export { id } => {
                if self.host.export(&id)? {
                    self.host.alert("文件已另存。", false);
                }
            }
            Action::Snapshot => (),
            Action::Toggle => self.toggle()?,
            Action::SetTray { .. } | Action::SaveName { .. } | Action::ChooseFolder => {
                self.edit(action)?
            }
            Action::OpenFolder => self.host.open(&self.snapshot().prefs.save_dir)?,
            Action::Pick => self.add_files(self.host.pick()?)?,
            Action::Remove { id } => self.update(|s| {
                if !s.sending {
                    s.files.retain(|f| f.id != id);
                }
            }),
            Action::ClearFiles => self.update(|s| {
                if !s.sending {
                    s.files.clear();
                }
            }),
            Action::ClearHistory => self.update(|s| s.history.clear()),
            Action::Peers => self.refresh(false)?,
            Action::Scan => self.refresh(true)?,
            Action::Send { peer_id, file_ids } => self.send(peer_id, file_ids)?,
            Action::Cancel => {
                if self.lock().sending {
                    self.cancel_requested.store(true, Ordering::Release);
                    self.engine.cancel()?;
                }
            }
            Action::Answer { offer_id, accept } => {
                let mut allowed = false;
                self.change(|s| {
                    let offer = s
                        .offer
                        .as_ref()
                        .filter(|o| o.offer_id == offer_id)
                        .ok_or("该接收请求已经失效。")?;
                    allowed = accept && s.running && !s.busy && now() < offer.expires_at;
                    s.offer = None;
                    Ok(())
                })?;
                self.engine.answer(&offer_id, allowed)?;
                if accept && !allowed {
                    return Err("接收请求已过期，已拒绝。".into());
                }
            }
        }
        Ok(self.snapshot())
    }

    // Invalidate this specific prompt before asking the adapter to reject it.
    // A subsequent offer must never inherit a late decision for the old one.
    pub fn dismiss(&self, offer_id: String) {
        self.event(TransferEvent::OfferClosed {
            offer_id: offer_id.clone(),
        });
        let _ = self.engine.answer(&offer_id, false);
    }

    pub fn event(&self, event: TransferEvent) {
        match event {
            TransferEvent::Offer(mut offer) => {
                let mut reveal = false;
                self.update(|s| {
                    if s.running && !s.busy && s.offer.is_none() && offer.expires_at > now() {
                        offer.expires_at = offer.expires_at.min(now() + 30_000);
                        s.offer = Some(offer);
                        reveal = true;
                    }
                });
                // Unpresentable offers are never accepted. The transport enforces its own deadline.
                if reveal {
                    self.host.reveal();
                }
            }
            TransferEvent::OfferClosed { offer_id } => self.update(|s| {
                if s.offer.as_ref().is_some_and(|o| o.offer_id == offer_id) {
                    s.offer = None;
                }
            }),
            TransferEvent::Progress(p) => self.update(|s| {
                if s.running && (p.direction == "recv" || s.sending) {
                    s.progress = Some(p);
                }
            }),
            TransferEvent::Received { name, count, bytes } => {
                self.update(|s| s.record("recv", name, count, bytes, None));
                self.host.alert("文件已保存到接收目录。", false);
            }
            TransferEvent::ReceiveFailed { name, error } => {
                self.update(|s| s.record("recv", name, 0, 0, Some(error.clone())));
                self.host.alert(&error, true);
            }
            TransferEvent::Disconnected => {
                self.update(|s| s.stopped());
                self.host.alert("传输服务已断开，请重新开启。", true);
            }
        }
    }

    pub fn shutdown(&self) {
        let _ = self.engine.stop();
    }
}
