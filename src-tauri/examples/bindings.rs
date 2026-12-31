//! Run via pnpm run contracts:generate. No application, WebView or network is started.
use hw_share_contracts::ipc::{Change, TAURI_EVENT};
use specta_typescript::Typescript;
use tauri_specta::{collect_commands, collect_events, Builder, Event};

// Bind the existing main-window event without adding Tauri to the shared crate.
#[derive(specta::Type)]
pub struct AppChange(pub Change);

impl Event for AppChange {
    const NAME: &'static str = TAURI_EVENT;
}

fn main() {
    let output = tempfile::tempdir().expect("binding export directory");
    let path = output.path().join("tauri.ts");
    Builder::<tauri::Wry>::new()
        .commands(hw_share_lib::app_commands!(collect_commands))
        .events(collect_events![AppChange])
        // Existing JSON transports use numbers. Runtime guards reject unsafe integers.
        .dangerously_cast_bigints_to_number()
        .export(Typescript::default(), &path)
        .expect("export Tauri bindings");
    print!(
        "{}",
        std::fs::read_to_string(path).expect("read Tauri bindings")
    );
}
