//! Capabilities for regular, completed files in this application's inbox.
//! Only refresh issues IDs. An ID never becomes a user-controlled path.
use hw_share_contracts::{InboxItem, Res};
use std::{
    collections::HashMap,
    fs::{self, File, Metadata},
    io::ErrorKind,
    path::PathBuf,
    sync::Mutex,
    time::SystemTime,
};

const CHANGED: &str = "文件已变化，请刷新收件箱。";
const UNAVAILABLE: &str = "无法读取收件箱。";

#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    inode: (u64, u64),
}

/// A single export already authorized before a picker opened. Refresh revokes
/// list IDs, but cannot redirect this grant to a different file.
pub struct ExportGrant {
    name: String,
    mark: Stamp,
    file: File,
}

impl ExportGrant {
    pub fn name(&self) -> &str {
        &self.name
    }

    fn check_file(&self) -> Res<()> {
        if self.file.metadata().ok().and_then(stamp).as_ref() != Some(&self.mark) {
            return Err(CHANGED.into());
        }
        Ok(())
    }
}

fn stamp(meta: Metadata) -> Option<Stamp> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    if !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    if meta.nlink() != 1 {
        return None;
    }
    Some(Stamp {
        size: meta.len(),
        modified: meta.modified().ok()?,
        #[cfg(unix)]
        inode: (meta.dev(), meta.ino()),
    })
}

fn allowed(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

pub struct Inbox {
    dir: PathBuf,
    items: Mutex<HashMap<String, (String, Stamp)>>,
}

impl Inbox {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            items: Mutex::default(),
        }
    }

    fn ready(&self) -> Res<bool> {
        for path in [self.dir.parent().ok_or(UNAVAILABLE)?, &self.dir] {
            match path.symlink_metadata() {
                Ok(m) if m.is_dir() => (),
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
                _ => return Err(UNAVAILABLE.into()),
            }
        }
        Ok(true)
    }

    pub fn list(&self) -> Res<Vec<InboxItem>> {
        let mut items = self.items.lock().map_err(|_| UNAVAILABLE)?;
        items.clear();
        if !self.ready()? {
            return Ok(Vec::new());
        }
        for entry in fs::read_dir(&self.dir).map_err(|_| UNAVAILABLE)? {
            let entry = entry.map_err(|_| UNAVAILABLE)?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !allowed(&name) {
                continue;
            }
            if let Some(mark) = entry.path().symlink_metadata().ok().and_then(stamp) {
                items.insert(hex::encode(rand::random::<[u8; 16]>()), (name, mark));
            }
        }
        let mut rows: Vec<_> = items.iter().collect();
        rows.sort_unstable_by_key(|(_, (name, mark))| (std::cmp::Reverse(mark.modified), name));
        Ok(rows
            .into_iter()
            .map(|(id, (name, mark))| InboxItem {
                id: id.clone(),
                name: name.clone(),
                size: mark.size,
            })
            .collect())
    }

    fn checked_path(&self, name: &str, mark: &Stamp) -> Res<PathBuf> {
        let path = self.dir.join(name);
        if !self.ready()? || path.symlink_metadata().ok().and_then(stamp).as_ref() != Some(mark) {
            return Err(CHANGED.into());
        }
        Ok(path)
    }

    pub(crate) fn resolve(&self, id: &str) -> Res<ExportGrant> {
        let (name, mark) = self
            .items
            .lock()
            .map_err(|_| UNAVAILABLE)?
            .get(id)
            .cloned()
            .ok_or(CHANGED)?;
        // Pin the checked descriptor before presenting the native dialog.
        let file = File::open(self.checked_path(&name, &mark)?).map_err(|_| CHANGED)?;
        let grant = ExportGrant { name, mark, file };
        grant.check_file()?;
        Ok(grant)
    }

    pub(crate) fn consume(&self, grant: ExportGrant) -> Res<(String, File)> {
        // The picker may have stayed open across a refresh, replacement or edit.
        self.checked_path(&grant.name, &grant.mark)?;
        grant.check_file()?;
        Ok((grant.name, grant.file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbox_rejects_forged_stale_and_unfinished_files() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Inbox");
        let inbox = Inbox::new(path.clone());
        assert!(inbox.list().unwrap().is_empty());
        fs::create_dir_all(path.join("nested")).unwrap();
        for name in ["nested/inside", ".tmpabc", "收到.txt"] {
            fs::write(path.join(name), b"hello").unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(path.join("收到.txt"), path.join("link")).unwrap();
        assert!(!allowed("nested/inside") && !allowed("..\\file"));
        let list = inbox.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "收到.txt");
        assert_eq!(list[0].size, 5);
        assert!(inbox.resolve("../收到.txt").is_err());
        assert!(inbox.resolve("收到.txt").is_err());
        let active = inbox.resolve(&list[0].id).unwrap();
        let next = inbox.list().unwrap();
        assert!(inbox.resolve(&list[0].id).is_err());
        let (name, file) = inbox.consume(active).unwrap();
        assert_eq!(name, "收到.txt");
        assert_eq!(std::io::read_to_string(file).unwrap(), "hello");
        let pending = inbox.resolve(&next[0].id).unwrap();
        fs::write(path.join("收到.txt"), b"changed").unwrap();
        assert!(inbox.consume(pending).is_err());
        assert!(inbox.resolve(&next[0].id).is_err());
    }
}
