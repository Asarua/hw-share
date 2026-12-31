//! Only ArkTS owns this module. ArkWeb gets a restricted message bridge, never native exports.
use super::Session;
use napi_derive_ohos::napi;
use napi_ohos::{
    bindgen_prelude::{AsyncTask, Function},
    threadsafe_function::ThreadsafeFunctionCallMode,
    Env, Error, Result, Status, Task,
};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

static CURRENT: Mutex<Option<Arc<Session>>> = Mutex::new(None);

fn current() -> Result<Arc<Session>> {
    CURRENT
        .lock()
        .expect("session")
        .clone()
        .ok_or_else(|| Error::from_reason("应用尚未初始化。"))
}

#[napi]
pub fn init(files_dir: String, cache_dir: String) -> Result<()> {
    let mut current = CURRENT.lock().expect("session");
    if current.is_none() {
        let session = Session::new(Path::new(&files_dir), Path::new(&cache_dir))
            .map_err(Error::from_reason)?;
        *current = Some(Arc::new(session));
    }
    Ok(())
}

pub struct Call {
    session: Arc<Session>,
    generation: u64,
    json: String,
}

#[cfg_attr(hwshare_typegen, napi)]
impl Task for Call {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<Self::Output> {
        Ok(self.session.call(self.generation, &self.json))
    }

    fn resolve(&mut self, _: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output)
    }
}

#[napi]
pub fn call(json: String) -> Result<AsyncTask<Call>> {
    let session = current()?;
    let generation = session.generation();
    Ok(AsyncTask::new(Call {
        session,
        generation,
        json,
    }))
}

#[napi]
pub fn subscribe(callback: Function<'_, (), ()>) -> Result<()> {
    let session = current()?;
    let wake = callback
        .build_threadsafe_function::<()>()
        .weak::<true>()
        .build()?;
    session
        .subscribe(move || wake.call((), ThreadsafeFunctionCallMode::NonBlocking) == Status::Ok)
        .map_err(Error::from_reason)
}

#[napi]
pub fn unsubscribe() {
    if let Ok(session) = current() {
        session.unsubscribe();
    }
}

#[napi]
pub fn drain() -> Result<String> {
    Ok(current()?.drain())
}

#[napi]
pub fn foreground(active: bool) -> Result<()> {
    current()?.foreground(active);
    Ok(())
}

#[napi]
pub fn shutdown() {
    if let Some(session) = CURRENT.lock().expect("session").take() {
        session.foreground(false);
    }
}
