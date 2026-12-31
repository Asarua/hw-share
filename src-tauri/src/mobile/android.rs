//! Tauri returns an opaque Android document URI and a readable descriptor.
//! Only the display name needs a platform query. Never request a filesystem
//! path or persist access to the provider.
use jni::{
    errors::Result,
    objects::{GlobalRef, JObject, JString, JValue},
    JNIEnv, JavaVM,
};
use std::{sync::mpsc, time::Duration};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::FilePath;

pub(super) struct Names {
    vm: JavaVM,
    resolver: GlobalRef,
}

impl Names {
    pub(super) fn connect(app: &AppHandle) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        app.get_webview_window(crate::platform::MAIN_WINDOW)?
            .with_webview(move |view| {
                view.jni_handle().exec(move |env, activity, _| {
                    let info = env.with_local_frame(8, |env| -> Result<Self> {
                        let resolver = env
                            .call_method(
                                activity,
                                "getContentResolver",
                                "()Landroid/content/ContentResolver;",
                                &[],
                            )?
                            .l()?;
                        Ok(Self {
                            vm: env.get_java_vm()?,
                            resolver: env.new_global_ref(resolver)?,
                        })
                    });
                    if info.is_err() {
                        let _ = env.exception_clear();
                    }
                    let _ = tx.send(info.ok());
                });
            })
            .ok()?;
        rx.recv_timeout(Duration::from_secs(2)).ok()?
    }

    pub(super) fn lookup(&self, file: &FilePath) -> Option<String> {
        let FilePath::Url(uri) = file else {
            return None;
        };
        if uri.scheme() != "content" {
            return None;
        }
        // Query on the picker's blocking worker, never on the WebView thread.
        let mut env = self.vm.attach_current_thread().ok()?;
        let result =
            env.with_local_frame(24, |env| query(env, self.resolver.as_obj(), uri.as_str()));
        if result.is_err() {
            let _ = env.exception_clear();
        }
        result.ok().flatten()
    }
}

fn query(env: &mut JNIEnv, resolver: &JObject, uri: &str) -> Result<Option<String>> {
    let raw = env.new_string(uri)?;
    let uri = env
        .call_static_method(
            "android/net/Uri",
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(&raw)],
        )?
        .l()?;
    let column = env.new_string("_display_name")?;
    let fields = env.new_object_array(1, "java/lang/String", &column)?;
    let none = JObject::null();
    let cursor = env.call_method(
        resolver,
        "query",
        "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
        &[JValue::Object(&uri), JValue::Object(&fields), JValue::Object(&none),
          JValue::Object(&none), JValue::Object(&none)],
    )?.l()?;
    if cursor.is_null() {
        return Ok(None);
    }
    let name = (|| -> Result<Option<String>> {
        let index = env
            .call_method(
                &cursor,
                "getColumnIndex",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&column)],
            )?
            .i()?;
        if index < 0 || !env.call_method(&cursor, "moveToFirst", "()Z", &[])?.z()? {
            return Ok(None);
        }
        let value = env
            .call_method(
                &cursor,
                "getString",
                "(I)Ljava/lang/String;",
                &[JValue::Int(index)],
            )?
            .l()?;
        if value.is_null() {
            return Ok(None);
        }
        let value = JString::from(value);
        let name: String = env.get_string(&value)?.into();
        Ok(Some(name))
    })();
    if name.is_err() {
        let _ = env.exception_clear();
    }
    env.call_method(&cursor, "close", "()V", &[])?;
    name
}
