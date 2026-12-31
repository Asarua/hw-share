use super::*;
use serde_json::{from_value, json, to_value};

#[test]
fn actions_accept_only_the_public_field_names() {
    let send = json!({"op":"send", "sendId":1, "peerId":"peer", "fileIds":["file"]});
    assert!(matches!(
        from_value::<Action>(send),
        Ok(Action::Send { .. })
    ));
    let answer = json!({"op":"answer", "offerId":"offer", "accept":true});
    assert!(matches!(
        from_value::<Action>(answer),
        Ok(Action::Answer { .. })
    ));
    for bad in [
        json!({"op":"pick", "fd":42}),
        json!({"op":"send", "peer_id":"peer", "file_ids":[]}),
        json!({"op":"send", "peerId":"peer", "fileIds":["file"]}),
        json!({"op":"cancel"}),
        json!({"op":"answer", "offerId":"offer", "accept":true, "path":"private"}),
    ] {
        assert!(from_value::<Action>(bad).is_err());
    }
}

#[test]
fn public_snapshot_is_flat_and_never_exposes_native_grants() {
    let state = State {
        prefs: Preferences {
            name: "device".into(),
            save_dir: String::new(),
        },
        available: true,
        running: false,
        busy: false,
        pending_imports: 0,
        sending: false,
        send_id: 1,
        peers: vec![],
        files: vec![FileGrant::new(
            "1".into(),
            "note".into(),
            7,
            "private".into(),
            |_, _| unreachable!(),
        )],
        offer: None,
        send_progress: None,
        receive_progress: None,
        history: vec![],
        revision: 1,
    };
    let snapshot = Snapshot {
        platform: Platform::OpenHarmony,
        mobile: true,
        capabilities: UiCapabilities {
            inbox: true,
            ..Default::default()
        },
        tray_supported: false,
        tray: false,
        actions: state.actions(),
        state,
    };
    let value = to_value(snapshot).unwrap();
    assert_eq!(value["platform"], "openharmony");
    assert_eq!(value["name"], "device");
    assert_eq!(value["sendId"], 1);
    assert_eq!(value["pendingImports"], 0);
    assert_eq!(value["saveDir"], "");
    assert_eq!(value["traySupported"], false);
    assert_eq!(
        value["capabilities"],
        json!({"autostart": false, "inbox": true, "folders": false, "dragDrop": false, "windowControls": false})
    );
    assert_eq!(value["files"], json!([{"id":"1", "name":"note", "size":7}]));
    assert_eq!(value.get("offer"), Some(&json!(null)));
    assert_eq!(value.get("sendProgress"), Some(&json!(null)));
    assert_eq!(value.get("receiveProgress"), Some(&json!(null)));
    assert!(value.get("progress").is_none());
}

#[test]
fn web_messages_reject_native_fields_and_unknown_methods() {
    use ipc::{Message, NativeRequest};
    let start = json!({"id":1, "method":"request", "action":{"op":"setSharing","enabled":true}});
    assert_eq!(from_value::<Message>(start).unwrap().id(), 1);
    let file = json!({"fd":4,"name":"note.txt"});
    assert!(from_value::<NativeRequest>(json!({"op":"import","files":[file]})).is_ok());
    for bad in [
        json!({"id":1,"method":"request","action":{"op":"toggle"}}),
        json!({"id":1,"method":"request","action":{"op":"setSharing"}}),
        json!({"id":1,"method":"request","action":{"op":"setSharing","enabled":"true"}}),
        json!({"id":1,"method":"import","files":[file]}),
        json!({"id":1,"method":"request","action":{"op":"pick","fd":4}}),
        json!({"id":1,"method":"request","action":{"op":"export","id":"f","fd":4}}),
        json!({"id":1,"method":"listInbox","path":"private"}),
        json!({"id":1,"method":"subscribe","action":{"op":"setSharing","enabled":true}}),
        json!({"id":1,"method":"autostart","enabled":"true"}),
        json!({"method":"request","action":{"op":"setSharing","enabled":true}}),
    ] {
        assert!(from_value::<Message>(bad).is_err());
    }
    assert!(from_value::<NativeRequest>(
        json!({"op":"import","files":[{"fd":4,"name":"a","path":"private"}]})
    )
    .is_err());
}

#[test]
fn replies_and_events_share_the_same_error_format() {
    use ipc::*;
    let error = IpcError::new(ErrorCode::InvalidRequest, "invalid");
    let wire = json!({"code":"invalidRequest","message":"invalid"});
    assert_eq!(
        to_value(WebReply::new(2, Err(error.clone()))).unwrap(),
        json!({"id":2,"error":wire})
    );
    assert_eq!(
        to_value(NativeReply::from(Err(error.clone()))).unwrap(),
        json!({"error":wire})
    );
    assert_eq!(
        to_value(Change::Error(error)).unwrap(),
        json!({"type":"error","data":wire})
    );
    assert_eq!(
        to_value(WebReply::new(7, Ok(WebData::Bool(false)))).unwrap(),
        json!({"id":7,"data":false})
    );
    assert_eq!(
        to_value(Change::Drag(true)).unwrap(),
        json!({"type":"drag","data":true})
    );
}
