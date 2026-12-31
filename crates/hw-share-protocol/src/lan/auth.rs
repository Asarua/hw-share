//! StarRiver session establishment, before any file names or content are disclosed.
// Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)
use super::wire::*;
use anyhow::{anyhow, bail, ensure, Context, Result};
use hw_share_contracts::{FileGrant, MAX_FILES};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Write, net::TcpStream, path::Path};

pub const PACKAGE: &str = "ohos.InterConnection.iShare";
const BUS: &str = "IShareEcologyAuthSession";

pub struct Session {
    pub key: [u8; 32],
    pub apple: bool,
}

pub struct Invitation {
    pub name: String,
    pub count: u64,
    pub bytes: u64,
}

pub fn encode(value: Value) -> Vec<u8> {
    let mut out = value.to_string().into_bytes();
    out.push(0);
    out
}
pub fn decode(bytes: &[u8]) -> Result<Value> {
    Ok(serde_json::from_slice(
        bytes.strip_suffix(&[0]).unwrap_or(bytes),
    )?)
}

fn hello(id: &Identity, ack: bool) -> Result<Vec<u8>> {
    let device = if ack {
        id.id.to_lowercase()
    } else {
        id.id.clone()
    };
    frame(
        8,
        u64::from(!ack),
        u32::from(ack),
        &encode(json!({
            "CODE":4,"DEVICE_ID":device,"PEER_NETWORK_ID":device,"API_VERSION":2,"PKG_NAME":PACKAGE,
            "SRC_BUS_NAME": if ack { PACKAGE } else { BUS }, "DST_BUS_NAME":BUS,"REQ_ID":"0","MTU_SIZE":39968,"ROUTE_TYPE":2
        })),
    )
}

fn exchange(mut socket: &TcpStream, expected: u8) -> Result<Vec<u8>> {
    for _ in 0..6 {
        let packet = read_frame(&mut socket)?;
        let (mode, _, body) = envelope(&packet)?;
        if mode == 2 {
            continue;
        }
        ensure!(mode == expected, "握手消息顺序有误");
        return Ok(body.to_vec());
    }
    bail!("设备未回应握手")
}

fn announce(files: &[FileGrant], name: &str, size: u64, apple: bool) -> Vec<u8> {
    let mut hist = BTreeMap::<String, usize>::new();
    let mut gallery = true;
    for file in files {
        let mut ext = Path::new(&file.name)
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or_default()
            .to_lowercase();
        gallery &= matches!(
            ext.as_str(),
            "jpg"
                | "jpeg"
                | "png"
                | "gif"
                | "webp"
                | "bmp"
                | "heic"
                | "heif"
                | "dng"
                | "tif"
                | "tiff"
                | "avif"
                | "mp4"
                | "mov"
                | "mkv"
                | "avi"
                | "3gp"
                | "m4v"
                | "webm"
                | "flv"
                | "wmv"
                | "mpg"
                | "mpeg"
                | "ts"
        );
        if apple && !ext.is_empty() {
            ext.insert(0, '.');
        }
        *hist.entry(ext).or_default() += 1;
    }
    let count = files.len().to_string();
    tlv(
        7,
        &[
            tlv(1, if gallery { b"0" } else { b"3" }),
            tlv(2, name.as_bytes()),
            tlv(3, count.as_bytes()),
            tlv(4, size.to_string().as_bytes()),
            tlv(5, b"0"),
            tlv(6, count.as_bytes()),
            tlv(7, json!(hist).to_string().as_bytes()),
            tlv(16, if apple { b"1" } else { b"0" }),
        ]
        .concat(),
    )
}

fn verify_recipient(expected: &str, info: &Value) -> Result<()> {
    let device = info["DEVICE_ID"]
        .as_str()
        .filter(|id| !id.is_empty())
        .context("对方未返回有效的设备标识，已停止发送。")?;
    if device.eq_ignore_ascii_case(expected) {
        return Ok(());
    }

    // OpenHarmony TransGetLocalDeviceId for IShareEcologyAuthSession uses
    // six hex digits of SHA-256 over the original UDID text, not decoded bytes.
    if info["CODE"] == 4
        && info["PKG_NAME"] == PACKAGE
        && info["ROUTE_TYPE"] != 2
        && expected.len() == 64
        && expected.bytes().all(|b| b.is_ascii_hexdigit())
        && device.len() == 6
    {
        let digest = Sha256::digest(expected.as_bytes());
        if device.eq_ignore_ascii_case(&hex::encode(&digest[..3])) {
            return Ok(());
        }
    }
    bail!("设备身份已变化，请重新选择。")
}

pub fn outgoing(
    mut socket: &TcpStream,
    id: &Identity,
    expected: &str,
    name: &str,
    files: &[FileGrant],
    total: u64,
) -> Result<Session> {
    socket.write_all(&hello(id, false)?)?;
    let ack = read_frame(&mut socket)?;
    ensure!(ack.module == 8 && ack.flags == 1, "对方未接受连接");
    let info = decode(&ack.body)?;
    verify_recipient(expected, &info)?;
    let apple = info["ROUTE_TYPE"] == 2;
    let fields = if apple {
        [tlv(1, b""), tlv(5, b"TRUE"), tlv(6, b"ENABLE")].concat()
    } else {
        [
            tlv(1, b"1"),
            tlv(2, b"1.0.0"),
            tlv(3, b"10.0"),
            tlv(4, b"AMD64"),
        ]
        .concat()
    };
    socket.write_all(&handshake(&id.hash, &tlv(2, &fields), 2)?)?;
    let response = read_frame(&mut socket)?;
    let (mode, _, cap) = envelope(&response)?;
    let mgf_sha1 = match mode {
        2 => !apple,
        0 if tlvs(cap)?
            .iter()
            .any(|(tag, b)| *tag == 1 && String::from_utf8_lossy(b).contains("next_recv")) =>
        {
            ensure!(envelope(&read_frame(&mut socket)?)?.0 == 2, "对方正忙");
            !apple
        }
        0 => {
            let fields = tlvs(cap)?
                .into_iter()
                .find(|x| x.0 == 3)
                .context("对端未回应能力协商")?
                .1;
            let version = tlvs(fields)?
                .into_iter()
                .find(|x| x.0 == 1)
                .map(|x| x.1)
                .unwrap_or(b"1");
            !apple && std::str::from_utf8(version)?.parse::<u32>().unwrap_or(0) & 1 != 0
        }
        _ => bail!("对方未回应能力协商"),
    };
    socket.write_all(&handshake(&id.hash, &tlv(6, &tlv(1, &id.der)), 3)?)?;
    let reply = exchange(socket, 0)?;
    let der = require(require(&reply, 6)?, 2)?;
    let challenge = random::<48>();
    let ciphertext = rsa_encrypt(der, &tlv(6, &tlv(3, &challenge)), mgf_sha1)?;
    socket.write_all(&rsa_frame(&id.hash, &ciphertext, 4)?)?;
    let sealed = id.decrypt(&exchange(socket, 3)?, mgf_sha1)?;
    let key = aes_open(
        &challenge[16..],
        &challenge[..16],
        require(require(&sealed, 6)?, 4)?,
    )?
    .try_into()
    .map_err(|_| anyhow!("无效的会话密钥长度"))?;
    let session = Session { key, apple };
    socket.write_all(&encrypted(
        &id.hash,
        &session.key,
        &announce(files, name, total, apple),
        5,
    )?)?;
    Ok(session)
}

fn parse_offer(body: &[u8], fallback: &str) -> Result<Invitation> {
    let data = require(body, 7)?;
    let mut name = fallback.to_string();
    let mut bytes = None;
    let mut count = 0;
    for (tag, v) in tlvs(data)? {
        match tag {
            2 => {
                let clean = super::label(std::str::from_utf8(v)?);
                if !clean.is_empty() {
                    name = clean;
                }
            }
            3 | 6 => count = count.max(std::str::from_utf8(v)?.parse::<u64>()?),
            4 => {
                ensure!(bytes.is_none(), "重复的大小字段");
                bytes = Some(std::str::from_utf8(v)?.parse::<u64>()?)
            }
            _ => {}
        }
    }
    ensure!((1..=MAX_FILES as u64).contains(&count), "文件数量超出范围");
    let bytes = bytes.context("邀请缺少文件大小")?;
    ensure!(bytes < (1 << 53), "文件总大小超出范围");
    Ok(Invitation { name, count, bytes })
}

pub fn incoming(
    mut socket: &TcpStream,
    id: &Identity,
    fallback: &str,
) -> Result<(Session, Invitation)> {
    let mut ignored = 0;
    let apple = loop {
        let first = read_frame(&mut socket)?;
        let obj = decode(&first.body)?;
        if obj["CODE"] == 4 {
            break obj["PKG_NAME"] == "com.huawei.nearby";
        }
        ensure!(
            ignored < 6 && (first.module == 1 || obj.get("AUTH_START_STATE").is_some()),
            "不支持的连接"
        );
        ignored += 1;
    };
    socket.write_all(&hello(id, true)?)?;
    require(&exchange(socket, 0)?, 2)?;
    socket.write_all(&handshake(&id.hash, &tlv(3, &tlv(1, b"")), 0)?)?;
    let peer = exchange(socket, 0)?;
    let der = require(require(&peer, 6)?, 1)?;
    socket.write_all(&handshake(&id.hash, &tlv(6, &tlv(2, &id.der)), 0)?)?;
    let challenge = id.decrypt(&exchange(socket, 3)?, false)?;
    let fields = require(require(&challenge, 6)?, 3)?;
    ensure!(fields.len() == 48, "无效的握手长度");
    let key = random::<32>();
    let sealed = aes_seal(&fields[16..], &fields[..16], &key)?;
    let ciphertext = rsa_encrypt(der, &tlv(6, &tlv(4, &sealed)), false)?;
    socket.write_all(&rsa_frame(&id.hash, &ciphertext, 0)?)?;
    let body = open(&read_frame(&mut socket)?, &key)?;
    Ok((Session { key, apple }, parse_offer(&body, fallback)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn harmony_ack(device: &str) -> Value {
        json!({"CODE": 4, "PKG_NAME": PACKAGE, "DEVICE_ID": device, "PEER_NETWORK_ID": ""})
    }

    #[test]
    fn harmony_short_id_matches_selected_udid() -> Result<()> {
        // Fixed vectors for the exact text on the wire, including its original case.
        for (block, short) in [
            ("0123456789ABCDEF", "0ea37c"),
            ("0123456789abcdef", "A8AE6E"),
            ("0123456789AbCdEf", "1f2604"),
        ] {
            let expected = super::super::discovery::selected_id(&block.repeat(4));
            verify_recipient(&expected, &harmony_ack(short))?;
        }
        Ok(())
    }

    #[test]
    fn harmony_short_id_rejects_wrong_session_or_identity() {
        let expected = "0123456789ABCDEF".repeat(4);
        for wrong in ["0ea37d", "012345", "0ea37", "0ea37c0", "A8AE6E", ""] {
            assert!(verify_recipient(&expected, &harmony_ack(wrong)).is_err());
        }
        for (key, value) in [
            ("CODE", json!(1)),
            ("PKG_NAME", json!("another.package")),
            ("ROUTE_TYPE", json!(2)),
            ("DEVICE_ID", Value::Null),
            ("DEVICE_ID", json!(123456)),
        ] {
            let mut ack = harmony_ack("0ea37c");
            ack[key] = value;
            ack["PEER_NETWORK_ID"] = json!(expected);
            assert!(verify_recipient(&expected, &ack).is_err());
        }
        assert!(verify_recipient("", &harmony_ack("")).is_err());
    }

    #[test]
    fn require_explicit_bounded_invitation() {
        for count in ["0", "4097", "-1", "abc"] {
            assert!(parse_offer(
                &tlv(7, &[tlv(3, count.as_bytes()), tlv(4, b"0")].concat()),
                "x"
            )
            .is_err());
        }
        assert!(parse_offer(&tlv(7, &tlv(3, b"1")), "x").is_err());
        assert_eq!(
            parse_offer(&tlv(7, &[tlv(3, b"1"), tlv(4, b"0")].concat()), "x")
                .unwrap()
                .bytes,
            0
        );
    }
}
