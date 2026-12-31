//! Read and atomically replace local preferences in storage chosen by the host.
use hw_share_contracts::{device_name, Preferences};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

// Keep the original flat preferences.json representation across upgrades.
#[derive(serde::Deserialize, serde::Serialize)]
pub struct Settings {
    #[serde(flatten)]
    pub prefs: Preferences,
    pub tray: bool,
}

pub fn load(path: &Path, dir: PathBuf, has_tray: bool, product: &str, mobile: bool) -> Settings {
    let default_name = format!("{product} {}", if mobile { "手机" } else { "电脑" });
    let mut settings = fs::read(path)
        .ok()
        .and_then(|v| serde_json::from_slice::<Settings>(&v).ok())
        .filter(|p| Path::new(&p.prefs.save_dir).is_absolute())
        .unwrap_or_else(|| Settings {
            prefs: Preferences {
                name: default_name.clone(),
                save_dir: dir.to_string_lossy().into_owned(),
            },
            tray: has_tray,
        });
    // A stale or malformed name must not reset a valid download directory or tray choice.
    settings.prefs.name = device_name(&settings.prefs.name)
        .unwrap_or(&default_name)
        .to_owned();
    settings.tray &= has_tray;
    if mobile {
        settings.prefs.save_dir = dir.to_string_lossy().into_owned();
    }
    settings
}

pub fn persist(path: &Path, prefs: &Settings) -> std::io::Result<()> {
    let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(temp.as_file_mut(), prefs)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferences_are_local_and_tray_depends_on_capability() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        let fallback = root.path().join("inbox");
        let mut prefs = load(&path, fallback.clone(), true, "HW Share", false);
        assert!(prefs.tray);
        assert_eq!(prefs.prefs.name, "HW Share 电脑");
        prefs.prefs.name = "Book".into();
        persist(&path, &prefs).unwrap();
        assert!(!load(&path, fallback.clone(), false, "HW Share", false).tray);
        prefs.tray = false;
        persist(&path, &prefs).unwrap();
        let next = load(&path, fallback, true, "HW Share", false);
        assert!(!next.tray);
        assert_eq!(next.prefs.name, "Book");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }

    #[test]
    fn mobile_inbox_cannot_be_redirected_by_saved_preferences() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.json");
        let inbox = root.path().join("Inbox");
        let defaults = load(&path, inbox.clone(), false, "HW Share", true);
        assert_eq!(defaults.prefs.name, "HW Share 手机");
        let desktop = load(
            &path,
            root.path().join("Downloads"),
            true,
            "HW Share",
            false,
        );
        persist(&path, &desktop).unwrap();
        let mobile = load(&path, inbox.clone(), false, "HW Share", true);
        assert_eq!(Path::new(&mobile.prefs.save_dir), inbox);
        assert!(!mobile.tray);
    }
}
