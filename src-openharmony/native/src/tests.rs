use super::Session;
use hw_share_contracts::ipc::ErrorCode;
use serde_json::{json, Value};
use std::{
    fs,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

fn call(session: &Session, request: Value) -> Value {
    serde_json::from_str(&session.call(session.generation(), &request.to_string())).unwrap()
}

fn assert_error(reply: Value, code: ErrorCode) {
    assert!(reply.get("data").is_none(), "{reply}");
    assert_eq!(reply["error"]["code"], json!(code), "{reply}");
    assert!(
        reply["error"]["message"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "{reply}"
    );
}

fn snapshot(session: &Session) -> Value {
    call(session, json!({"op":"request","action":{"op":"snapshot"}}))["data"].take()
}

#[test]
fn mobile_settings_do_not_disclose_private_directories_or_enable_sharing() {
    let dir = tempfile::tempdir().unwrap();
    let open = || Session::new(dir.path(), dir.path()).unwrap();
    let session = open();
    let initial = snapshot(&session);
    assert_eq!(initial["platform"], "openharmony");
    assert_eq!(initial["mobile"], true);
    assert_eq!(initial["traySupported"], false);
    assert_eq!(
        initial["capabilities"],
        json!({
            "inbox":true, "autostart":false, "folders":false, "dragDrop":false, "windowControls":false
        })
    );
    assert_eq!(initial["saveDir"], "");
    assert_eq!(initial["running"], false);
    assert_eq!(initial["available"], true);
    assert_eq!(session.drain(), "[]");
    for name in ["first", "second"] {
        let response = call(
            &session,
            json!({"op":"request","action":{"op":"saveName","name":name}}),
        );
        assert_eq!(response["data"]["name"], name);
    }
    let updates: Value = serde_json::from_str(&session.drain()).unwrap();
    assert_eq!(updates.as_array().unwrap().len(), 1);
    assert_eq!(updates[0]["type"], "state");
    assert_eq!(updates[0]["data"]["name"], "second");
    assert_eq!(updates[0]["data"]["saveDir"], "");
    assert_eq!(session.drain(), "[]");
    assert_eq!(snapshot(&open())["name"], "second");
}

#[test]
fn background_revokes_queued_actions_and_resume_never_starts_sharing() {
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(dir.path(), dir.path()).unwrap();
    let before = session.generation();
    session.foreground(false);
    let while_inactive = session.generation();
    assert_eq!(session.drain(), "[]");
    assert_error(
        call(&session, json!({"op":"listInbox"})),
        ErrorCode::Inactive,
    );
    session.foreground(true);
    for generation in [before, while_inactive] {
        let response = session.call(
            generation,
            r#"{"op":"request","action":{"op":"setSharing","enabled":true}}"#,
        );
        assert_error(
            serde_json::from_str(&response).unwrap(),
            ErrorCode::Inactive,
        );
    }
    assert_eq!(snapshot(&session)["running"], false);
    assert!(session.drain().contains("state"));
}

#[test]
fn invalid_requests_cannot_grant_privileged_paths_or_desktop_features() {
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(dir.path(), dir.path()).unwrap();
    for invalid in [
        json!({"op":"request","action":{"op":"pick"}}),
        json!({"op":"request","action":{"op":"export","id":"fake"}}),
        json!({"op":"request","action":{"op":"setTray","enabled":true}}),
        json!({"op":"request","action":{"op":"openFolder"}}),
        json!({"op":"request","action":{"op":"chooseFolder"}}),
        json!({"op":"exportName","id":"../file"}),
        json!({"op":"export","id":"foo","fd":-1}),
    ] {
        assert_error(call(&session, invalid), ErrorCode::OperationFailed);
    }
    for invalid in [
        json!({"op":"request","action":{"op":"import","files":[{"fd":3,"name":"test"}]}}),
        json!({"op":"request","action":{"op":"export","id":"fake","fd":3}}),
        json!({"op":"request","action":{"op":"snapshot"},"fd":3}),
        json!({"op":"listInbox","path":"file:///private"}),
        json!({"op":"import","files":[{"fd":3,"name":"test","path":"file:///private"}]}),
        json!({"op":"import","files":[{"path":"/etc/hosts","name":"test"}]}),
        json!({"op":"import","files":[]}),
    ] {
        assert_error(call(&session, invalid), ErrorCode::InvalidRequest);
    }
    assert_error(
        call(
            &session,
            json!({"op":"import","files":[{"fd":-1,"name":"test"}]}),
        ),
        ErrorCode::Forbidden,
    );
    assert_eq!(snapshot(&session)["files"], json!([]));
}

#[test]
fn export_uses_a_current_inbox_grant() {
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(dir.path(), dir.path()).unwrap();
    let path = dir.path().join("Inbox").join("hello.txt");
    fs::write(&path, b"hello").unwrap();
    let list = call(&session, json!({"op":"listInbox"}));
    let id = &list["data"][0]["id"];
    assert!(id.is_string());
    let name = json!({"op":"exportName","id":id});
    assert_eq!(call(&session, name.clone())["data"], "hello.txt");
    let cancel = json!({"op":"cancelExport","id":id});
    assert_eq!(call(&session, cancel.clone())["data"], snapshot(&session));
    let save = json!({"op":"export","id":id,"fd":-1});
    // No pending grant: reject before attempting to open an invalid descriptor.
    assert_error(call(&session, save.clone()), ErrorCode::OperationFailed);
    assert_eq!(call(&session, name.clone())["data"], "hello.txt");
    session.foreground(false);
    assert_error(call(&session, cancel), ErrorCode::Inactive);
    session.foreground(true);
    assert_error(call(&session, save), ErrorCode::OperationFailed);
    fs::write(&path, b"replacement").unwrap();
    assert_error(call(&session, name), ErrorCode::OperationFailed);
}

#[cfg(unix)]
#[test]
fn picker_descriptors_are_borrowed_and_batch_imports_roll_back() {
    use std::os::fd::AsRawFd;
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(dir.path(), dir.path()).unwrap();
    let path = dir.path().join("Inbox").join("file.txt");
    fs::write(&path, b"payload").unwrap();
    let file = fs::File::options()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let fd = file.as_raw_fd();
    let grant = json!({"name":"file.txt","fd":fd});
    let response = call(
        &session,
        json!({"op":"import","files":[grant,{"name":"bad","fd":-1}]}),
    );
    assert_error(response, ErrorCode::Forbidden);
    let count = || fs::read_dir(dir.path().join("outgoing")).unwrap().count();
    assert_eq!(count(), 0);
    let input = fs::File::open(&path).unwrap();
    let response = call(
        &session,
        json!({"op":"import","files":[{"name":"file.txt","fd":input.as_raw_fd()}]}),
    );
    assert_eq!(
        response["data"]["files"],
        json!([{"name":"file.txt","id":"2","size":7}])
    );
    assert_eq!(input.metadata().unwrap().len(), 7);
    assert_eq!(count(), 1);
    call(
        &session,
        json!({"op":"request","action":{"op":"clearFiles"}}),
    );
    assert_eq!(count(), 0);
}

#[cfg(unix)]
#[test]
fn export_survives_a_refresh_but_rejects_aliases_replays_and_changed_sources() {
    use std::os::fd::AsRawFd;
    let dir = tempfile::tempdir().unwrap();
    let session = Session::new(dir.path(), dir.path()).unwrap();
    let path = dir.path().join("Inbox").join("file.txt");
    fs::write(&path, b"payload").unwrap();
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    let fd = file.as_raw_fd();
    let list = call(&session, json!({"op":"listInbox"}));
    let id = &list["data"][0]["id"];
    let prepare = json!({"op":"exportName","id":id});
    assert_eq!(call(&session, prepare.clone())["data"], "file.txt");
    assert_error(
        call(&session, json!({"op":"export","id":id,"fd":fd})),
        ErrorCode::OperationFailed,
    );
    assert_eq!(fs::read(&path).unwrap(), b"payload");
    let output = dir.path().join("out.txt");
    fs::write(&output, b"old contents").unwrap();
    let handle = fs::OpenOptions::new().write(true).open(&output).unwrap();
    let save = json!({"op":"export","id":id,"fd":handle.as_raw_fd()});
    assert_eq!(call(&session, prepare.clone())["data"], "file.txt");
    // A picker can temporarily hide the app. Refreshing revokes the list ID
    // but the source for this single pending export is still the original.
    session.foreground(false);
    session.foreground(true);
    let refreshed = call(&session, json!({"op":"listInbox"}));
    assert_ne!(refreshed["data"][0]["id"], *id);
    assert!(call(&session, save.clone())["data"].is_object());
    assert_error(call(&session, save), ErrorCode::OperationFailed);
    assert_error(call(&session, prepare), ErrorCode::OperationFailed);
    assert_eq!(handle.metadata().unwrap().len(), 7);
    assert_eq!(fs::read(&output).unwrap(), b"payload");
    let events: Vec<Value> = serde_json::from_str(&session.drain()).unwrap();
    assert_eq!(events.iter().filter(|e| e["type"] == "notice").count(), 1);

    let id = &refreshed["data"][0]["id"];
    assert_eq!(
        call(&session, json!({"op":"exportName","id":id}))["data"],
        "file.txt"
    );
    fs::write(&path, b"replacement").unwrap();
    assert_error(
        call(
            &session,
            json!({"op":"export","id":id,"fd":handle.as_raw_fd()}),
        ),
        ErrorCode::OperationFailed,
    );
    assert_eq!(fs::read(&output).unwrap(), b"payload");
    assert_eq!(session.drain(), "[]");
}

#[test]
fn changes_wake_once_per_batch_and_detach_across_suspend() {
    let dir = tempfile::tempdir().unwrap();
    let app = Session::new(dir.path(), dir.path()).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let subscribe = || {
        let calls = calls.clone();
        app.subscribe(move || {
            calls.fetch_add(1, Ordering::Relaxed);
            true
        })
    };
    let rename = |name: &str| {
        let response = call(
            &app,
            json!({"op":"request","action":{"op":"saveName","name":name}}),
        );
        assert_eq!(response["data"]["name"], name);
    };
    subscribe().unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    rename("one");
    rename("two");
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let batch: Value = serde_json::from_str(&app.drain()).unwrap();
    assert_eq!(batch[0]["data"]["name"], "two");
    assert_eq!(batch.as_array().unwrap().len(), 1);
    rename("three");
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    app.unsubscribe();
    rename("four");
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    subscribe().unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    app.foreground(false);
    assert!(subscribe().is_err());
    assert_eq!(app.drain(), "[]");
    app.foreground(true);
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    subscribe().unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 4);
    assert!(app.drain().contains("four"));
    assert_eq!(app.drain(), "[]");
}

#[test]
fn a_failed_enqueue_is_rearmed_on_the_next_change() {
    let dir = tempfile::tempdir().unwrap();
    let app = Session::new(dir.path(), dir.path()).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    app.subscribe(move || count.fetch_add(1, Ordering::Relaxed) > 0)
        .unwrap();
    let msg = json!({"op":"request","action":{"op":"clearHistory"}});
    for _ in 0..3 {
        call(&app, msg.clone());
    }
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    let batch: Value = serde_json::from_str(&app.drain()).unwrap();
    assert_eq!(batch.as_array().unwrap().len(), 1);
    assert_eq!(batch[0]["data"]["revision"], 3);
}
