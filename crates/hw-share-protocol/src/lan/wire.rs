//! StarRiver framing and device identity. Protocol reference: Fenxiang and HiShare.
//! PolyForm Noncommercial License 1.0.0. See LICENSES/HiShare-LICENSE.md.
//! Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)

use aes_gcm::{
    aead::{consts::U16, Aead, KeyInit},
    aes::Aes256,
    Aes256Gcm, AesGcm,
};
use anyhow::{anyhow, ensure, Context, Result};
use hmac::{Hmac, Mac};
use rand::{rngs::OsRng, RngCore};
use rsa::{
    pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey, LineEnding},
    traits::PublicKeyParts,
    Oaep, RsaPrivateKey, RsaPublicKey,
};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

pub const MAGIC: u32 = 0xbabe_face;
const ENVELOPE: u32 = 9;
const CHANNEL: u32 = 21;
const MAX_PAYLOAD: usize = 65536;
const MAX_ENVELOPE: usize = 16 * 1024 * 1024;
const MAX_BYTES: usize = 8 * 1024 * 1024;

pub struct Identity {
    private: RsaPrivateKey,
    pub id: String,
    pub hash: String,
    pub hash_sha256: String,
    pub node: String,
    pub der: Vec<u8>,
}

impl Identity {
    // Preserve the existing PKCS#8 identity across upgrades. Fail closed if an
    // existing identity cannot be read; never silently replace a user's key.
    pub fn load(path: &Path) -> Result<Self> {
        let private = if path.try_exists()? {
            let pem = fs::read_to_string(path)?;
            RsaPrivateKey::from_pkcs8_pem(pem.trim_start_matches('\u{feff}'))?
        } else {
            let dir = path.parent().context("缺少身份保存目录")?;
            fs::create_dir_all(dir)?;
            let private = RsaPrivateKey::new(&mut OsRng, 2048)?;
            let mut temp = tempfile::NamedTempFile::new_in(dir)?;
            temp.write_all(private.to_pkcs8_pem(LineEnding::LF)?.as_bytes())?;
            temp.as_file().sync_all()?;
            temp.persist_noclobber(path)?;
            private
        };
        ensure!(private.n().bits() == 2048, "无效的设备身份");
        let der = private.to_public_key().to_public_key_der()?.into_vec();
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&der[..16])
            .map_err(|_| anyhow!("身份摘要初始化失败"))?;
        let fp = mac.clone().chain_update(&der).finalize().into_bytes();
        let hash = hex::encode_upper(&fp[..8]);
        mac.update(b"anDrop META_NODE_ID\0");
        mac.update(&der);
        Ok(Self {
            private,
            id: hash[..12].to_owned(),
            hash_sha256: hex::encode(Sha256::digest(hash.as_bytes())),
            hash,
            node: hex::encode(mac.finalize().into_bytes()),
            der,
        })
    }

    pub fn decrypt(&self, ct: &[u8], mgf_sha1: bool) -> Result<Vec<u8>> {
        self.private
            .decrypt_blinded(&mut OsRng, padding(mgf_sha1), ct)
            .map_err(|_| anyhow!("设备密钥交换失败"))
    }
}

fn padding(mgf_sha1: bool) -> Oaep {
    if mgf_sha1 {
        Oaep::new_with_mgf_hash::<Sha256, Sha1>()
    } else {
        Oaep::new::<Sha256>()
    }
}

pub fn rsa_encrypt(der: &[u8], plain: &[u8], mgf_sha1: bool) -> Result<Vec<u8>> {
    ensure!(der.len() <= 512, "设备公钥过长");
    let key = RsaPublicKey::from_public_key_der(der)?;
    ensure!(key.n().bits() == 2048, "无效的设备公钥");
    Ok(key.encrypt(&mut OsRng, padding(mgf_sha1), plain)?)
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

// The handshake uses 16-byte nonces, the channel uses 12-byte nonces.
type LongNonceGcm = AesGcm<Aes256, U16>;

pub fn aes_seal(key: &[u8], nonce: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let key: &[u8; 32] = key.try_into()?;
    match nonce.len() {
        12 => Aes256Gcm::new(key.into()).encrypt(<&[u8; 12]>::try_from(nonce)?.into(), plain),
        16 => LongNonceGcm::new(key.into()).encrypt(<&[u8; 16]>::try_from(nonce)?.into(), plain),
        _ => return Err(anyhow!("无效的随机数长度")),
    }
    .map_err(|_| anyhow!("会话加密失败"))
}

pub fn aes_open(key: &[u8], nonce: &[u8], ct: &[u8]) -> Result<Vec<u8>> {
    let key: &[u8; 32] = key.try_into()?;
    match nonce.len() {
        12 => Aes256Gcm::new(key.into()).decrypt(<&[u8; 12]>::try_from(nonce)?.into(), ct),
        16 => LongNonceGcm::new(key.into()).decrypt(<&[u8; 16]>::try_from(nonce)?.into(), ct),
        _ => return Err(anyhow!("无效的随机数长度")),
    }
    .map_err(|_| anyhow!("会话消息校验失败"))
}

// StarRiver uses bit 7 to mark the *last* group of a little-endian varint.
fn put_varint(out: &mut Vec<u8>, mut value: u32) {
    while value >= 128 {
        out.push((value & 0x7f) as u8);
        value >>= 7;
    }
    out.push(value as u8 | 0x80);
}

fn varint(data: &mut &[u8]) -> Result<u32> {
    let mut value = 0;
    for shift in [0, 7, 14, 21] {
        let (&b, rest) = data.split_first().context("协议字段不完整")?;
        *data = rest;
        value |= u32::from(b & 0x7f) << shift;
        if b & 0x80 != 0 {
            return Ok(value);
        }
    }
    Err(anyhow!("协议字段长度无效"))
}

fn field<'a>(data: &mut &'a [u8]) -> Result<&'a [u8]> {
    let len = varint(data)? as usize;
    let (value, rest) = data.split_at_checked(len).context("协议数据不完整")?;
    *data = rest;
    Ok(value)
}

pub fn tlv(tag: u32, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 8);
    put_varint(&mut out, tag);
    put_varint(&mut out, data.len() as u32);
    out.extend_from_slice(data);
    out
}

pub fn tlvs(mut data: &[u8]) -> Result<Vec<(u32, &[u8])>> {
    let mut values = Vec::new();
    while !data.is_empty() {
        ensure!(values.len() < 64, "协议字段过多");
        values.push((varint(&mut data)?, field(&mut data)?));
    }
    Ok(values)
}

pub fn require(mut data: &[u8], tag: u32) -> Result<&[u8]> {
    ensure!(varint(&mut data)? == tag, "协议字段类型不匹配");
    let value = field(&mut data)?;
    ensure!(data.is_empty(), "额外的协议字段");
    Ok(value)
}

pub type Header = (u32, u32, u64, u32, u32);

pub struct Frame {
    pub module: u32,
    pub seq: u64,
    pub flags: u32,
    pub body: Vec<u8>,
}

impl Frame {
    pub fn wrapped(module: u32, body: Vec<u8>) -> Self {
        Self {
            module,
            seq: 0,
            flags: 0,
            body,
        }
    }
}

fn encode_header((magic, module, seq, flags, _): Header, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + len);
    out.extend(magic.to_le_bytes());
    out.extend(module.to_le_bytes());
    out.extend(seq.to_le_bytes());
    out.extend(flags.to_le_bytes());
    out.extend((len as u32).to_le_bytes());
    out
}

fn decode_header(h: &[u8; 24]) -> Header {
    (
        u32::from_le_bytes(h[0..4].try_into().unwrap()),
        u32::from_le_bytes(h[4..8].try_into().unwrap()),
        u64::from_le_bytes(h[8..16].try_into().unwrap()),
        u32::from_le_bytes(h[16..20].try_into().unwrap()),
        u32::from_le_bytes(h[20..24].try_into().unwrap()),
    )
}

fn check_size(module: u32, len: usize) -> Result<()> {
    let limit = if module == ENVELOPE {
        MAX_ENVELOPE
    } else {
        MAX_PAYLOAD
    };
    ensure!(len <= limit, "协议消息过长");
    Ok(())
}

pub fn frame(module: u32, seq: u64, flags: u32, data: &[u8]) -> Result<Vec<u8>> {
    check_size(module, data.len())?;
    let mut out = encode_header((MAGIC, module, seq, flags, 0), data.len());
    out.extend_from_slice(data);
    Ok(out)
}

pub fn read_frame(r: &mut impl Read) -> Result<Frame> {
    let mut h = [0; 24];
    r.read_exact(&mut h)?;
    let (magic, module, seq, flags, len) = decode_header(&h);
    ensure!(magic == MAGIC, "无法识别协议消息");
    check_size(module, len as usize)?;
    let mut body = vec![0; len as usize];
    r.read_exact(&mut body)?;
    Ok(Frame {
        module,
        seq,
        flags,
        body,
    })
}

fn pack(hash: &str, mode: u32, meta: &[u8], body: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        hash.len() == 16 && body.len() <= MAX_ENVELOPE,
        "协议消息无效"
    );
    let mut out = Vec::with_capacity(32 + meta.len() + body.len());
    out.extend_from_slice(hash.as_bytes());
    out.extend([0x81, 0xe5]);
    put_varint(&mut out, mode);
    put_varint(&mut out, meta.len() as u32);
    out.extend_from_slice(meta);
    put_varint(&mut out, body.len() as u32);
    out.extend_from_slice(body);
    Ok(out)
}

pub fn handshake(hash: &str, body: &[u8], seq: u64) -> Result<Vec<u8>> {
    frame(ENVELOPE, seq, 0, &pack(hash, 0, &[], body)?)
}

pub fn rsa_frame(hash: &str, ct: &[u8], seq: u64) -> Result<Vec<u8>> {
    frame(
        ENVELOPE,
        seq,
        0,
        &pack(hash, 3, &tlv(1, &random::<8>()), ct)?,
    )
}

pub fn encrypted_envelope(hash: &str, key: &[u8], body: &[u8]) -> Result<Vec<u8>> {
    let nonce = random::<16>();
    pack(hash, 2, &tlv(1, &nonce), &aes_seal(key, &nonce, body)?)
}

pub fn encrypted(hash: &str, key: &[u8], body: &[u8], seq: u64) -> Result<Vec<u8>> {
    frame(ENVELOPE, seq, 0, &encrypted_envelope(hash, key, body)?)
}

pub fn envelope(f: &Frame) -> Result<(u8, &[u8], &[u8])> {
    ensure!(f.module == ENVELOPE, "握手消息类型无效");
    let mut data = f.body.get(16..).context("缺少设备标识")?;
    ensure!(
        varint(&mut data)? == 1 && varint(&mut data)? == 101,
        "握手版本无效"
    );
    let mode = u8::try_from(varint(&mut data)?)?;
    let meta = field(&mut data)?;
    let body = field(&mut data)?;
    ensure!(data.is_empty(), "握手消息长度无效");
    Ok((mode, meta, body))
}

pub fn open(f: &Frame, key: &[u8]) -> Result<Vec<u8>> {
    let (mode, meta, ct) = envelope(f)?;
    ensure!(mode == 2, "会话需要加密消息");
    aes_open(key, require(meta, 1)?, ct)
}

pub fn channel(key: &[u8], header: Header, body: &[u8], seq: u64) -> Result<Vec<u8>> {
    let nonce = random::<12>();
    let ct = aes_seal(key, &nonce, body)?;
    let mut inner = encode_header(header, nonce.len() + ct.len());
    inner.extend(nonce);
    inner.extend(ct);
    frame(CHANNEL, seq, 0, &inner)
}

pub fn open_channel(f: &Frame, key: &[u8]) -> Result<(Header, Vec<u8>)> {
    ensure!(
        f.module == CHANNEL && f.body.len() >= 24 + 28,
        "通道消息无效"
    );
    let hdr = decode_header(f.body[..24].try_into()?);
    ensure!(hdr.4 as usize == f.body.len() - 24, "通道长度不匹配");
    Ok((hdr, aes_open(key, &f.body[24..36], &f.body[36..])?))
}

pub fn bytes_frame(key: &[u8], body: &[u8], seq: u32) -> Result<Vec<u8>> {
    ensure!(body.len() <= MAX_BYTES - 28, "字节通道消息过长");
    let mut nonce = random::<12>();
    nonce[..4].copy_from_slice(&seq.to_le_bytes());
    let ct = aes_seal(key, &nonce, body)?;
    let mut out = Vec::with_capacity(16 + 12 + ct.len());
    out.extend(MAGIC.to_le_bytes());
    out.extend(seq.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(((nonce.len() + ct.len()) as u32).to_le_bytes());
    out.extend(nonce);
    out.extend(ct);
    Ok(out)
}

pub fn read_bytes(r: &mut impl Read, key: &[u8]) -> Result<(u32, Vec<u8>)> {
    let mut h = [0; 16];
    r.read_exact(&mut h)?;
    let magic = u32::from_le_bytes(h[..4].try_into()?);
    let seq = u32::from_le_bytes(h[4..8].try_into()?);
    let len = u32::from_le_bytes(h[12..].try_into()?) as usize;
    ensure!(
        magic == MAGIC && (28..=MAX_BYTES).contains(&len),
        "字节通道消息无效"
    );
    let mut body = vec![0; len];
    r.read_exact(&mut body)?;
    Ok((seq, aes_open(key, &body[..12], &body[12..])?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789ABCDEF";
    const KEY: [u8; 32] = [7; 32];

    #[test]
    fn varint_and_tlv_bounds() -> Result<()> {
        for n in [0, 1, 127, 128, 255, 16383, 16384, (1 << 28) - 1] {
            let mut buf = Vec::new();
            put_varint(&mut buf, n);
            let mut tail = buf.as_slice();
            assert_eq!(varint(&mut tail)?, n);
            assert!(tail.is_empty());
        }
        assert_eq!(tlv(128, b"x"), [0, 0x81, 0x81, b'x']);
        assert!(tlvs(&[0; 4]).is_err());
        assert!(tlvs(&[0x81, 0x81]).is_err());
        assert!(tlvs(&[0x80; 130]).is_err());
        assert!(require(&[0x80; 4], 0).is_err());
        Ok(())
    }

    #[test]
    fn preserves_identity_and_both_oaep_profiles() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("star-river/identity.pem");
        let first = Identity::load(&path)?;
        let second = Identity::load(&path)?;
        assert_eq!(first.id, second.id);
        assert_eq!(first.id.len(), 12);
        assert_eq!(first.node.len(), 64);
        assert_eq!(first.hash_sha256.len(), 64);
        for legacy in [false, true] {
            let message = random::<48>();
            let ct = rsa_encrypt(&first.der, &message, legacy)?;
            assert_eq!(second.decrypt(&ct, legacy)?, message);
        }
        fs::write(&path, b"corrupt")?;
        assert!(Identity::load(&path).is_err());
        assert_eq!(fs::read(path)?, b"corrupt");
        Ok(())
    }

    #[test]
    fn handshake_aes_reference_and_integrity() -> Result<()> {
        let nonce = [3; 16];
        let body = b"hello-starriver-16";
        let mut sealed = aes_seal(&KEY, &nonce, body)?;
        // Independent OpenSSL AES-256-GCM result for the protocol's 16-byte IV.
        assert_eq!(
            hex::encode(&sealed),
            "691a292c15b396e98664da83e18fa56b2d1ac18dc3e2f0c5e5ed267df050d52113ba"
        );
        assert_eq!(aes_open(&KEY, &nonce, &sealed)?, body);
        sealed[0] ^= 1;
        assert!(aes_open(&KEY, &nonce, &sealed).is_err());
        assert!(aes_open(&KEY[..31], &nonce, &sealed).is_err());
        Ok(())
    }

    #[test]
    fn frame_interoperability_and_size_checks() -> Result<()> {
        let msg = handshake(HASH, &[0x83, 0x80], 7)?;
        assert_eq!(
            hex::encode(&msg),
            "cefabeba09000000070000000000000000000000170000003031323334353637383941424344454681e58080828380"
        );
        let f = read_frame(&mut msg.as_slice())?;
        assert_eq!(f.seq, 7);
        assert_eq!(envelope(&f)?, (0, &[][..], &[0x83, 0x80][..]));
        assert!(open(&f, &KEY).is_err());
        for module in [8, ENVELOPE, CHANNEL] {
            let mut malformed = msg.clone();
            malformed[4] = module as u8;
            malformed[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
            assert!(read_frame(&mut malformed.as_slice()).is_err());
        }
        for len in 0..msg.len() {
            assert!(read_frame(&mut &msg[..len]).is_err());
        }
        Ok(())
    }

    #[test]
    fn channel_and_byte_frames_round_trip() -> Result<()> {
        let ctrl = channel(&KEY, (MAGIC, 5, 47, 1, 0), b"abc", 1)?;
        let f = read_frame(&mut ctrl.as_slice())?;
        let (hdr, plain) = open_channel(&f, &KEY)?;
        assert_eq!(hdr, (MAGIC, 5, 47, 1, 12 + 16 + 3));
        assert_eq!(plain, b"abc");

        let nested = encrypted_envelope(HASH, &KEY, b"preview")?;
        let msg = bytes_frame(&KEY, &nested, 52)?;
        let (seq, body) = read_bytes(&mut msg.as_slice(), &KEY)?;
        assert_eq!(seq, 52);
        let mut frame = Frame::wrapped(ENVELOPE, body);
        assert_eq!(open(&frame, &KEY)?, b"preview");
        frame.body.push(0);
        assert!(envelope(&frame).is_err());
        Ok(())
    }
}
