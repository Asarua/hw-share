//! The same core runs with a fake mobile host, with no filesystem, network or GUI.
use crate::{core::Core, model::*};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Probe {
    peers: Mutex<Vec<Peer>>,
    sends: Mutex<Vec<String>>,
    decisions: Mutex<Vec<bool>>,
}

impl Host for Arc<Probe> {
    fn publish(&self, _: Snapshot) {}
    fn alert(&self, _: &str, _: bool) {}
    fn reveal(&self) {}
    fn pick(&self) -> Res<Vec<FileGrant>> {
        Ok(vec![FileGrant {
            _lease: None,
            id: "42".into(),
            name: "note.txt".into(),
            size: 12,
            resource: "content://mock/42".into(),
        }])
    }
    fn folder(&self) -> Res<Option<String>> {
        Ok(None)
    }
    fn open(&self, _: &str) -> Res<()> {
        Ok(())
    }
    fn save(&self, _: &Preferences, _: &Preferences) -> Res<()> {
        Ok(())
    }
}

impl Transport for Arc<Probe> {
    fn available(&self) -> bool {
        true
    }
    fn start(&self, _: &Preferences) -> Res<()> {
        Ok(())
    }
    fn stop(&self) -> Res<()> {
        Ok(())
    }
    fn peers(&self) -> Res<Vec<Peer>> {
        Ok(self.peers.lock().unwrap().clone())
    }
    fn scan(&self) -> Res<()> {
        Ok(())
    }
    fn send(&self, p: &Peer, files: &[FileGrant]) -> Res<Sent> {
        assert_eq!(files[0].resource, "content://mock/42");
        self.sends.lock().unwrap().push(p.id.clone());
        Ok(Sent {
            count: 1,
            bytes: 12,
        })
    }
    fn cancel(&self) -> Res<()> {
        Ok(())
    }
    fn answer(&self, _: &str, accept: bool) -> Res<()> {
        self.decisions.lock().unwrap().push(accept);
        Ok(())
    }
}

fn pair() -> (Core, Arc<Probe>) {
    let probe = Arc::new(Probe::default());
    for id in ["1", "2"] {
        probe.peers.lock().unwrap().push(Peer {
            id: id.into(),
            name: "phone".into(),
            host: format!("192.0.2.{id}"),
            port: 5684,
            kind: "phone".into(),
        });
    }
    let core = Core::new(
        Box::new(probe.clone()),
        Box::new(probe.clone()),
        Preferences {
            name: "hello".into(),
            save_dir: "Inbox".into(),
            tray: false,
        },
        "android",
        true,
        false,
    );
    assert!(!core.snapshot().running);
    core.request(Action::Toggle).unwrap();
    core.request(Action::Peers).unwrap();
    core.request(Action::Pick).unwrap();
    (core, probe)
}
fn send(id: &str) -> Action {
    Action::Send {
        peer_id: id.into(),
        file_ids: vec!["42".into()],
    }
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
    assert!(core.request(send("")).is_err());
    assert!(core
        .request(Action::Send {
            peer_id: "2".into(),
            file_ids: vec!["/etc/passwd".into()]
        })
        .is_err());
    assert!(p.sends.lock().unwrap().is_empty());
    let done = core.request(send("2")).unwrap();
    assert_eq!(*p.sends.lock().unwrap(), ["2"]);
    assert!(done.files.is_empty());
    assert_eq!(done.history.len(), 1);
    assert!(core.request(send("2")).is_err());
    assert!(core
        .request(Action::ClearHistory)
        .unwrap()
        .history
        .is_empty());
}
#[test]
fn no_fallback_and_retry_requires_live_selection() {
    let (core, p) = pair();
    p.peers.lock().unwrap()[1].host = "192.0.2.3".into();
    assert!(core.request(send("2")).is_err());
    assert!(!core.snapshot().sending);
    assert_eq!(core.snapshot().files.len(), 1);
    assert!(core.request(Action::Scan).unwrap().peers.is_empty());
    assert!(core.request(send("1")).is_err());
    assert!(p.sends.lock().unwrap().is_empty());
}
#[test]
fn offers_are_single_use_and_stop_revokes_consent() {
    let (core, p) = pair();
    core.event(offer("a"));
    assert!(core.snapshot().offer.unwrap().expires_at <= now() + 30_000);
    let answer = |id: &str| Action::Answer {
        offer_id: id.into(),
        accept: true,
    };
    assert!(core.request(answer("wrong")).is_err());
    core.request(answer("a")).unwrap();
    assert!(core.request(answer("a")).is_err());
    core.event(offer("b"));
    core.event(TransferEvent::OfferClosed {
        offer_id: "a".into(),
    });
    assert!(core.snapshot().offer.is_some());
    core.request(Action::Toggle).unwrap();
    assert!(core.request(answer("b")).is_err());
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
    assert!(core
        .request(Action::Answer {
            offer_id: "first".into(),
            accept: true
        })
        .is_err());
}
#[test]
fn no_desktop_assumptions_or_raw_files_in_ipc() {
    let (core, _) = pair();
    assert!(core.request(Action::SetTray { enabled: true }).is_err());
    assert!(core
        .request(Action::SaveName { name: "new".into() })
        .is_err());
    core.request(Action::Toggle).unwrap();
    assert_eq!(
        core.request(Action::SaveName { name: "new".into() })
            .unwrap()
            .prefs
            .name,
        "new"
    );
    assert!(serde_json::from_str::<Action>(
        r#"{"op":"send","files":["arbitrary"],"peerId":"2","fileIds":[]}"#
    )
    .is_err());
    assert!(!serde_json::to_string(&core.snapshot())
        .unwrap()
        .contains("content://"));
}
