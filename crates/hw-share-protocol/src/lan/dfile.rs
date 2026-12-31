//! StarRiver TCP DFile interoperability. Derived from ahuaiab/fenxiang.
//! Protocol reference: SoulLinkIly/HiShare (PolyForm Noncommercial License 1.0.0).
//! Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)

use aes_gcm::{aead::AeadInPlace, Aes128Gcm, KeyInit};
use anyhow::{anyhow, bail, ensure, Context, Result};
use chacha20poly1305::ChaCha20Poly1305;
use hw_share_contracts::{valid_file_name, FileGrant, MAX_FILES};
use rand::{rngs::OsRng, RngCore};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{ErrorKind, Read, Write},
    net::TcpStream,
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;

const HEADER: usize = 8;
const NONCE: usize = 12;
const TAG: usize = 16;
const AAD: &[u8; 64] = &[b'A'; 64];
const BATCH: usize = 100;
const PAGE: usize = 1423;
// Header, routing prefix, encrypted file number/sequence/transaction, tag, IV.
const CHUNK: usize = u16::MAX as usize - HEADER - 6 - 8 - TAG - NONCE;

const MANIFEST: u8 = 1;
const REQUEST: u8 = 2;
const RETRY: u8 = 3;
const DATA: u8 = 4;
const DONE: u8 = 6;
const ACK: u8 = 7;
const SETTINGS: u8 = 8;
const ABORT: u8 = 9;
const CONGEST: u8 = 11;

type Progress<'a> = dyn FnMut(&str, u64) -> Result<()> + 'a;

enum Cipher {
    Aes(Box<Aes128Gcm>),
    ChaCha(ChaCha20Poly1305),
}

pub struct Session {
    cipher: Cipher,
    apple: bool,
    started: Instant,
}

fn settings(sender: bool, apple: bool, caps: u32) -> Vec<u8> {
    let mut body = vec![0; if apple { 103 } else { 100 }];
    body[0..2].copy_from_slice(&1472u16.to_be_bytes());
    body[2..4].copy_from_slice(&2u16.to_be_bytes());
    body[4..8].copy_from_slice(&1u32.to_be_bytes());
    let size = if sender {
        u16::MAX as u32
    } else {
        CHUNK as u32
    };
    body[16..20].copy_from_slice(&size.to_be_bytes());
    body[91] = 1;
    if apple {
        body[15] = 0x40;
        body[20..24].copy_from_slice(&0x36cu32.to_be_bytes());
        body[24..31].copy_from_slice(b"unknown");
        body[89] = 1;
        body[95] = 10;
        body[99..103].copy_from_slice(&caps.to_le_bytes());
    } else {
        let features: u32 = if sender { 0x144 } else { 0x100 };
        body[20..24].copy_from_slice(&features.to_be_bytes());
        body[96..100].copy_from_slice(&caps.to_be_bytes());
    }
    body
}

pub fn setup_send(stream: &TcpStream, key: &[u8; 32], apple: bool) -> Result<Session> {
    let caps = if apple { 7 } else { 1 };
    Packet::plain(SETTINGS, &settings(true, apple, caps)).write(stream)?;
    Session::read_settings(stream, key, apple)
}

pub fn setup_receive(stream: &TcpStream, key: &[u8; 32], apple: bool) -> Result<Session> {
    let session = Session::read_settings(stream, key, apple)?;
    let caps = if matches!(session.cipher, Cipher::ChaCha(_)) {
        2
    } else {
        7
    };
    Packet::plain(SETTINGS, &settings(false, false, caps)).write(stream)?;
    congest(stream)?;
    Ok(session)
}

fn congest(stream: &TcpStream) -> Result<()> {
    let mut body = [0; 24];
    body[..12].copy_from_slice(&[0, 0, 1, 0xb0, 0, 0, 1, 0xb0, 0xff, 0xff, 0xff, 0xea]);
    Packet::plain(CONGEST, &body).write(stream)
}

impl Session {
    fn read_settings(stream: &TcpStream, key: &[u8; 32], apple: bool) -> Result<Self> {
        let mut packet = Packet::default();
        packet.read(stream)?;
        ensure!(packet.kind() == SETTINGS, "缺少 DFile 传输设置");
        Self::negotiate(key, apple, &packet.0[HEADER..])
    }

    fn negotiate(key: &[u8; 32], apple: bool, body: &[u8]) -> Result<Self> {
        ensure!(body.len() >= 100, "DFile 设置不完整");
        let extended = body.len() >= 103;
        let tail = body[body.len() - 4..].try_into()?;
        let caps = if extended {
            u32::from_le_bytes(tail)
        } else {
            u32::from_be_bytes(tail)
        };
        // Harmony's short profile with encrypted headers and tail=1 uses AES.
        let legacy_aes = !extended && body[91] != 0 && caps == 1;
        let (cipher, apple) = if caps & 4 != 0 || legacy_aes {
            (
                Cipher::Aes(Box::new(Aes128Gcm::new((&key[..16]).into()))),
                apple && caps & 2 == 0,
            )
        } else if caps & 2 != 0 {
            (Cipher::ChaCha(ChaCha20Poly1305::new(key.into())), true)
        } else {
            bail!("对方未提供受支持的加密文件通道")
        };
        Ok(Self {
            cipher,
            apple,
            started: Instant::now(),
        })
    }

    fn seal(&self, buf: &mut Vec<u8>, start: usize) -> Result<()> {
        let mut nonce = [0; NONCE];
        OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| anyhow!("无法生成文件帧随机数"))?;
        let plain = &mut buf[start..];
        let tag = match &self.cipher {
            Cipher::Aes(c) => c.encrypt_in_place_detached((&nonce).into(), AAD, plain),
            Cipher::ChaCha(c) => c.encrypt_in_place_detached((&nonce).into(), AAD, plain),
        }
        .map_err(|_| anyhow!("文件帧加密失败"))?;
        buf.extend_from_slice(&tag);
        buf.extend_from_slice(&nonce);
        Ok(())
    }

    fn open<'a>(&self, body: &'a mut [u8]) -> Result<&'a [u8]> {
        ensure!(body.len() >= TAG + NONCE, "加密文件帧不完整");
        let (data, end) = body.split_at_mut(body.len() - TAG - NONCE);
        let (tag, nonce) = end.split_at(TAG);
        match &self.cipher {
            Cipher::Aes(c) => c.decrypt_in_place_detached(nonce.into(), AAD, data, tag.into()),
            Cipher::ChaCha(c) => c.decrypt_in_place_detached(nonce.into(), AAD, data, tag.into()),
        }
        .map_err(|_| anyhow!("文件帧认证失败"))?;
        Ok(data)
    }

    fn control(&self, kind: u8, trans: u16, body: &[u8]) -> Result<Packet> {
        let timestamp = if self.apple {
            self.started.elapsed()
        } else {
            SystemTime::now().duration_since(UNIX_EPOCH)?
        };
        let mut packet = Packet::new(kind, 0, trans);
        let buf = &mut packet.0;
        buf.extend_from_slice(&(timestamp.as_micros() as u64).to_be_bytes());
        buf.extend_from_within(..6);
        buf.extend_from_slice(&u16::try_from(body.len())?.to_be_bytes());
        buf.extend_from_slice(body);
        self.seal(buf, HEADER)?;
        Ok(packet)
    }
}

// Reuse the same allocation for all data blocks, including the detached tag and nonce.
#[derive(Default)]
struct Packet(Vec<u8>);

impl Packet {
    fn new(kind: u8, flags: u8, trans: u16) -> Self {
        let [hi, lo] = trans.to_be_bytes();
        Self(vec![kind, flags, 0, 0, hi, lo, 0, 0])
    }

    fn plain(kind: u8, data: &[u8]) -> Self {
        let mut packet = Self::new(kind, 0, 0);
        packet.0.extend_from_slice(data);
        packet
    }

    fn kind(&self) -> u8 {
        self.0[0]
    }

    fn transaction(&self) -> u16 {
        u16::from_be_bytes([self.0[4], self.0[5]])
    }

    fn write(&mut self, mut stream: &TcpStream) -> Result<()> {
        let size = u16::try_from(self.0.len() - HEADER)?;
        self.0[6..8].copy_from_slice(&size.to_be_bytes());
        stream.write_all(&self.0)?;
        Ok(())
    }

    fn read(&mut self, mut stream: &TcpStream) -> Result<()> {
        self.0.resize(HEADER, 0);
        stream.read_exact(&mut self.0)?;
        let size = u16::from_be_bytes([self.0[6], self.0[7]]) as usize;
        self.0.resize(HEADER + size, 0);
        stream.read_exact(&mut self.0[HEADER..])?;
        ensure!(self.kind() != ABORT, "对方已中止传输");
        Ok(())
    }

    fn open_control(&mut self, session: &Session) -> Result<&[u8]> {
        let (outer, body) = self.0.split_at_mut(HEADER);
        let plain = session.open(body)?;
        ensure!(
            plain.len() >= 16 && outer[..6] == plain[8..14],
            "控制帧头不匹配"
        );
        ensure!(
            u16::from_be_bytes([plain[14], plain[15]]) as usize == plain.len() - 16,
            "控制帧长度不匹配"
        );
        Ok(&plain[16..])
    }

    fn open_chunk(&mut self, session: &Session) -> Result<(u16, u32, &[u8])> {
        ensure!(self.0.len() > HEADER + 6, "文件块不完整");
        let (head, body) = self.0.split_at_mut(HEADER + 6);
        let plain = session.open(body)?;
        ensure!(
            plain.len() > 8 && plain[..6] == head[8..14] && plain[6..8] == head[4..6],
            "文件块头不匹配"
        );
        let file = u16::from_be_bytes(plain[..2].try_into()?);
        let sequence = u32::from_be_bytes(plain[2..6].try_into()?);
        Ok((file, sequence, &plain[8..]))
    }
}

fn send_manifest(
    stream: &TcpStream,
    session: &Session,
    trans: u16,
    batch: &[FileGrant],
) -> Result<()> {
    let mut page = (batch.len() as u16).to_be_bytes().to_vec();
    for (i, file) in batch.iter().enumerate() {
        let name = &file.name;
        ensure!(valid_file_name(name), "无法传输该文件名");
        if page.len() + 12 + name.len() > PAGE {
            session.control(MANIFEST, trans, &page)?.write(stream)?;
            page.truncate(2);
        }
        page.extend_from_slice(&(i as u16 + 1).to_be_bytes());
        page.extend_from_slice(&file.size.to_be_bytes());
        page.extend_from_slice(&(name.len() as u16).to_be_bytes());
        page.extend_from_slice(name.as_bytes());
    }
    session.control(MANIFEST, trans, &page)?.write(stream)
}

struct Meter<'a, 'p> {
    transferred: u64,
    progress: &'a mut Progress<'p>,
}

impl Meter<'_, '_> {
    fn advance(&mut self, name: &str, len: usize) -> Result<()> {
        self.transferred = self
            .transferred
            .checked_add(len as u64)
            .context("文件总大小超限")?;
        (self.progress)(name, self.transferred)
    }
}

fn send_file(
    stream: &TcpStream,
    session: &Session,
    trans: u16,
    id: u16,
    grant: &FileGrant,
    meter: &mut Meter<'_, '_>,
) -> Result<()> {
    let mut file = grant
        .open()
        .context("源文件已变化或无法读取，请重新选择。")?;
    let mut packet = Packet::new(DATA, 0, trans);
    packet.0.reserve(u16::MAX as usize);
    let mut remaining = grant.size;
    let mut sequence: u32 = 0;
    while remaining > 0 {
        let len = remaining.min(CHUNK as u64) as usize;
        remaining -= len as u64;
        let data = &mut packet.0;
        data[1] = if remaining == 0 {
            3
        } else if sequence == 0 {
            0
        } else {
            1
        };
        data.truncate(HEADER);
        data.extend_from_slice(&id.to_be_bytes());
        data.extend_from_slice(&sequence.to_be_bytes());
        data.extend_from_within(HEADER..);
        data.extend_from_slice(&trans.to_be_bytes());
        let offset = data.len();
        data.resize(offset + len, 0);
        file.read_exact(&mut data[offset..])
            .context("源文件已变化或无法读取，请重新选择。")?;
        session.seal(data, HEADER + 6)?;
        packet.write(stream)?;
        meter.advance(&grant.name, len)?;
        sequence = sequence.checked_add(1).context("文件块序号超限")?;
    }
    Ok(())
}

pub fn send(
    stream: &TcpStream,
    session: &Session,
    files: &[FileGrant],
    progress: &mut Progress<'_>,
) -> Result<()> {
    ensure!((1..=MAX_FILES).contains(&files.len()), "文件数量超限");
    let mut meter = Meter {
        transferred: 0,
        progress,
    };
    let mut packet = Packet::default();
    for (i, batch) in files.chunks(BATCH).enumerate() {
        let trans = i as u16 + 1;
        if session.apple {
            congest(stream)?;
        }
        send_manifest(stream, session, trans, batch)?;
        let mut sent = HashSet::new();
        let mut done = HashSet::new();
        let mut idle = 0;
        while done.len() < batch.len() {
            packet.read(stream)?;
            idle += 1;
            ensure!(idle <= 128, "文件传输未收到有效响应");
            let kind = packet.kind();
            match kind {
                CONGEST | 5 => continue,
                13 | 22 => {
                    std::thread::sleep(Duration::from_millis(30));
                    continue;
                }
                REQUEST | RETRY | DONE => {}
                _ => bail!("不支持的文件请求"),
            }
            let number = packet.transaction();
            let ids = packet.open_control(session)?;
            if number < trans && kind == DONE {
                session.control(ACK, number, &[])?.write(stream)?;
                continue;
            }
            ensure!(number == trans && ids.len() % 2 == 0, "文件请求批次不匹配");
            for pair in ids.chunks_exact(2) {
                let id = u16::from_be_bytes([pair[0], pair[1]]);
                ensure!(id > 0 && id as usize <= batch.len(), "文件编号越界");
                let grant = &batch[id as usize - 1];
                if kind == DONE {
                    ensure!(sent.contains(&id) || grant.size == 0, "对方提前结束接收");
                    if done.insert(id) {
                        idle = 0;
                    }
                } else if sent.insert(id) {
                    send_file(stream, session, trans, id, grant, &mut meter)?;
                    idle = 0;
                }
            }
            if kind == DONE {
                session.control(ACK, trans, &[])?.write(stream)?;
            }
        }
    }
    Ok(())
}

struct Entry {
    name: String,
    size: u64,
}

// Never follow a sender-selected parent directory. Incoming folders are flattened
// into the approved inbox, including paths containing Windows separators.
fn safe_name(relative: &str) -> Result<String> {
    // Leave room for the device-name prefix and a collision suffix like " (9999)".
    const MAX_NAME_BYTES: usize = 240;
    let last = relative.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = last
        .trim()
        .trim_end_matches(['.', ' '])
        .chars()
        .map(|c| {
            if c.is_control()
                || "<>:\"|?*".contains(c)
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    if name.len() > MAX_NAME_BYTES {
        // Keep the last extension if it fits alongside a nonempty stem.
        let suffix = name
            .rfind('.')
            .filter(|&dot| name.len() - dot < MAX_NAME_BYTES)
            .unwrap_or(name.len());
        let mut end = MAX_NAME_BYTES - (name.len() - suffix);
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        name.replace_range(end..suffix, "");
    }
    name.truncate(name.trim_end_matches(['.', ' ']).len());
    ensure!(!name.is_empty(), "收到的文件名无效");
    let first = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = ["COM", "LPT"].iter().any(|prefix| {
        first
            .strip_prefix(prefix)
            .is_some_and(|suffix| suffix.chars().count() == 1 && "0123456789¹²³".contains(suffix))
    });
    // A received dotfile must not be hidden from the inbox or act as app configuration.
    if device
        || name.starts_with('.')
        || matches!(
            first.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
    {
        name.insert(0, '_');
    }
    Ok(name)
}

/// Count committed files across all batches independently of the byte progress meter.
/// An interrupted file is not committed, and a missing final ACK cannot undo a save.
pub(super) struct Receipt<'a> {
    root: &'a Path,
    pub(super) count: u64,
    pub(super) bytes: u64,
}

impl<'a> Receipt<'a> {
    pub(super) fn new(root: &'a Path) -> Self {
        Self {
            root,
            count: 0,
            bytes: 0,
        }
    }

    fn save(&mut self, file: NamedTempFile, entry: &Entry) -> Result<()> {
        persist(file, self.root, &entry.name)?;
        self.count += 1;
        self.bytes += entry.size;
        Ok(())
    }
}

fn persist(mut file: NamedTempFile, root: &Path, name: &str) -> Result<()> {
    file.flush()?;
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .context("文件名无效")?;
    let suffix = &name[stem.len()..];
    for index in 0..10_000 {
        let path = if index == 0 {
            root.join(name)
        } else {
            root.join(format!("{stem} ({index}){suffix}"))
        };
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(()),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    bail!("接收目录中的同名文件过多")
}

#[derive(Default)]
struct Manifest {
    count: usize,
    entries: BTreeMap<u16, Entry>,
    total: u64,
}

impl Manifest {
    fn add_page(&mut self, page: &[u8], remaining: usize, bytes: u64) -> Result<bool> {
        ensure!(page.len() > 2, "空文件清单");
        let count = u16::from_be_bytes(page[..2].try_into()?) as usize;
        ensure!(
            (1..=remaining).contains(&count) && (self.count == 0 || self.count == count),
            "实际文件数量与接收邀请不符"
        );
        self.count = count;
        let mut tail = &page[2..];
        while !tail.is_empty() {
            ensure!(
                tail.len() >= 12 && self.entries.len() < count,
                "文件清单不完整或超限"
            );
            let id = u16::from_be_bytes(tail[..2].try_into()?);
            let size = u64::from_be_bytes(tail[2..10].try_into()?);
            let len = u16::from_be_bytes(tail[10..12].try_into()?) as usize;
            ensure!(
                (1..=4096).contains(&len) && tail.len() >= 12 + len,
                "文件名长度无效"
            );
            let name = safe_name(std::str::from_utf8(&tail[12..12 + len])?)?;
            ensure!(
                id != 0 && !self.entries.contains_key(&id),
                "重复或无效文件编号"
            );
            self.total = self.total.checked_add(size).context("文件总大小超限")?;
            ensure!(self.total <= bytes, "文件清单超过已批准大小");
            self.entries.insert(id, Entry { name, size });
            tail = &tail[12 + len..];
        }
        if self.entries.len() == count && count == remaining {
            ensure!(self.total == bytes, "文件总大小与接收邀请不符");
        }
        Ok(self.entries.len() == count)
    }
}

fn receive_manifest(
    stream: &TcpStream,
    session: &Session,
    packet: &mut Packet,
    previous: Option<u16>,
    remaining: usize,
    bytes: u64,
) -> Result<(u16, Manifest)> {
    let mut manifest = Manifest::default();
    let mut current = None;
    let mut skipped = 0;
    loop {
        packet.read(stream)?;
        let trans = packet.transaction();
        // Some senders repeat the previous ACK to accommodate UDP implementations.
        if packet.kind() == CONGEST || (packet.kind() == ACK && Some(trans) == previous) {
            skipped += 1;
            ensure!(skipped <= 32, "未收到文件清单");
            continue;
        }
        ensure!(
            packet.kind() == MANIFEST
                && previous.is_none_or(|p| trans > p)
                && *current.get_or_insert(trans) == trans,
            "文件清单批次不匹配"
        );
        if manifest.add_page(packet.open_control(session)?, remaining, bytes)? {
            return Ok((trans, manifest));
        }
    }
}

fn receive_batch(
    stream: &TcpStream,
    session: &Session,
    trans: u16,
    receipt: &mut Receipt<'_>,
    mut entries: BTreeMap<u16, Entry>,
    meter: &mut Meter<'_, '_>,
) -> Result<()> {
    let ids: Vec<u8> = entries.keys().flat_map(|id| id.to_be_bytes()).collect();
    session.control(REQUEST, trans, &ids)?.write(stream)?;
    for entry in entries.values().filter(|e| e.size == 0) {
        meter.advance(&entry.name, 0)?;
        receipt.save(NamedTempFile::new_in(receipt.root)?, entry)?;
    }
    entries.retain(|_, e| e.size != 0);

    let mut packet = Packet::default();
    while !entries.is_empty() {
        let mut active = None;
        let mut expected_seq = 0u32;
        let mut written = 0u64;
        let mut file = NamedTempFile::new_in(receipt.root)?;
        let mut idle = 0;
        loop {
            packet.read(stream)?;
            if packet.kind() == CONGEST {
                idle += 1;
                ensure!(idle < 128, "文件传输未收到有效数据");
                continue;
            }
            idle = 0;
            ensure!(
                packet.kind() == DATA && packet.transaction() == trans,
                "文件传输批次不匹配"
            );
            let final_flag = packet.0[1] == 3;
            let (id, sequence, data) = packet.open_chunk(session)?;
            let entry = entries.get(&id).context("收到未批准或重复的文件")?;
            ensure!(
                *active.get_or_insert(id) == id && sequence == expected_seq,
                "文件块顺序错误"
            );
            expected_seq = sequence.checked_add(1).context("文件块序号超限")?;
            written = written
                .checked_add(data.len() as u64)
                .context("文件大小超限")?;
            ensure!(
                written <= entry.size && (!final_flag || written == entry.size),
                "收到的文件与清单大小不符"
            );
            file.write_all(data)?;
            meter.advance(&entry.name, data.len())?;
            if written == entry.size {
                receipt.save(file, entry)?;
                entries.remove(&id);
                break;
            }
        }
    }
    session.control(DONE, trans, &ids)?.write(stream)?;
    packet.read(stream)?;
    ensure!(
        packet.kind() == ACK && packet.transaction() == trans,
        "未确认文件传输完成"
    );
    packet.open_control(session)?;
    Ok(())
}

pub fn receive(
    stream: &TcpStream,
    session: &Session,
    receipt: &mut Receipt<'_>,
    count: u64,
    bytes: u64,
    progress: &mut Progress<'_>,
) -> Result<()> {
    ensure!((1..=MAX_FILES as u64).contains(&count), "文件数量超限");
    fs::create_dir_all(receipt.root)?;
    let mut meter = Meter {
        transferred: 0,
        progress,
    };
    let mut remaining = count as usize;
    let mut previous = None;
    let mut packet = Packet::default();
    while remaining > 0 {
        let (trans, manifest) = receive_manifest(
            stream,
            session,
            &mut packet,
            previous,
            remaining,
            bytes - meter.transferred,
        )?;
        receive_batch(
            stream,
            session,
            trans,
            receipt,
            manifest.entries,
            &mut meter,
        )?;
        remaining -= manifest.count;
        previous = Some(trans);
    }
    ensure!(
        receipt.count == count && receipt.bytes == bytes,
        "接收未完成"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener};

    #[test]
    fn file_names_cannot_escape_or_select_a_device() {
        assert_eq!(safe_name(r"../../secret\photo.jpg").unwrap(), "photo.jpg");
        assert_eq!(safe_name("C:stream").unwrap(), "C_stream");
        assert_eq!(safe_name("aux.txt").unwrap(), "_aux.txt");
        assert_eq!(safe_name("LPT1.a.b").unwrap(), "_LPT1.a.b");
        assert!(safe_name("dir/..").is_err());
        assert_eq!(safe_name(".preferences").unwrap(), "_.preferences");
    }

    #[test]
    fn long_names_shorten_the_stem_on_a_character_boundary() -> Result<()> {
        let name = format!("{}.pdf", "报".repeat(80));
        assert!(valid_file_name(&name));
        assert_eq!(safe_name(&name)?, format!("{}.pdf", "报".repeat(78)));
        let unicode = format!("{}.图片", "图".repeat(80));
        assert_eq!(safe_name(&unicode)?, format!("{}.图片", "图".repeat(77)));
        assert_eq!(safe_name(&"报".repeat(90))?, "报".repeat(80));
        let extension = "a".repeat(236);
        assert_eq!(
            safe_name(&format!("CONsole.{extension}"))?,
            format!("_CON.{extension}")
        );
        Ok(())
    }

    #[test]
    fn encrypted_controls_bind_the_transaction() -> Result<()> {
        let key = [7; 32];
        for (extended, caps) in [(false, 1), (true, 2)] {
            let session = Session::negotiate(&key, extended, &settings(true, extended, caps))?;
            let mut packet = session.control(DONE, 1, &[0, 1])?;
            assert_eq!(packet.open_control(&session)?, [0, 1]);
            let mut other = session.control(DONE, 1, &[0, 1])?;
            other.0[5] = 2;
            assert!(other.open_control(&session).is_err());
        }
        let mut unencrypted = settings(true, false, 1);
        unencrypted[91] = 0;
        assert!(Session::negotiate(&key, false, &unencrypted).is_err());
        Ok(())
    }

    #[test]
    fn manifest_must_match_consent() {
        let page = [0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 9, 0, 1, b'x'];
        assert!(Manifest::default().add_page(&page, 1, 9).unwrap());
        assert!(Manifest::default().add_page(&page, 1, 8).is_err());
        assert!(Manifest::default().add_page(&page, 1, 10).is_err());
        assert!(Manifest::default().add_page(&page, 0, 9).is_err());
        assert!(Manifest::default().add_page(&page[..14], 1, 9).is_err());
    }

    fn loopback() -> Result<(TcpStream, TcpStream)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let left = TcpStream::connect(listener.local_addr()?)?;
        let (right, _) = listener.accept()?;
        for stream in [&left, &right] {
            stream.set_read_timeout(Some(Duration::from_secs(10)))?;
            stream.set_write_timeout(Some(Duration::from_secs(10)))?;
        }
        Ok((left, right))
    }

    fn grant(source: &Path, name: String) -> FileGrant {
        let mut grant = hw_share_platform::files::grant_file(source, 1).unwrap();
        grant.id = name.clone();
        grant.name = name;
        grant
    }

    #[test]
    fn loopback_multiple_pages_batches_without_overwriting() -> Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("send.bin");
        let data = vec![42; CHUNK * 2 + 5];
        fs::write(&source, &data)?;
        let empty = root.path().join("empty");
        fs::write(&empty, [])?;
        let mut files = vec![grant(&source, "照片.jpg".into())];
        for i in 1..=BATCH {
            files.push(grant(&empty, format!("example-empty-{i}.txt")));
        }
        for _ in 0..2 {
            files.push(grant(&empty, format!("{}.pdf", "报".repeat(80))));
        }
        let inbox = root.path().join("receive");
        fs::create_dir(&inbox)?;
        fs::write(inbox.join("照片.jpg"), b"keep")?;
        let (left, right) = loopback()?;
        let key = [5; 32];
        let count = files.len() as u64;
        let sender = std::thread::spawn(move || -> Result<()> {
            let session = setup_send(&left, &key, true)?;
            send(&left, &session, &files, &mut |_, _| Ok(()))
        });
        let session = setup_receive(&right, &key, false)?;
        let mut total = 0;
        let mut receipt = Receipt::new(&inbox);
        receive(
            &right,
            &session,
            &mut receipt,
            count,
            data.len() as u64,
            &mut |_, n| {
                assert!(n >= total);
                total = n;
                Ok(())
            },
        )?;
        sender.join().unwrap()?;
        assert_eq!(total, data.len() as u64);
        assert_eq!((receipt.count, receipt.bytes), (count, total));
        assert_eq!(fs::read(inbox.join("照片.jpg"))?, b"keep");
        assert_eq!(fs::read(inbox.join("照片 (1).jpg"))?, data);
        assert!(inbox.join(format!("{}.pdf", "报".repeat(78))).is_file());
        assert!(inbox.join(format!("{} (1).pdf", "报".repeat(78))).is_file());
        assert_eq!(fs::read_dir(inbox)?.count(), count as usize + 1);
        Ok(())
    }

    #[test]
    fn loopback_rejects_a_same_length_rewrite_after_selection() -> Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("selected.bin");
        fs::write(&source, b"first")?;
        let file = grant(&source, "selected.bin".into());
        let modified = source.metadata()?.modified()?;
        let inbox = root.path().join("receive");
        let (left, right) = loopback()?;
        let key = [9; 32];
        let sender = std::thread::spawn(move || -> Result<()> {
            let session = setup_send(&left, &key, false)?;
            fs::write(&source, b"later")?;
            fs::File::options()
                .write(true)
                .open(source)?
                .set_modified(modified)?;
            send(&left, &session, &[file], &mut |_, _| Ok(()))
        });
        let session = setup_receive(&right, &key, false)?;
        let mut receipt = Receipt::new(&inbox);
        let mut bytes = 0;
        assert!(receive(&right, &session, &mut receipt, 1, 5, &mut |_, n| {
            bytes = n;
            Ok(())
        })
        .is_err());
        let error = sender.join().unwrap().unwrap_err().to_string();
        assert!(error.contains("重新选择"));
        assert_eq!((receipt.count, receipt.bytes, bytes), (0, 0, 0));
        assert!(!inbox.join("selected.bin").exists());
        Ok(())
    }

    #[test]
    fn interrupted_receive_counts_only_committed_files() -> Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("first.bin");
        let second = root.path().join("second.bin");
        fs::write(&source, b"first")?;
        fs::write(&second, vec![1; CHUNK + 1])?;
        let files = [
            grant(&source, "first.bin".into()),
            grant(&second, "second.bin".into()),
        ];
        let inbox = root.path().join("receive");
        let (left, right) = loopback()?;
        let key = [3; 32];
        let sender = std::thread::spawn(move || -> Result<()> {
            let session = setup_send(&left, &key, false)?;
            send(&left, &session, &files, &mut |_, _| Ok(()))
        });
        let session = setup_receive(&right, &key, false)?;
        let mut receipt = Receipt::new(&inbox);
        let err = receive(
            &right,
            &session,
            &mut receipt,
            2,
            CHUNK as u64 + 6,
            &mut |name, _| {
                ensure!(name != "second.bin", "interrupted");
                Ok(())
            },
        )
        .unwrap_err();
        drop(right);
        assert_eq!(err.to_string(), "interrupted");
        assert!(sender.join().unwrap().is_err());
        assert_eq!((receipt.count, receipt.bytes), (1, 5));
        assert_eq!(fs::read(inbox.join("first.bin"))?, b"first");
        assert_eq!(fs::read_dir(inbox)?.count(), 1);
        Ok(())
    }

    #[test]
    fn missing_final_ack_does_not_erase_a_committed_empty_file() -> Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("empty");
        fs::write(&source, [])?;
        let file = grant(&source, "empty.txt".into());
        let inbox = root.path().join("receive");
        let (left, right) = loopback()?;
        let key = [3; 32];
        let sender = std::thread::spawn(move || -> Result<()> {
            let session = setup_send(&left, &key, false)?;
            send_manifest(&left, &session, 1, &[file])?;
            let mut packet = Packet::default();
            for kind in [CONGEST, REQUEST, DONE] {
                packet.read(&left)?;
                assert_eq!(packet.kind(), kind);
            }
            Ok(()) // Disconnect without sending the last ACK.
        });
        let session = setup_receive(&right, &key, false)?;
        let mut receipt = Receipt::new(&inbox);
        assert!(receive(&right, &session, &mut receipt, 1, 0, &mut |_, _| Ok(())).is_err());
        sender.join().unwrap()?;
        assert_eq!((receipt.count, receipt.bytes), (1, 0));
        assert_eq!(fs::metadata(inbox.join("empty.txt"))?.len(), 0);
        Ok(())
    }

    #[test]
    fn cancelled_receive_removes_partial_files() -> Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("send.bin");
        fs::write(&source, vec![1; CHUNK + 1])?;
        let file = grant(&source, "test.bin".into());
        let inbox = root.path().join("receive");
        let (left, right) = loopback()?;
        let key = [3; 32];
        let sender = std::thread::spawn(move || -> Result<()> {
            let session = setup_send(&left, &key, false)?;
            send(&left, &session, &[file], &mut |_, _| Ok(()))
        });
        let session = setup_receive(&right, &key, false)?;
        let mut receipt = Receipt::new(&inbox);
        let err = receive(
            &right,
            &session,
            &mut receipt,
            1,
            CHUNK as u64 + 1,
            &mut |_, _| bail!("cancelled"),
        )
        .unwrap_err();
        drop(right);
        assert_eq!(err.to_string(), "cancelled");
        assert!(sender.join().unwrap().is_err());
        assert_eq!((receipt.count, receipt.bytes), (0, 0));
        assert_eq!(fs::read_dir(inbox)?.count(), 0);
        Ok(())
    }
}
