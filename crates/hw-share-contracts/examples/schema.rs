//! Export the public API and the isolated ArkTS-only file bridge.
use hw_share_contracts::ipc::*;
use schemars::schema_for;
use serde_json::json;

fn main() {
    let schema = json!({
        "limits": {
            "deviceNameChars": hw_share_contracts::MAX_DEVICE_NAME_CHARS,
            "blockedLabelRanges": hw_share_contracts::BLOCKED_LABEL_RANGES,
            "labelModifierRanges": hw_share_contracts::LABEL_MODIFIER_RANGES,
            "ohPickFiles": hw_share_contracts::MAX_OH_PICK_FILES,
        },
        "Message": schema_for!(Message),
        "results": Message::results(),
        "Change": schema_for!(Change),
        "WebReply": schema_for!(WebReply),
        "native": {
            "NativeRequest": schema_for!(NativeRequest),
            "NativeReply": schema_for!(NativeReply),
        },
    });
    println!("{schema}");
}
