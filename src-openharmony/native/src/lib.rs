//! OpenHarmony adapter. Shares the session, transport and file grants with Tauri.
mod session;
#[cfg(test)]
mod tests;
pub use session::Session;
// The Rust test executable has no Ark runtime to load the N-API exports.
#[cfg(all(target_env = "ohos", not(test)))]
mod napi;
