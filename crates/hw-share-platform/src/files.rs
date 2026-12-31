//! Native file grants. Mobile pickers use a private copy. Desktop paths
//! remain editable, so only release bytes that match the user's selection.
use hw_share_contracts::{valid_file_name, FileGrant, Res};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::Arc,
    time::SystemTime,
};

const BLOCK: usize = 1024 * 1024;
type Fingerprint = [u8; 32];

fn changed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "源文件已变化，请重新选择。")
}

fn open_regular(path: &Path) -> io::Result<File> {
    if !path.is_absolute() || !path.symlink_metadata()?.is_file() {
        return Err(changed());
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(changed());
    }
    Ok(file)
}

fn check(file: &File, size: u64, modified: Option<SystemTime>) -> io::Result<()> {
    let meta = file.metadata()?;
    if meta.len() != size || meta.modified().ok() != modified {
        return Err(changed());
    }
    Ok(())
}

// Only a bounded buffer is retained while reading. A 1 GiB selection keeps
// 32 KiB of hashes in memory and requires no plaintext copy on disk.
fn fingerprints(mut file: &File, size: u64) -> io::Result<Vec<Fingerprint>> {
    let mut hashes = Vec::new();
    let mut remaining = size;
    let mut buf = vec![0; size.min(BLOCK as u64) as usize];
    while remaining != 0 {
        let len = remaining.min(BLOCK as u64) as usize;
        file.read_exact(&mut buf[..len])?;
        hashes.push(Sha256::digest(&buf[..len]).into());
        remaining -= len as u64;
    }
    Ok(hashes)
}

struct VerifiedFile {
    file: File,
    hashes: Arc<Vec<Fingerprint>>,
    block: usize,
    remaining: u64,
    buf: Vec<u8>,
    offset: usize,
}

impl Read for VerifiedFile {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.offset == self.buf.len() {
            if self.remaining == 0 {
                return Ok(0);
            }
            let len = self.remaining.min(BLOCK as u64) as usize;
            self.buf.resize(len, 0);
            // Do not expose unverified bytes, even if the caller retries a
            // failed read. Only reset the cursor once the entire block matches.
            self.offset = len;
            self.file.read_exact(&mut self.buf)?;
            let digest: Fingerprint = Sha256::digest(&self.buf).into();
            if self.hashes.get(self.block) != Some(&digest) {
                return Err(changed());
            }
            self.block += 1;
            self.remaining -= len as u64;
            self.offset = 0;
        }
        let n = out.len().min(self.buf.len() - self.offset);
        out[..n].copy_from_slice(&self.buf[self.offset..self.offset + n]);
        self.offset += n;
        Ok(n)
    }
}

pub fn grant_file(path: &Path, id: u64) -> Res<FileGrant> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| valid_file_name(n))
        .ok_or("文件名无效或过长，请重命名后重新选择。")?;
    let resource = path.to_str().ok_or("请选用有效的文件名。")?;
    let file = open_regular(path).map_err(|_| "请选择可读取的普通文件，目录和链接不支持发送。")?;
    let meta = file.metadata().map_err(|_| "所选文件无法读取。")?;
    let size = meta.len();
    let modified = meta.modified().ok();
    let hashes = Arc::new(fingerprints(&file, size).map_err(|_| "所选文件无法读取，请重新选择。")?);
    check(&file, size, modified).map_err(|_| "源文件已变化，请重新选择。")?;
    Ok(FileGrant::new(
        id.to_string(),
        name.into(),
        size,
        resource.into(),
        move |path, size| {
            let file = open_regular(Path::new(path))?;
            check(&file, size, modified)?;
            Ok(Box::new(VerifiedFile {
                file,
                hashes: hashes.clone(),
                block: 0,
                remaining: size,
                buf: Vec::new(),
                offset: 0,
            }))
        },
    ))
}

pub fn cache_file(mut source: impl Read, dir: &Path, name: String, id: u64) -> Res<FileGrant> {
    if !valid_file_name(&name) {
        return Err("文件名无效，请重新选择。".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "无法创建文件缓存。")?;
    let size = io::copy(&mut source, temp.as_file_mut())
        .map_err(|_| "无法导入文件，请检查读取权限和剩余空间。")?;
    let lease = temp.into_temp_path();
    let resource = lease.to_str().ok_or("缓存目录名无效。")?.to_owned();
    Ok(FileGrant::new(
        id.to_string(),
        name,
        size,
        resource,
        move |_, size| {
            let file = open_regular(&lease)?;
            if file.metadata()?.len() != size {
                return Err(changed());
            }
            Ok(Box::new(file))
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_length_rewrite_with_restored_timestamp_never_exposes_new_bytes() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("report.txt");
        std::fs::write(&path, b"first")?;
        let time = path.metadata()?.modified()?;
        let grant = grant_file(&path, 1).unwrap();
        std::fs::write(&path, b"later")?;
        File::options()
            .write(true)
            .open(&path)?
            .set_modified(time)?;

        let mut reader = grant.open()?;
        let mut out = [0; 5];
        assert_eq!(
            reader.read(&mut out).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(reader.read(&mut out).is_err());
        assert_eq!(out, [0; 5]);
        let mut selected = Vec::new();
        grant_file(&path, 2)
            .unwrap()
            .open()?
            .read_to_end(&mut selected)?;
        assert_eq!(selected, b"later");
        Ok(())
    }

    #[test]
    fn reader_checks_unread_blocks_during_a_transfer() -> io::Result<()> {
        use std::io::{Seek, SeekFrom, Write};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("multiple.bin");
        let original = vec![7; BLOCK + 17];
        std::fs::write(&path, &original)?;
        let grant = grant_file(&path, 1).unwrap();
        let mut reader = grant.open()?;
        let mut first = [0; 13];
        reader.read_exact(&mut first)?;
        assert_eq!(first, [7; 13]);
        let mut copy = Vec::new();
        grant.clone().open()?.read_to_end(&mut copy)?;
        assert_eq!(copy, original);

        let mut writer = File::options().write(true).open(&path)?;
        writer.seek(SeekFrom::Start(BLOCK as u64))?;
        writer.write_all(&[9; 17])?;
        drop(writer);
        let mut rest = Vec::new();
        assert!(reader.read_to_end(&mut rest).is_err());
        assert_eq!(rest, original[first.len()..BLOCK]);
        Ok(())
    }

    #[test]
    fn missing_or_resized_files_cannot_be_reopened() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("empty.bin");
        std::fs::write(&path, [])?;
        let grant = grant_file(&path, 1).unwrap();
        assert_eq!(grant.open()?.read(&mut [0])?, 0);
        std::fs::write(&path, b"data")?;
        assert!(grant.open().is_err());
        std::fs::remove_file(path)?;
        assert!(grant.open().is_err());
        Ok(())
    }

    #[test]
    fn cache_rejects_paths_and_control_characters_before_creating_files() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "",
            ".",
            " .. ",
            "../secret",
            "x\\y",
            "a\0b",
            "a\nb",
            "\u{202e}exe",
        ] {
            assert!(cache_file(&b"x"[..], dir.path(), name.into(), 1).is_err());
        }
        assert!(!valid_file_name(&"a".repeat(256)));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn cache_is_private_until_the_last_grant_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let grant = cache_file(&b"data"[..], dir.path(), "照片.jpg".into(), 3).unwrap();
        assert_eq!(grant.name, "照片.jpg");
        assert_eq!(grant.size, 4);
        let path = grant.resource.clone();
        assert!(!serde_json::to_string(&grant).unwrap().contains("resource"));
        let sending = grant.clone();
        drop(grant);
        let mut copy = Vec::new();
        sending.open().unwrap().read_to_end(&mut copy).unwrap();
        assert_eq!(copy, b"data");
        drop(sending);
        assert!(!Path::new(&path).exists());
    }
}
