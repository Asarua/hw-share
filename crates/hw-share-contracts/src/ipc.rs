//! Public IPC messages and the separate ArkTS-to-native protocol.
//! Only the public protocol is exported to the webview.
use crate::{Action, InboxItem, Snapshot};
use serde::{Deserialize, Serialize};

pub const TAURI_EVENT: &str = "hw-share";

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    InvalidRequest,
    Forbidden,
    Inactive,
    Unsupported,
    Busy,
    OperationFailed,
    Internal,
    Timeout,
    Unavailable,
    InvalidResponse,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize)]
pub struct IpcError {
    pub code: ErrorCode,
    pub message: String,
}

impl IpcError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<String> for IpcError {
    fn from(message: String) -> Self {
        Self::new(ErrorCode::OperationFailed, message)
    }
}

impl From<&str> for IpcError {
    fn from(message: &str) -> Self {
        Self::new(ErrorCode::OperationFailed, message)
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum Change {
    State(Box<Snapshot>),
    Drag(bool),
    Error(IpcError),
    Notice(String),
}

// Group methods by their exact result type. The schema, host callbacks and wire
// payloads use the same type, even when multiple methods return a boolean.
macro_rules! methods {
    ($(
        $data:ident($out:ty) {
            $($variant:ident($handler:ident) as $name:literal {
                $($(#[$attr:meta])* $key:ident: $arg:ty),* $(,)?
            })+
        }
    )+) => {
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[cfg_attr(feature = "typescript", derive(specta::Type))]
        #[derive(Debug, Deserialize)]
        #[serde(tag = "method", deny_unknown_fields)]
        pub enum Message {
            $($(#[serde(rename = $name)]
                $variant { id: u64, $($(#[$attr])* $key: $arg),* },)+)+
        }

        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[cfg_attr(feature = "typescript", derive(specta::Type))]
        #[derive(Debug, Serialize)]
        #[serde(untagged)]
        pub enum WebData {
            $($data($out),)+
        }

        pub struct WebHandlers<'a> {
            $($(pub $handler: &'a dyn Fn($($arg),*) -> Result<$out, IpcError>,)+)+
        }

        impl Message {
            pub fn id(&self) -> u64 {
                match self { $($(Self::$variant { id, .. } => *id,)+)+ }
            }

            pub fn dispatch(self, handlers: WebHandlers<'_>) -> WebReply {
                match self {
                    $($(Self::$variant { id, $($key),* } => WebReply::new(
                        id, (handlers.$handler)($($key),*).map(WebData::$data)
                    ),)+)+
                }
            }

            #[cfg(feature = "schema")]
            pub fn results() -> std::collections::BTreeMap<&'static str, schemars::schema::RootSchema> {
                [$($(($name, schemars::schema_for!($out)),)+)+].into_iter().collect()
            }
        }
    }
}

// Omitted means "read". Explicit null must not turn an invalid write into a read.
fn present_bool<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<bool>, D::Error> {
    bool::deserialize(de).map(Some)
}

methods! {
    State(Box<Snapshot>) {
        Request(request) as "request" { action: Action }
    }
    Inbox(Vec<InboxItem>) {
        ListInbox(list_inbox) as "listInbox" {}
    }
    Bool(bool) {
        Autostart(autostart) as "autostart" {
            #[serde(default, deserialize_with = "present_bool")]
            #[cfg_attr(feature = "schema", schemars(with = "bool", skip_serializing_if = "Option::is_none"))]
            #[cfg_attr(feature = "typescript", specta(optional, type = bool))]
            enabled: Option<bool>
        }
        Subscribe(subscribe) as "subscribe" {}
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum WebReply {
    Success { id: u64, data: WebData },
    Failure { id: u64, error: IpcError },
}

impl WebReply {
    pub fn new(id: u64, result: Result<WebData, IpcError>) -> Self {
        match result {
            Ok(data) => Self::Success { id, data },
            Err(error) => Self::Failure { id, error },
        }
    }
}

// Private N-API types. Only the system picker may supply file descriptors.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickedFile {
    pub fd: i32,
    pub name: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum NativeRequest {
    Request { action: Action },
    ListInbox {},
    Import { files: Vec<PickedFile> },
    ExportName { id: String },
    Export { id: String, fd: i32 },
    CancelExport { id: String },
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum NativeData {
    State(Box<Snapshot>),
    Inbox(Vec<InboxItem>),
    Name(String),
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum NativeReply {
    Success { data: NativeData },
    Failure { error: IpcError },
}

impl From<Result<NativeData, IpcError>> for NativeReply {
    fn from(value: Result<NativeData, IpcError>) -> Self {
        match value {
            Ok(data) => Self::Success { data },
            Err(error) => Self::Failure { error },
        }
    }
}

#[cfg(test)]
mod web_tests {
    use super::*;
    use serde_json::{from_value, json, to_value};

    #[test]
    fn autostart_only_accepts_an_omitted_field_or_a_boolean() {
        let read = json!({"id": 1, "method": "autostart"});
        assert!(matches!(
            from_value::<Message>(read),
            Ok(Message::Autostart { enabled: None, .. })
        ));
        for enabled in [true, false] {
            let request = json!({"id": 2, "method": "autostart", "enabled": enabled});
            assert!(matches!(
                from_value::<Message>(request),
                Ok(Message::Autostart { enabled: Some(value), .. }) if value == enabled
            ));
        }
        let null = json!({"id": 3, "method": "autostart", "enabled": null});
        assert!(from_value::<Message>(null).is_err());
    }

    #[test]
    fn dispatch_keeps_the_callers_id_and_method_specific_payload() {
        let dispatch = |message: Message| {
            let reply = message.dispatch(WebHandlers {
                request: &|_| Err(IpcError::new(ErrorCode::Busy, "busy")),
                list_inbox: &|| Ok(Vec::new()),
                autostart: &|enabled| Ok(enabled.unwrap_or(true)),
                subscribe: &|| Ok(false),
            });
            to_value(reply).unwrap()
        };
        assert_eq!(
            dispatch(Message::Request {
                id: 7,
                action: Action::Snapshot {}
            }),
            json!({"id":7, "error":{"code":"busy","message":"busy"}})
        );
        assert_eq!(
            dispatch(Message::ListInbox { id: 8 }),
            json!({"id":8,"data":[]})
        );
        assert_eq!(
            dispatch(Message::Autostart {
                id: 9,
                enabled: None
            }),
            json!({"id":9,"data":true})
        );
        assert_eq!(
            dispatch(Message::Subscribe { id: 10 }),
            json!({"id":10,"data":false})
        );
    }
}
