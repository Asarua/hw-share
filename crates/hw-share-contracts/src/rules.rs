//! Shared limits and predicates used at picker, session, and protocol boundaries.
use crate::{Platform, Res, State};
use serde::Serialize;

pub const MAX_FILES: usize = 4096;
pub const MAX_OH_PICK_FILES: usize = 500;
pub const MAX_DEVICE_NAME_CHARS: usize = 32;
pub const OFFER_TIMEOUT_MS: u64 = 30_000;
const MAX_FILE_NAME_BYTES: usize = 255;

// Characters stripped from incoming labels cannot be advertised in our own name.
pub const BLOCKED_LABEL_RANGES: &[(u32, u32)] = &[
    (0x061c, 0x061c),
    (0x200b, 0x200b),
    (0x200e, 0x200f),
    (0x2028, 0x202e),
    (0x2060, 0x206f),
    (0xfeff, 0xfeff),
];

// Joiners and variation selectors are useful in names and emoji, but cannot
// constitute a device name on their own.
pub const LABEL_MODIFIER_RANGES: &[(u32, u32)] = &[
    (0x00ad, 0x00ad),
    (0x034f, 0x034f),
    (0x115f, 0x1160),
    (0x17b4, 0x17b5),
    (0x180b, 0x180f),
    (0x200c, 0x200d),
    (0x2800, 0x2800),
    (0x3164, 0x3164),
    (0xfe00, 0xfe0f),
    (0xffa0, 0xffa0),
    (0xe0000, 0xe007f),
    (0xe0100, 0xe01ef),
];

fn in_ranges(c: char, ranges: &[(u32, u32)]) -> bool {
    ranges
        .iter()
        .any(|&(lo, hi)| (lo..=hi).contains(&(c as u32)))
}

pub fn allowed_label_char(c: char) -> bool {
    !c.is_control() && !in_ranges(c, BLOCKED_LABEL_RANGES)
}

pub fn has_label_text(name: &str) -> bool {
    name.chars()
        .any(|c| !c.is_whitespace() && !in_ranges(c, LABEL_MODIFIER_RANGES))
}

pub fn device_name(input: &str) -> Res<&str> {
    let name = input.trim();
    if name.chars().count() > MAX_DEVICE_NAME_CHARS
        || !name.chars().all(allowed_label_char)
        || !has_label_text(name)
    {
        return Err(format!(
            "设备名称需为 1 到 {MAX_DEVICE_NAME_CHARS} 个可见字符。"
        ));
    }
    Ok(name)
}

/// Applies to outgoing display names only. Incoming names must also be made
/// safe for the destination filesystem before creating a local file.
pub fn valid_file_name(name: &str) -> bool {
    !matches!(name.trim(), "" | "." | "..")
        && name.len() <= MAX_FILE_NAME_BYTES
        && !name.contains(['/', '\\'])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

pub fn check_file_count(count: usize) -> Res<()> {
    if count > MAX_FILES {
        return Err(format!("每次最多发送 {MAX_FILES} 个文件。"));
    }
    Ok(())
}

impl Platform {
    pub fn is_mobile(self) -> bool {
        match self {
            Self::Android | Self::Ios | Self::OpenHarmony => true,
            Self::Windows | Self::Macos | Self::Linux | Self::Web => false,
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionAvailability {
    pub locked: bool,
    pub can_scan: bool,
    pub can_send: bool,
    pub can_configure: bool,
}

impl State {
    /// Recompute on the current state, including under the core lock. UI values
    /// are hints only and are never read back from the webview.
    pub fn actions(&self) -> ActionAvailability {
        let locked = !self.available || self.busy || self.sending;
        let sharing = !locked && self.running;
        ActionAvailability {
            locked,
            can_scan: sharing,
            can_send: sharing
                && self.pending_imports == 0
                && !self.files.is_empty()
                && self.offer.is_none(),
            can_configure: !locked && !self.running,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names_require_visible_text_and_preserve_joined_emoji() {
        assert_eq!(device_name("\u{85}手机\u{85}").unwrap(), "手机");
        for bad in [
            "\u{200b}",
            "\u{200c} \u{200d}\u{fe0f}",
            "a\u{2060}b",
            "a\u{202e}b",
            "\u{feff}phone",
            "\u{3164}",
        ] {
            assert!(device_name(bad).is_err(), "{bad:?}");
        }
        for good in ["👩\u{200d}💻", "设备 📱", "✈\u{fe0f}", "e\u{301}"] {
            assert_eq!(device_name(good).unwrap(), good);
        }
    }

    #[test]
    fn names_use_character_counts_for_devices_and_utf8_bytes_for_files() {
        assert_eq!(device_name("  phone  ").unwrap(), "phone");
        assert!(device_name(&"📱".repeat(32)).is_ok());
        for bad in [" ", "a\nb", &"📱".repeat(33)] {
            assert!(device_name(bad).is_err());
        }
        assert!(valid_file_name(&"文".repeat(85)));
        assert!(!valid_file_name(&"文".repeat(86)));
        assert!(check_file_count(MAX_FILES).is_ok());
        assert!(check_file_count(MAX_FILES + 1).is_err());
    }
}
