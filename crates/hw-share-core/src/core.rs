use hw_share_contracts::{
    check_file_count, device_name, now, valid_file_name, Direction, FileGrant, Preferences,
    Progress, RecordItem, Res, State, TransferEvent, Transport, OFFER_TIMEOUT_MS,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

/// The application handles durable storage and presentation of session events.
pub trait Observer: Send + Sync {
    fn publish(&self, state: State);
    fn alert(&self, message: &str, error: bool);
    fn save(&self, prefs: &Preferences) -> Res<()>;
    fn incoming_offer(&self) {}
}

/// No OS bindings or IPC details here. A transport may deliver events reentrantly.
/// Never wait for a user, transport or native window while holding a state lock.
pub struct Core {
    host: Arc<dyn Observer>,
    engine: Box<dyn Transport>,
    state: Mutex<State>,
    // Serialize transport startup/teardown without locking the UI or transfers.
    service: Mutex<()>,
}

/// Holds no mutex during file I/O. Multiple sources can finish independently,
/// and dropping the last guard restores sending even on cancellation or error.
#[must_use]
pub struct FileImport<'a> {
    core: &'a Core,
}

impl FileImport<'_> {
    pub fn add_files(&self, files: Vec<FileGrant>) -> Res<()> {
        if files.is_empty() {
            return Ok(());
        }
        self.core.change(|s| {
            if !s.available || s.sending {
                return Err("当前无法添加文件，请稍后重试。".into());
            }
            check_file_count(files.len())?;
            if files.iter().any(|file| !valid_file_name(&file.name)) {
                return Err("文件名无效或过长，请重命名后重新选择。".into());
            }
            // An explicit re-selection renews the grant (including its id)
            // in place. Validate the whole batch before replacing the queue.
            let mut slots = HashMap::new();
            let mut merged = Vec::new();
            for file in s.files.iter().chain(&files) {
                let index = *slots.entry(&file.resource).or_insert(merged.len());
                if index == merged.len() {
                    merged.push(file.clone());
                } else {
                    merged[index] = file.clone();
                }
            }
            check_file_count(merged.len())?;
            s.files = merged;
            Ok(())
        })
    }
}

impl Drop for FileImport<'_> {
    fn drop(&mut self) {
        self.core.update(|s| s.pending_imports -= 1);
    }
}

fn stopped(state: &mut State) {
    state.running = false;
    finish_send(state);
    state.peers.clear();
    state.offer = None;
    state.receive_progress = None;
}

fn finish_send(state: &mut State) {
    if state.sending {
        state.sending = false;
        state.send_progress = None;
        state.send_id += 1;
    }
}

// The transport can handle one outgoing and one incoming transfer concurrently.
fn progress_slot(state: &mut State, direction: Direction) -> &mut Option<Progress> {
    match direction {
        Direction::Send => &mut state.send_progress,
        Direction::Recv => &mut state.receive_progress,
    }
}

fn record(
    state: &mut State,
    direction: Direction,
    name: String,
    count: u64,
    bytes: u64,
    error: Option<String>,
) {
    state.history.insert(
        0,
        RecordItem {
            id: format!("{}-{}", now(), state.revision),
            direction,
            name,
            count,
            bytes,
            at: now(),
            ok: error.is_none(),
            error,
        },
    );
    state.history.truncate(100);
}

impl Core {
    pub fn new(host: Arc<dyn Observer>, engine: Box<dyn Transport>, prefs: Preferences) -> Self {
        let state = State {
            prefs,
            available: engine.available(),
            running: false,
            busy: false,
            pending_imports: 0,
            sending: false,
            send_id: 1,
            peers: vec![],
            files: vec![],
            offer: None,
            send_progress: None,
            receive_progress: None,
            history: vec![],
            revision: 0,
        };
        Self {
            host,
            engine,
            state: Mutex::new(state),
            service: Mutex::new(()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("share state")
    }

    pub fn snapshot(&self) -> State {
        self.lock().clone()
    }

    fn change(&self, update: impl FnOnce(&mut State) -> Res<()>) -> Res<()> {
        let next = {
            let mut state = self.lock();
            update(&mut state)?;
            state.revision += 1;
            // A late import may still release its reservation after shutdown.
            if !state.available {
                return Ok(());
            }
            state.clone()
        };
        self.host.publish(next);
        Ok(())
    }

    fn update(&self, update: impl FnOnce(&mut State)) {
        let _ = self.change(|s| {
            update(s);
            Ok(())
        });
    }

    /// Reserve the selection before opening a picker or hashing files. A sharing
    /// transition can run concurrently because it never modifies the selection.
    pub fn begin_import(&self) -> Res<FileImport<'_>> {
        self.change(|s| {
            if !s.available || s.sending {
                return Err("当前无法添加文件，请稍后重试。".into());
            }
            s.pending_imports += 1;
            Ok(())
        })?;
        Ok(FileImport { core: self })
    }

    pub fn set_sharing(&self, enabled: bool) -> Res<()> {
        const EXITING: &str = "应用正在退出，无法开启共享。";
        let mut transition = None;
        self.change(|s| {
            if s.actions().locked {
                return Err("当前无法切换共享，请等待操作完成。".into());
            }
            if enabled != s.running {
                s.busy = true;
                transition = Some(s.prefs.clone());
            }
            Ok(())
        })?;
        let Some(prefs) = transition else {
            return Ok(());
        };
        let result = {
            // Publishing the busy state can race with Exit. The same gate
            // lets Exit wait for a start already inside the transport.
            let _guard = self.service.lock().expect("sharing service");
            if !self.lock().available {
                return Err(EXITING.into());
            }
            if enabled {
                self.engine.start(&prefs)
            } else {
                self.engine.stop()
            }
        };
        self.change(|s| {
            if !s.available {
                return Err(EXITING.into());
            }
            if enabled && result.is_ok() {
                s.running = true;
            } else {
                stopped(s);
            }
            s.busy = false;
            Ok(())
        })?;
        result
    }

    // Serialize settings writes with service transitions. User interaction and
    // persistence run without the state lock. A failed write cannot change prefs.
    fn edit(
        &self,
        require_stopped: bool,
        apply: impl FnOnce(&Preferences) -> Res<Option<Preferences>>,
    ) -> Res<()> {
        self.change(|s| {
            let actions = s.actions();
            if actions.locked {
                return Err("当前无法更改设置，请稍后重试。".into());
            }
            if require_stopped && !actions.can_configure {
                return Err("请先关闭局域网分享再修改设置。".into());
            }
            s.busy = true;
            Ok(())
        })?;
        let before = self.lock().prefs.clone();
        let result = apply(&before).and_then(|next| {
            if let Some(ref prefs) = next {
                self.host.save(prefs)?;
            }
            Ok(next)
        });
        self.update(|s| {
            if let Ok(Some(ref prefs)) = result {
                s.prefs = prefs.clone();
            }
            s.busy = false;
        });
        result.map(|_| ())
    }

    pub fn rename(&self, name: &str) -> Res<()> {
        let name = device_name(name)?;
        self.edit(true, |old| {
            Ok(Some(Preferences {
                name: name.to_owned(),
                ..old.clone()
            }))
        })
    }

    pub fn change_destination(&self, select: impl FnOnce() -> Res<Option<String>>) -> Res<()> {
        self.edit(true, |old| {
            Ok(select()?.map(|save_dir| Preferences {
                save_dir,
                ..old.clone()
            }))
        })
    }

    /// A host-only change may run while sharing, but cannot mutate transport preferences.
    pub fn edit_local(&self, apply: impl FnOnce(&Preferences) -> Res<()>) -> Res<()> {
        self.edit(false, |prefs| apply(prefs).map(|()| None))
    }

    pub fn refresh(&self, rescan: bool) -> Res<()> {
        let before = self.snapshot();
        if !before.running || before.busy {
            return Ok(());
        }
        if rescan {
            self.change(|s| {
                if !s.actions().can_scan {
                    return Err("当前无法重新搜索。".into());
                }
                s.peers.clear();
                Ok(())
            })?;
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

    pub fn send(&self, send_id: u64, peer_id: String, file_ids: Vec<String>) -> Res<()> {
        let same_selection = |s: &State| s.files.iter().map(|f| &f.id).eq(file_ids.iter());
        let mut chosen = None;
        self.change(|s| {
            if s.send_id != send_id {
                return Err("发送请求已失效，请重新选择设备。".into());
            }
            if !s.actions().can_send {
                return Err("当前无法发送，请先确认服务和传输状态。".into());
            }
            if !same_selection(s) {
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
            if self.lock().send_id != send_id {
                return Err("已取消发送。".into());
            }
            self.engine.send(send_id, &peer, &files)
        })();
        let mut current = false;
        self.update(|s| {
            // Suspension retires the send before the transport returns. Keep its
            // actual result, but never finish a newer send or clear its progress.
            current = s.send_id == send_id;
            if current {
                finish_send(s);
            }
            match &result {
                Ok(sent) => {
                    // Only consume an unchanged selection if no retry has started.
                    if !s.sending && s.send_id == send_id + 1 && same_selection(s) {
                        s.files.clear();
                    }
                    record(s, Direction::Send, peer.name, sent.count, sent.bytes, None);
                }
                Err(message) => record(
                    s,
                    Direction::Send,
                    peer.name,
                    files.len() as u64,
                    files.iter().map(|f| f.size).sum(),
                    Some(message.clone()),
                ),
            }
        });
        if current && result.is_ok() {
            self.host.alert("文件已发送。", false);
        }
        result.map(|_| ())
    }

    pub fn remove(&self, id: &str) {
        self.update(|s| {
            if !s.actions().locked && s.pending_imports == 0 {
                s.files.retain(|f| f.id != id);
            }
        });
    }

    pub fn clear_files(&self) {
        self.update(|s| {
            if !s.actions().locked && s.pending_imports == 0 {
                s.files.clear();
            }
        });
    }

    pub fn clear_history(&self) {
        self.update(|s| s.history.clear());
    }

    pub fn cancel(&self, send_id: u64) -> Res<()> {
        {
            let state = self.lock();
            if !state.sending || state.send_id != send_id {
                return Ok(());
            }
        }
        self.engine.cancel(send_id)
    }

    pub fn answer(&self, offer_id: &str, accept: bool) -> Res<()> {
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
        self.engine.answer(offer_id, allowed)?;
        if accept && !allowed {
            return Err("接收请求已过期，已拒绝。".into());
        }
        Ok(())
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
                let mut present = false;
                self.update(|s| {
                    if s.running && !s.busy && s.offer.is_none() && offer.expires_at > now() {
                        offer.expires_at = offer.expires_at.min(now() + OFFER_TIMEOUT_MS);
                        s.offer = Some(offer);
                        present = true;
                    }
                });
                // Unpresentable offers are never accepted. The transport enforces its own deadline.
                if present {
                    self.host.incoming_offer();
                }
            }
            TransferEvent::OfferClosed { offer_id } => self.update(|s| {
                if s.offer.as_ref().is_some_and(|o| o.offer_id == offer_id) {
                    s.offer = None;
                }
            }),
            TransferEvent::Progress(p) => self.update(|s| {
                if s.running && (p.direction == Direction::Recv || s.sending) {
                    let slot = progress_slot(s, p.direction);
                    *slot = Some(p);
                }
            }),
            TransferEvent::Received { name, count, bytes } => {
                self.update(|s| {
                    s.receive_progress = None;
                    record(s, Direction::Recv, name, count, bytes, None)
                });
                self.host.alert("文件已保存到接收目录。", false);
            }
            TransferEvent::ReceiveFailed {
                name,
                count,
                bytes,
                error,
            } => {
                self.update(|s| {
                    s.receive_progress = None;
                    record(s, Direction::Recv, name, count, bytes, Some(error.clone()))
                });
                self.host.alert(&error, true);
            }
            TransferEvent::SavedAfterStop {
                name,
                count,
                bytes,
                error,
            } => self.update(|s| record(s, Direction::Recv, name, count, bytes, error)),
            TransferEvent::Disconnected => {
                self.update(stopped);
                self.host.alert("传输服务已断开，请重新开启。", true);
            }
        }
    }

    /// A foreground-only host calls this before becoming inactive and
    /// serializes it with sharing changes. Revoke consent before stopping
    /// the transport, which may take time to join its listener.
    pub fn suspend(&self) {
        if self.lock().running {
            self.update(stopped);
        }
        self.stop_service();
    }

    /// Final application exit. Revoke consent before waiting for any in-flight
    /// start. Only a fresh Core can accept a new request to enable sharing.
    pub fn shutdown(&self) {
        {
            // The host event loop is exiting. Do not schedule UI work here.
            let mut state = self.lock();
            state.available = false;
            state.busy = false;
            stopped(&mut state);
            state.revision += 1;
        }
        self.stop_service();
    }

    fn stop_service(&self) {
        let _guard = self.service.lock().expect("sharing service");
        let _ = self.engine.stop();
    }
}
