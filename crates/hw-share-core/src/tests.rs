//! Session policy runs without native capabilities, a filesystem, a network or a GUI.
use crate::{Core, Observer};
use hw_share_contracts::*;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Probe {
    peers: Mutex<Vec<Peer>>,
    sends: Mutex<Vec<String>>,
    alerts: Mutex<Vec<String>>,
    decisions: Mutex<Vec<bool>>,
    last: Mutex<Option<State>>,
    stopped: Mutex<bool>,
    cancelled: Mutex<Option<u64>>,
    starts: Mutex<usize>,
    on_busy: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    on_start: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    on_send: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Observer for Probe {
    fn publish(&self, state: State) {
        let busy = state.busy;
        *self.last.lock().unwrap() = Some(state);
        if busy {
            let check = self.on_busy.lock().unwrap().take();
            if let Some(check) = check {
                check();
            }
        }
    }
    fn alert(&self, message: &str, _: bool) {
        self.alerts.lock().unwrap().push(message.into());
    }
    fn save(&self, _: &Preferences) -> Res<()> {
        Ok(())
    }
}

struct Mock(Arc<Probe>);
impl Transport for Mock {
    fn available(&self) -> bool {
        true
    }
    fn start(&self, _: &Preferences) -> Res<()> {
        *self.0.starts.lock().unwrap() += 1;
        let check = self.0.on_start.lock().unwrap().take();
        if let Some(check) = check {
            check();
        }
        *self.0.stopped.lock().unwrap() = false;
        Ok(())
    }
    fn stop(&self) -> Res<()> {
        *self.0.stopped.lock().unwrap() = true;
        Ok(())
    }
    fn peers(&self) -> Res<Vec<Peer>> {
        Ok(self.0.peers.lock().unwrap().clone())
    }
    fn scan(&self) -> Res<()> {
        Ok(())
    }
    fn send(&self, send_id: u64, p: &Peer, files: &[FileGrant]) -> Res<Sent> {
        assert_eq!(files[0].resource, "content://mock/42");
        let on_send = self.0.on_send.lock().unwrap().take();
        if let Some(check) = on_send {
            check();
        }
        if *self.0.cancelled.lock().unwrap() == Some(send_id) {
            return Err("cancelled".into());
        }
        self.0.sends.lock().unwrap().push(p.id.clone());
        Ok(Sent {
            count: 1,
            bytes: 12,
        })
    }
    fn cancel(&self, send_id: u64) -> Res<()> {
        *self.0.cancelled.lock().unwrap() = Some(send_id);
        Ok(())
    }
    fn answer(&self, _: &str, accept: bool) -> Res<()> {
        self.0.decisions.lock().unwrap().push(accept);
        Ok(())
    }
}

fn idle() -> (Core, Arc<Probe>) {
    let probe = Arc::new(Probe::default());
    for id in ["1", "2"] {
        probe.peers.lock().unwrap().push(Peer {
            id: id.into(),
            name: "phone".into(),
            host: format!("192.0.2.{id}"),
            port: 5684,
            kind: PeerKind::Phone,
        });
    }
    let core = Core::new(
        probe.clone(),
        Box::new(Mock(probe.clone())),
        Preferences {
            name: "hello".into(),
            save_dir: "Inbox".into(),
        },
    );
    assert!(!core.snapshot().running);
    assert_eq!(*probe.starts.lock().unwrap(), 0);
    (core, probe)
}

fn pair() -> (Core, Arc<Probe>) {
    let (core, probe) = idle();
    core.set_sharing(true).unwrap();
    core.refresh(false).unwrap();
    core.begin_import()
        .unwrap()
        .add_files(vec![FileGrant::new(
            "42".into(),
            "note.txt".into(),
            12,
            "content://mock/42".into(),
            |_, _| unreachable!(),
        )])
        .unwrap();
    (core, probe)
}
fn send(core: &Core, id: &str) -> Res<()> {
    core.send(core.snapshot().send_id, id.into(), vec!["42".into()])
}
fn offer(id: &str) -> TransferEvent {
    TransferEvent::Offer(Offer {
        offer_id: id.into(),
        name: "sender".into(),
        host: "192.0.2.1".into(),
        count: 1,
        bytes: 12,
        expires_at: now() + 60_000,
    })
}
#[test]
fn file_grants_and_target_are_exact() {
    let (core, p) = pair();
    assert!(send(&core, "").is_err());
    assert!(core
        .send(
            core.snapshot().send_id,
            "2".into(),
            vec!["/etc/passwd".into()]
        )
        .is_err());
    assert!(p.sends.lock().unwrap().is_empty());
    send(&core, "2").unwrap();
    let done = core.snapshot();
    assert_eq!(*p.sends.lock().unwrap(), ["2"]);
    assert!(done.files.is_empty());
    assert_eq!(done.history.len(), 1);
    assert!(send(&core, "2").is_err());
    core.clear_history();
    assert!(core.snapshot().history.is_empty());
}
#[test]
fn no_fallback_and_retry_requires_live_selection() {
    let (core, p) = pair();
    p.peers.lock().unwrap()[1].host = "192.0.2.3".into();
    assert!(send(&core, "2").is_err());
    assert!(!core.snapshot().sending);
    assert_eq!(core.snapshot().files.len(), 1);
    core.refresh(true).unwrap();
    assert!(core.snapshot().peers.is_empty());
    assert!(send(&core, "1").is_err());
    assert!(p.sends.lock().unwrap().is_empty());
}
#[test]
fn offers_are_single_use_and_stop_revokes_consent() {
    let (core, p) = pair();
    core.event(offer("a"));
    assert!(core.snapshot().offer.unwrap().expires_at <= now() + 30_000);
    assert!(core.answer("wrong", true).is_err());
    core.answer("a", true).unwrap();
    assert!(core.answer("a", true).is_err());
    core.event(offer("b"));
    core.event(TransferEvent::OfferClosed {
        offer_id: "a".into(),
    });
    assert!(core.snapshot().offer.is_some());
    core.set_sharing(false).unwrap();
    assert!(core.answer("b", true).is_err());
    assert_eq!(*p.decisions.lock().unwrap(), [true]);
}
#[test]
fn dismissing_the_window_denies_only_the_pending_offer() {
    let (core, probe) = pair();
    core.event(offer("first"));
    core.dismiss("first".into());
    assert!(core.snapshot().offer.is_none());
    assert_eq!(*probe.decisions.lock().unwrap(), [false]);
    core.event(offer("second"));
    core.event(TransferEvent::OfferClosed {
        offer_id: "first".into(),
    });
    assert_eq!(core.snapshot().offer.unwrap().offer_id, "second");
    assert!(core.answer("first", true).is_err());
}
#[test]
fn retiring_a_send_prevents_stale_requests_from_reusing_its_files_or_cancelling_a_retry() {
    let (core, probe) = pair();
    let core = Arc::new(core);
    let first = core.snapshot().send_id;
    let running = Arc::downgrade(&core);
    *probe.on_send.lock().unwrap() = Some(Box::new(move || {
        running.upgrade().unwrap().cancel(first).unwrap();
    }));
    assert!(send(&core, "1").is_err());
    let next = core.snapshot().send_id;
    assert!(next > first);
    assert!(core.send(first, "1".into(), vec!["42".into()]).is_err());

    let running = Arc::downgrade(&core);
    *probe.on_send.lock().unwrap() = Some(Box::new(move || {
        running.upgrade().unwrap().cancel(first).unwrap();
    }));
    send(&core, "2").unwrap();
    assert_eq!(*probe.sends.lock().unwrap(), ["2"]);
    assert!(core.snapshot().send_id > next);
}

#[test]
fn suspended_send_keeps_the_transport_result_and_consumes_only_successful_files() {
    for cancel in [false, true] {
        let (core, probe) = pair();
        let core = Arc::new(core);
        let first = core.snapshot().send_id;
        let running = Arc::downgrade(&core);
        *probe.on_send.lock().unwrap() = Some(Box::new(move || {
            let core = running.upgrade().unwrap();
            if cancel {
                core.cancel(first).unwrap();
            }
            core.suspend();
        }));

        let result = send(&core, "1");
        let state = core.snapshot();
        assert_eq!(result.err().as_deref(), cancel.then_some("cancelled"));
        assert!(!state.running && !state.sending);
        assert_eq!(state.send_id, first + 1);
        assert_eq!(state.files.is_empty(), !cancel);
        assert_eq!(state.history.len(), 1);
        let item = &state.history[0];
        assert_eq!(item.direction, Direction::Send);
        assert_eq!((item.ok, item.count, item.bytes), (!cancel, 1, 12));
        assert_eq!(item.error.as_deref(), cancel.then_some("cancelled"));
        assert!(probe.alerts.lock().unwrap().is_empty());
    }
}

#[test]
fn a_late_success_does_not_discard_a_changed_selection() {
    let (core, probe) = pair();
    let core = Arc::new(core);
    let running = Arc::downgrade(&core);
    *probe.on_send.lock().unwrap() = Some(Box::new(move || {
        let core = running.upgrade().unwrap();
        core.suspend();
        let mut replacement = core.snapshot().files[0].clone();
        replacement.id = "new".into();
        core.begin_import()
            .unwrap()
            .add_files(vec![replacement])
            .unwrap();
    }));
    send(&core, "1").unwrap();
    let state = core.snapshot();
    assert_eq!(state.files[0].id, "new");
    assert!(state.history[0].ok);
}

#[test]
fn a_late_success_cannot_finish_an_active_retry_or_clear_its_progress() {
    use std::{sync::mpsc, thread, time::Duration};

    let (core, probe) = pair();
    let core = Arc::new(core);
    let (started, wait) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let timeout = Duration::from_secs(5);
    *probe.on_send.lock().unwrap() = Some(Box::new(move || {
        started.send(()).unwrap();
        resume.recv_timeout(timeout).unwrap();
    }));
    let running = core.clone();
    let previous = thread::spawn(move || send(&running, "1"));
    wait.recv_timeout(timeout).unwrap();
    core.suspend();
    core.set_sharing(true).unwrap();
    core.refresh(false).unwrap();
    let next = core.snapshot().send_id;
    let running = Arc::downgrade(&core);
    let observer = probe.clone();
    *probe.on_send.lock().unwrap() = Some(Box::new(move || {
        let core = running.upgrade().unwrap();
        core.event(progress(Direction::Send, 5));
        release.send(()).unwrap();
        previous.join().unwrap().unwrap();
        let state = core.snapshot();
        assert!(state.running && state.sending);
        assert_eq!(state.send_id, next);
        assert_eq!(state.send_progress.unwrap().bytes, 5);
        assert_eq!(state.files[0].id, "42");
        assert_eq!(state.history.len(), 1);
        assert!(observer.alerts.lock().unwrap().is_empty());
    }));
    send(&core, "2").unwrap();
    let state = core.snapshot();
    assert_eq!(state.history.len(), 2);
    assert!(state.files.is_empty());
    assert_eq!(probe.alerts.lock().unwrap().len(), 1);
}

#[test]
fn preferences_cannot_change_while_sharing() {
    let (core, _) = pair();
    assert!(core.rename("new").is_err());
    assert!(core
        .change_destination(|| panic!("cannot select while sharing"))
        .is_err());
    core.set_sharing(false).unwrap();
    assert!(core.rename(" ").is_err());
    core.rename(" new ").unwrap();
    assert_eq!(core.snapshot().prefs.name, "new");
    core.change_destination(|| Ok(None)).unwrap();
    assert_eq!(core.snapshot().prefs.save_dir, "Inbox");
    assert!(!serde_json::to_string(&core.snapshot())
        .unwrap()
        .contains("content://"));
}

fn progress(direction: Direction, bytes: u64) -> TransferEvent {
    TransferEvent::Progress(Progress {
        direction,
        name: "phone".into(),
        file: "file.txt".into(),
        bytes,
        total: 12,
        speed: 0.5,
    })
}

#[test]
fn concurrent_transfers_clear_only_their_own_progress() {
    for cancel in [false, true] {
        let (core, probe) = pair();
        let core = Arc::new(core);
        let running = Arc::downgrade(&core);
        *probe.on_send.lock().unwrap() = Some(Box::new(move || {
            let core = running.upgrade().unwrap();
            core.event(progress(Direction::Send, 3));
            core.event(progress(Direction::Recv, 5));
            let both = core.snapshot();
            assert!(both.sending);
            assert_eq!(both.send_progress.unwrap().bytes, 3);
            assert_eq!(both.receive_progress.unwrap().bytes, 5);

            core.event(TransferEvent::ReceiveFailed {
                name: "phone".into(),
                count: 1,
                bytes: 3,
                error: "failed".into(),
            });
            let sending = core.snapshot();
            let partial = &sending.history[0];
            assert!(!partial.ok && partial.direction == Direction::Recv);
            assert_eq!((partial.count, partial.bytes), (1, 3));
            assert_eq!(partial.error.as_deref(), Some("failed"));
            assert_eq!(sending.send_progress.unwrap().bytes, 3);
            assert!(sending.receive_progress.is_none());

            core.event(progress(Direction::Recv, 2));
            core.event(progress(Direction::Send, 6));
            if cancel {
                core.cancel(core.snapshot().send_id).unwrap();
            }
        }));

        assert_eq!(send(&core, "1").is_err(), cancel);
        let receiving = core.snapshot();
        assert!(!receiving.sending && receiving.send_progress.is_none());
        assert_eq!(receiving.receive_progress.unwrap().bytes, 2);
        core.event(progress(Direction::Send, 8));
        assert!(core.snapshot().send_progress.is_none());
        core.event(TransferEvent::Received {
            name: "phone".into(),
            count: 1,
            bytes: 12,
        });
        assert!(core.snapshot().receive_progress.is_none());
    }
}

#[test]
fn stopped_receiver_reports_saved_files_without_touching_new_progress() {
    let (core, _) = pair();
    core.suspend();
    core.set_sharing(true).unwrap();
    core.event(progress(Direction::Recv, 8));
    core.event(TransferEvent::SavedAfterStop {
        name: "old".into(),
        count: 2,
        bytes: 4,
        error: Some("interrupted".into()),
    });
    let state = core.snapshot();
    assert_eq!(state.receive_progress.unwrap().bytes, 8);
    assert_eq!(state.history[0].name, "old");
    assert!(!state.history[0].ok);
    assert_eq!((state.history[0].count, state.history[0].bytes), (2, 4));
}

#[test]
fn only_an_explicit_start_can_enable_sharing() {
    let (core, probe) = idle();
    core.set_sharing(false).unwrap();
    core.refresh(false).unwrap();
    assert_eq!(*probe.starts.lock().unwrap(), 0);
    core.set_sharing(true).unwrap();
    core.set_sharing(true).unwrap();
    assert!(core.snapshot().running);
    core.event(TransferEvent::Disconnected);
    core.set_sharing(false).unwrap();
    core.set_sharing(false).unwrap();
    assert_eq!(*probe.starts.lock().unwrap(), 1);
    assert!(!core.snapshot().running);
}

#[test]
fn exit_revokes_consent_and_prevents_restarting_the_old_session() {
    let (core, probe) = pair();
    core.event(offer("pending"));
    core.event(progress(Direction::Recv, 6));
    core.shutdown();
    let state = core.snapshot();
    assert!(!state.available && !state.running && !state.busy);
    assert!(state.actions().locked && state.peers.is_empty());
    assert!(state.offer.is_none() && state.receive_progress.is_none());
    assert!(core.answer("pending", true).is_err());
    assert!(core.set_sharing(true).is_err());
    assert_eq!(*probe.starts.lock().unwrap(), 1);
    assert!(*probe.stopped.lock().unwrap());
}

#[test]
fn exit_after_a_busy_notification_prevents_the_queued_start() {
    let (core, probe) = idle();
    let core = Arc::new(core);
    let handle = Arc::downgrade(&core);
    *probe.on_busy.lock().unwrap() = Some(Box::new(move || handle.upgrade().unwrap().shutdown()));
    assert!(core.set_sharing(true).is_err());
    assert_eq!(*probe.starts.lock().unwrap(), 0);
    assert!(!core.snapshot().running);
}

#[test]
fn exit_waits_for_a_start_already_inside_the_transport_then_stops_it() {
    use std::{
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    let (core, probe) = idle();
    let core = Arc::new(core);
    let (entered, wait) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let timeout = Duration::from_secs(5);
    *probe.on_start.lock().unwrap() = Some(Box::new(move || {
        entered.send(()).unwrap();
        resume.recv_timeout(timeout).unwrap();
    }));
    let starter = core.clone();
    let start = thread::spawn(move || starter.set_sharing(true));
    wait.recv_timeout(timeout).unwrap();
    let exiting = core.clone();
    let exit = thread::spawn(move || exiting.shutdown());
    let deadline = Instant::now() + timeout;
    while core.snapshot().available {
        assert!(Instant::now() < deadline, "shutdown did not revoke consent");
        thread::yield_now();
    }
    release.send(()).unwrap();
    assert!(start.join().unwrap().is_err());
    exit.join().unwrap();
    assert!(*probe.stopped.lock().unwrap());
    assert!(!core.snapshot().running);
    assert!(core.set_sharing(true).is_err());
}

#[test]
fn suspending_revokes_offers_and_publishes_a_stopped_session() {
    let (core, probe) = pair();
    core.event(TransferEvent::Received {
        name: "sender".into(),
        count: 1,
        bytes: 12,
    });
    core.event(offer("pending"));
    core.event(progress(Direction::Recv, 1));
    let before = core.snapshot();
    assert!(before.running && before.offer.is_some() && before.receive_progress.is_some());
    assert!(!before.peers.is_empty());

    core.suspend();

    assert!(*probe.stopped.lock().unwrap());
    let state = probe.last.lock().unwrap().take().unwrap();
    assert!(!state.running && !state.sending);
    assert!(state.offer.is_none() && state.peers.is_empty());
    assert!(state.send_progress.is_none() && state.receive_progress.is_none());
    assert_eq!(state.files[0].id, "42");
    assert_eq!(state.history.len(), 1);
    assert!(state.revision > before.revision);
    assert!(core.answer("pending", true).is_err());
    assert!(probe.decisions.lock().unwrap().is_empty());
    core.suspend();
    assert_eq!(core.snapshot().revision, state.revision);
}

#[test]
fn sending_locks_manual_stop_but_releases_it_on_completion() {
    let (core, probe) = pair();
    let core = Arc::new(core);
    assert!(core.snapshot().actions().can_send);
    let running = Arc::downgrade(&core);
    *probe.on_send.lock().unwrap() = Some(Box::new(move || {
        let core = running.upgrade().unwrap();
        let actions = core.snapshot().actions();
        assert!(actions.locked && !actions.can_send && !actions.can_scan);
        assert!(core.set_sharing(false).is_err());
        assert!(core.begin_import().is_err());
        assert!(core.snapshot().running);
        assert!(core.edit_local(|_| panic!("locked")).is_err());
    }));
    send(&core, "1").unwrap();
    assert!(!*probe.stopped.lock().unwrap());
    let actions = core.snapshot().actions();
    assert!(!actions.locked && actions.can_scan && !actions.can_send);
    core.set_sharing(false).unwrap();
    assert!(core.snapshot().actions().can_configure);
}

#[test]
fn reselecting_renews_the_grant_without_reordering_or_accepting_stale_file_ids() {
    let (core, probe) = pair();
    let mut renewed = core.snapshot().files[0].clone();
    let mut second = renewed.clone();
    second.id = "other".into();
    second.resource = "content://mock/other".into();
    renewed.id = "renewed".into();
    renewed.size = 15;
    core.begin_import()
        .unwrap()
        .add_files(vec![second, renewed])
        .unwrap();
    let state = core.snapshot();
    assert_eq!(state.files.len(), 2);
    assert_eq!(state.files[0].id, "renewed");
    assert_eq!(state.files[0].size, 15);
    assert_eq!(state.files[1].id, "other");
    assert!(core
        .send(state.send_id, "1".into(), vec!["42".into(), "other".into()])
        .is_err());
    assert!(probe.sends.lock().unwrap().is_empty());
}

#[test]
fn invalid_names_reject_the_whole_batch_before_queueing() {
    let (core, _) = pair();
    core.clear_files();
    let file = |name: &str| {
        FileGrant::new(
            name.to_owned(),
            name.to_owned(),
            1,
            name.to_owned(),
            |_, _| unreachable!(),
        )
    };
    assert!(core
        .begin_import()
        .unwrap()
        .add_files(vec![file("valid"), file(&"文".repeat(86))])
        .is_err());
    assert!(core.snapshot().files.is_empty());
}

#[test]
fn imports_finishing_during_startup_survive_the_transition() {
    let (core, probe) = idle();
    let core = Arc::new(core);
    let handle = Arc::downgrade(&core);
    *probe.on_start.lock().unwrap() = Some(Box::new(move || {
        let core = handle.upgrade().unwrap();
        assert!(core.snapshot().busy);
        let import = core.begin_import().unwrap();
        import
            .add_files(vec![FileGrant::new(
                "new".into(),
                "已选择.txt".into(),
                5,
                "local".into(),
                |_, _| unreachable!(),
            )])
            .unwrap();
    }));
    core.set_sharing(true).unwrap();
    let state = core.snapshot();
    assert!(state.running && !state.busy && state.actions().can_send);
    assert_eq!(state.pending_imports, 0);
    assert_eq!(state.files[0].name, "已选择.txt");
    assert!(probe.sends.lock().unwrap().is_empty());
}

#[test]
fn overlapping_imports_block_partial_sends_and_edits_but_not_a_manual_stop() {
    let (core, probe) = pair();
    let first = core.begin_import().unwrap();
    let second = core.begin_import().unwrap();
    assert_eq!(core.snapshot().pending_imports, 2);
    assert!(!core.snapshot().actions().can_send);
    core.clear_files();
    core.remove("42");
    assert_eq!(core.snapshot().files.len(), 1);
    assert!(send(&core, "1").is_err());
    drop(first);
    assert_eq!(core.snapshot().pending_imports, 1);
    assert!(send(&core, "1").is_err());
    assert!(probe.sends.lock().unwrap().is_empty());
    core.set_sharing(false).unwrap();
    assert!(*probe.stopped.lock().unwrap());
    let mut added = core.snapshot().files[0].clone();
    added.id = "new".into();
    added.resource = "another".into();
    second.add_files(vec![added]).unwrap();
    drop(second);
    let state = core.snapshot();
    assert!(!state.running && !state.sending);
    assert_eq!(state.pending_imports, 0);
    assert_eq!(state.files.len(), 2);
    core.set_sharing(true).unwrap();
    core.refresh(false).unwrap();
    assert!(core.snapshot().actions().can_send);
    assert!(send(&core, "1").is_err(), "stale list was accepted");
    assert!(probe.sends.lock().unwrap().is_empty());
}

#[test]
fn shutdown_invalidates_unfinished_imports_without_notifying_a_closed_window() {
    let (core, probe) = pair();
    let import = core.begin_import().unwrap();
    core.shutdown();
    *probe.last.lock().unwrap() = None;
    assert!(import.add_files(core.snapshot().files).is_err());
    drop(import);
    assert!(core.begin_import().is_err());
    assert_eq!(core.snapshot().pending_imports, 0);
    assert!(probe.last.lock().unwrap().is_none());
}
