fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("ohos") {
        // Clang selects the OHOS sysroot. Keep cargo check independent of the SDK.
        println!("cargo:rustc-link-lib=dylib=ace_napi.z");
        println!("cargo:rustc-env=NAPI_BUILD_TARGET_NAME=hwshare");
        // Only the declaration pass needs the Task's JS return type. A normal
        // build must not register the internal worker as a JS class.
        println!("cargo:rustc-check-cfg=cfg(hwshare_typegen)");
        println!("cargo:rerun-if-env-changed=HW_SHARE_NAPI_TYPES");
        if let Ok(folder) = std::env::var("HW_SHARE_NAPI_TYPES") {
            println!("cargo:rustc-cfg=hwshare_typegen");
            println!("cargo:rustc-env=NAPI_TYPE_DEF_TMP_FOLDER={folder}");
        }
    }
}
