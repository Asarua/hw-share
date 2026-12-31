//! The same Tauri command is used by the running app and the binding exporter.
use hw_share_contracts::ipc::{ErrorCode, IpcError, Message, WebHandlers, WebReply};
use hw_share_platform::Session;
use std::sync::Arc;
use tauri::Manager;

#[tauri::command]
pub async fn ipc(window: tauri::WebviewWindow, message: Message) -> WebReply {
    let id = message.id();
    if window.label() != crate::platform::MAIN_WINDOW {
        return WebReply::new(
            id,
            Err(IpcError::new(ErrorCode::Forbidden, "不支持的窗口。")),
        );
    }
    let Some(session) = window.try_state::<Arc<Session>>() else {
        return WebReply::new(
            id,
            Err(IpcError::new(ErrorCode::Inactive, "服务尚未启动。")),
        );
    };
    let session = session.inner().clone();
    // The main webview subscribes before requesting its initial snapshot.
    #[cfg(windows)]
    if matches!(
        &message,
        Message::Request {
            action: hw_share_contracts::Action::Snapshot {},
            ..
        }
    ) {
        crate::desktop::launch::ready(window.app_handle());
    }
    tauri::async_runtime::spawn_blocking(move || {
        message.dispatch(WebHandlers {
            request: &|action| Ok(Box::new(session.request(action)?)),
            list_inbox: &|| session.list_inbox(),
            autostart: &|enabled| session.autostart(enabled),
            // Tauri subscriptions go through its native event plugin.
            subscribe: &|| {
                Err(IpcError::new(
                    ErrorCode::Unsupported,
                    "当前平台不支持此操作。",
                ))
            },
        })
    })
    .await
    .unwrap_or_else(|_| {
        WebReply::new(
            id,
            Err(IpcError::new(ErrorCode::Internal, "处理任务失败。")),
        )
    })
}

// Feed the same command paths to Tauri at runtime and Specta during export.
#[macro_export]
macro_rules! app_commands {
    ($($collect:ident)::+) => {
        $($collect)::+![$crate::commands::ipc]
    };
}
