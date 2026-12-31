fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("ohos") {
        panic!("Use the OpenHarmony host in src-openharmony/native instead of src-tauri.");
    }
    tauri_build::build()
}
