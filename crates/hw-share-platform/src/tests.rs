use super::*;
use serde_json::json;
use std::{fs, path::Path, sync::Mutex};

struct TestView;
impl View for TestView {
    fn publish(&self, _: Snapshot) {}
    fn alert(&self, _: &str, _: bool) {}
}

struct Offline;
impl Transport for Offline {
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
        Ok(Vec::new())
    }
    fn scan(&self) -> Res<()> {
        unreachable!()
    }
    fn send(&self, _: u64, _: &Peer, _: &[FileGrant]) -> Res<Sent> {
        unreachable!()
    }
    fn cancel(&self, _: u64) -> Res<()> {
        unreachable!()
    }
    fn answer(&self, _: &str, _: bool) -> Res<()> {
        unreachable!()
    }
}

fn session(dir: &Path, platform: Platform, capabilities: Capabilities) -> Session {
    Session::new(
        Environment {
            config: dir.join("preferences.json"),
            default_dir: dir.join("Inbox"),
            product: "Test".to_owned(),
            platform,
        },
        Box::new(TestView),
        capabilities,
        Box::new(Offline),
    )
}

#[test]
fn missing_capabilities_cannot_mutate_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let app = session(dir.path(), Platform::Android, Capabilities::default());
    for action in [
        Action::Pick {},
        Action::OpenFolder {},
        Action::ChooseFolder {},
        Action::SetTray { enabled: true },
        Action::Export { id: "fake".into() },
    ] {
        assert!(app.request(action).is_err());
    }
    assert!(app.list_inbox().is_err());
    let public = serde_json::to_value(app.snapshot()).unwrap();
    assert_eq!(public["revision"], 0);
    assert_eq!(public["saveDir"], "");
    assert_eq!(public["traySupported"], false);
    assert_eq!(app.snapshot().capabilities, UiCapabilities::default());
    assert!(app.core.snapshot().prefs.save_dir.ends_with("Inbox"));
    assert!(!dir.path().join("preferences.json").exists());
}

#[test]
fn legacy_settings_are_preserved_while_switching_tray_during_sharing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    let legacy = json!({"name":"Existing", "saveDir":dir.path(), "tray":false});
    fs::write(&path, legacy.to_string()).unwrap();
    let app = session(
        dir.path(),
        Platform::Windows,
        Capabilities {
            tray: Some(Box::new(|_| Ok(()))),
            ..Default::default()
        },
    );
    let initial = app.snapshot();
    assert_eq!(initial.state.prefs.name, "Existing");
    assert!(initial.tray_supported && !initial.tray);
    app.request(Action::SetSharing { enabled: true }).unwrap();
    let saved = app.request(Action::SetTray { enabled: true }).unwrap();
    assert!(saved.tray && saved.state.running && !saved.state.busy);
    assert!(app
        .request(Action::SaveName {
            name: "Ignored".into()
        })
        .is_err());
    let mut expected = legacy;
    expected["tray"] = true.into();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap()).unwrap(),
        expected
    );
}

#[test]
fn login_and_relaunch_do_not_restore_sharing_even_from_old_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    let old = json!({"name":"Book", "saveDir":dir.path(), "tray":true, "running":true});
    fs::write(&path, old.to_string()).unwrap();
    let launch = || {
        session(
            dir.path(),
            Platform::Windows,
            Capabilities {
                autostart: Some(Box::new(|_| Ok(true))),
                tray: Some(Box::new(|_| Ok(()))),
                ..Default::default()
            },
        )
    };
    let app = launch();
    assert!(app.autostart(None).unwrap());
    let initial = app.request(Action::Snapshot {}).unwrap();
    assert!(initial.tray && !initial.state.running);
    assert_eq!(initial.state.prefs.name, "Book");
    assert!(!app.request(Action::Peers {}).unwrap().state.running);
    app.request(Action::SetSharing { enabled: true }).unwrap();
    assert!(
        app.request(Action::SetTray { enabled: false })
            .unwrap()
            .state
            .running
    );
    app.core.shutdown();
    let persisted: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(persisted.get("running").is_none());
    let next = launch();
    assert!(next.autostart(Some(true)).unwrap());
    let snapshot = next.snapshot();
    assert!(!snapshot.tray && !snapshot.state.running && !snapshot.actions.can_scan);
    assert!(
        next.request(Action::SetSharing { enabled: true })
            .unwrap()
            .state
            .running
    );
    next.core.shutdown();
}

#[test]
fn failed_persistence_rolls_back_tray_and_core_settings() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("preferences.json")).unwrap();
    let changes = Arc::new(Mutex::new(Vec::new()));
    let sink = changes.clone();
    let app = session(
        dir.path(),
        Platform::Linux,
        Capabilities {
            tray: Some(Box::new(move |enabled| {
                sink.lock().unwrap().push(enabled);
                Ok(())
            })),
            ..Default::default()
        },
    );
    assert!(app.request(Action::SetTray { enabled: false }).is_err());
    assert_eq!(*changes.lock().unwrap(), [false, true]);
    assert!(app
        .request(Action::SaveName { name: "New".into() })
        .is_err());
    let saved = app.snapshot();
    assert!(saved.tray && !saved.state.busy);
    assert_eq!(saved.state.prefs.name, "Test 电脑");
}

#[test]
fn ui_services_follow_native_registration_independently_of_layout() {
    struct Folders;
    impl FolderAccess for Folders {
        fn choose(&self) -> Res<Option<String>> {
            Ok(None)
        }
        fn open(&self, _: &str) -> Res<()> {
            Ok(())
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let desktop = session(
        dir.path(),
        Platform::Linux,
        Capabilities {
            autostart: Some(Box::new(|enabled| Ok(enabled.unwrap_or(false)))),
            drag_drop: true,
            window_controls: true,
            folders: Some(Box::new(Folders)),
            ..Default::default()
        },
    );
    let state = desktop.request(Action::Snapshot {}).unwrap();
    assert_eq!(
        state.capabilities,
        UiCapabilities {
            autostart: true,
            inbox: false,
            folders: true,
            drag_drop: true,
            window_controls: true,
        }
    );
    assert!(desktop.drag_drop_enabled());
    assert!(desktop.autostart(Some(true)).unwrap());
    assert!(!desktop.autostart(None).unwrap());
    assert!(!state.tray_supported);
    assert!(state.state.prefs.save_dir.ends_with("Inbox"));
    let limited = session(
        dir.path(),
        Platform::Linux,
        Capabilities {
            inbox: Some(Arc::new(Inbox::new(dir.path().join("Inbox")))),
            ..Default::default()
        },
    );
    let state = limited.request(Action::Snapshot {}).unwrap();
    assert!(!state.mobile);
    assert!(!limited.drag_drop_enabled());
    assert_eq!(
        limited.autostart(Some(true)).unwrap_err().code,
        ErrorCode::Unsupported
    );
    assert_eq!(
        state.capabilities,
        UiCapabilities {
            inbox: true,
            ..Default::default()
        }
    );
    assert!(state.state.prefs.save_dir.is_empty());
    assert!(limited.request(Action::OpenFolder {}).is_err());
}

#[test]
fn invalid_saved_name_preserves_other_preferences() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("custom");
    let path = tmp.path().join("preferences.json");
    for name in ["a\nb", &"文".repeat(33), "  "] {
        fs::write(
            &path,
            json!({"name": name, "saveDir": dir, "tray": false}).to_string(),
        )
        .unwrap();
        let loaded = preferences::load(&path, tmp.path().to_owned(), true, "Test", false);
        assert_eq!(loaded.prefs.name, "Test 电脑");
        assert_eq!(Path::new(&loaded.prefs.save_dir), dir);
        assert!(!loaded.tray);
    }
}

#[test]
fn only_a_completed_export_emits_a_notice() {
    struct Notices(Arc<Mutex<Vec<String>>>);
    impl View for Notices {
        fn publish(&self, _: Snapshot) {}
        fn alert(&self, message: &str, error: bool) {
            assert!(!error);
            self.0.lock().unwrap().push(message.to_owned());
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Inbox");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("hello.txt"), b"hello").unwrap();
    let notices = Arc::new(Mutex::new(Vec::new()));
    let app = Session::new(
        Environment {
            config: dir.path().join("preferences.json"),
            default_dir: folder.clone(),
            product: "Test".into(),
            platform: Platform::Android,
        },
        Box::new(Notices(notices.clone())),
        Capabilities {
            inbox: Some(Arc::new(Inbox::new(folder))),
            export: Some(Box::new(|_, _| Ok(false))),
            ..Default::default()
        },
        Box::new(Offline),
    );
    let id = app.list_inbox().unwrap().remove(0).id;
    let grant = app.prepare_export(&id).unwrap();
    app.request(Action::Export { id }).unwrap();
    assert!(notices.lock().unwrap().is_empty());
    app.list_inbox().unwrap();
    app.export(grant, |name, source| {
        assert_eq!(name, "hello.txt");
        assert_eq!(std::io::read_to_string(source).unwrap(), "hello");
        Ok(true)
    })
    .unwrap();
    assert_eq!(*notices.lock().unwrap(), ["文件已另存。"]);
}

#[test]
fn native_picker_reserves_the_selection_and_releases_it_on_failure_or_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new_cyclic(|weak: &std::sync::Weak<Session>| {
        let handle = weak.clone();
        let fail = AtomicBool::new(true);
        session(
            dir.path(),
            Platform::Windows,
            Capabilities {
                pick: Some(Box::new(move || {
                    let app = handle.upgrade().unwrap();
                    let during = app.snapshot();
                    assert_eq!(during.state.pending_imports, 1);
                    assert!(!during.actions.can_send && !during.actions.locked);
                    if fail.swap(false, Ordering::Relaxed) {
                        return Err("cancelled".into());
                    }
                    Ok(Vec::new())
                })),
                ..Default::default()
            },
        )
    });
    app.core
        .begin_import()
        .unwrap()
        .add_files(vec![FileGrant::new(
            "first".into(),
            "original.txt".into(),
            7,
            "local".into(),
            |_, _| unreachable!(),
        )])
        .unwrap();
    app.core.set_sharing(true).unwrap();
    assert!(app.request(Action::Pick {}).is_err());
    assert!(app.snapshot().actions.can_send);
    let cancelled = app.request(Action::Pick {}).unwrap();
    assert!(cancelled.actions.can_send);
    assert_eq!(cancelled.state.pending_imports, 0);
    assert_eq!(cancelled.state.files.len(), 1);
}
