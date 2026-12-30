// StarRiver interoperability via Fenxiang / HiShare (PolyForm Noncommercial 1.0.0)
// Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)
//! CoAP POST /device_discover. The source address is authoritative, never the JSON.

use super::PORT;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::net::Ipv4Addr;

const URI: &[u8] = b"device_discover";
const SHARE: u64 = 256;

pub(super) struct Device {
    pub id: String,
    pub name: String,
    pub mobile: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Advert {
    pub id: String,
    pub name: String,
    pub host: Ipv4Addr,
    pub port: u16,
    pub kind: &'static str,
    pub accepts: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Message {
    Beacon,
    Query,
    Answer,
}

impl Device {
    pub fn encode(&self, local: Ipv4Addr, message: Message) -> Vec<u8> {
        let ip = local.to_string();
        let mut wire = Vec::with_capacity(512);
        let extended = if message == Message::Beacon {
            // NON, Uri-Host (3), Uri-Path (11). An IPv4 literal occupies at most 15 bytes.
            wire.extend([0x50, 2]);
            wire.extend(rand::random::<[u8; 2]>());
            let len = ip.len() as u8;
            wire.push(0x30 | len.min(13));
            if len >= 13 {
                wire.push(len - 13);
            }
            wire.extend(ip.as_bytes());
            wire.extend([0x8d, 2]);
            wire.extend(URI);
            // Compatibility summary field; never used to authenticate a peer.
            let summary = Sha1::digest(self.id.as_bytes());
            format!("summary:{summary:X},nbVer:9,OH:1,icon:1,abl:31,rssi:-58")
        } else {
            // CON, two-byte token, Uri-Path (11), Content-Format (12) = JSON.
            wire.extend([0x42, 2]);
            wire.extend(rand::random::<[u8; 4]>());
            wire.extend([0xbd, 2]);
            wire.extend(URI);
            wire.extend([0x11, 50]);
            "osType:2,nbVer:9,rssi:-58,abl:8".to_owned()
        };
        let mut payload = json!({
            "deviceId": json!({"UDID": self.id}).to_string(),
            "devicename": self.name,
            "type": if self.mobile {14} else {12},
            "hicomversion": "",
            "mode": if message == Message::Answer {10} else {1},
            "deviceHash": "",
            "serviceData": format!("port:{PORT},"),
            "extendServiceData": extended,
            "wlanIp": ip,
            "capabilityBitmap": [455],
            "bType": 5,
            "seqNo": rand::random::<u16>(),
        });
        if message == Message::Query {
            payload["coapUri"] = Value::String(format!("coap://{ip}/device_discover"));
        }
        wire.push(0xff);
        wire.extend(payload.to_string().as_bytes());
        wire
    }
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (value, rest) = input.split_at_checked(n)?;
    *input = rest;
    Some(value)
}

fn extended(input: &mut &[u8], nibble: u8) -> Option<usize> {
    match nibble {
        0..=12 => Some(usize::from(nibble)),
        13 => Some(13 + usize::from(take(input, 1)?[0])),
        14 => Some(269 + usize::from(u16::from_be_bytes(take(input, 2)?.try_into().ok()?))),
        _ => None,
    }
}

fn payload(mut bytes: &[u8]) -> Option<&[u8]> {
    let header = take(&mut bytes, 4)?;
    let token = usize::from(header[0] & 15);
    if !matches!(header[0] >> 4, 4 | 5) || header[1] != 2 || token > 8 {
        return None;
    }
    take(&mut bytes, token)?;
    let mut option = 0;
    let mut path = false;
    for index in 0..=16 {
        let b = take(&mut bytes, 1)?[0];
        if b == 0xff {
            return path.then_some(bytes.strip_suffix(&[0]).unwrap_or(bytes));
        }
        if index == 16 {
            return None;
        }
        option += extended(&mut bytes, b >> 4)?;
        let n = extended(&mut bytes, b & 15)?;
        let value = take(&mut bytes, n)?;
        if option == 11 {
            if path || value != URI {
                return None;
            }
            path = true;
        }
    }
    None
}

fn display_name(name: &str) -> String {
    let visible: String = name
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c,
                    '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' |
                    '\u{2060}'..='\u{206f}' | '\u{feff}'
                )
        })
        .take(80)
        .collect();
    match visible.trim() {
        "" => "未命名设备".to_owned(),
        s => s.to_owned(),
    }
}

pub(super) fn decode(bytes: &[u8], host: Ipv4Addr) -> Option<(Advert, Option<[u8; 4]>)> {
    let data: Value = serde_json::from_slice(payload(bytes)?).ok()?;
    if data["bType"].as_u64()? != 5 || data["wlanIp"].as_str()?.parse::<Ipv4Addr>().ok()? != host {
        return None;
    }
    let caps = data["capabilityBitmap"].as_array()?.first()?.as_u64()?;
    let port = data["serviceData"].as_str()?.split(',').find_map(|part| {
        let (field, raw) = part.trim().split_once(':')?;
        if !field.eq_ignore_ascii_case("port") {
            return None;
        }
        raw.trim().parse::<u16>().ok().filter(|p| *p != 0)
    })?;
    let did: Value = serde_json::from_str(data["deviceId"].as_str()?).ok()?;
    let id = did["UDID"].as_str()?.trim();
    if id.is_empty() || id.len() > 256 || id.chars().any(char::is_control) {
        return None;
    }
    let advert = Advert {
        id: id.to_owned(),
        host,
        port,
        name: display_name(data["devicename"].as_str().unwrap_or_default()),
        kind: match data["type"].as_u64() {
            Some(12) => "computer",
            Some(14) => "phone",
            Some(17) => "tablet",
            _ => "unknown",
        },
        accepts: caps & SHARE != 0,
    };
    let ack = (bytes[0] >> 4 == 4).then_some([0x60, 0, bytes[2], bytes[3]]);
    Some((advert, ack))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_confirmable_query_and_optional_terminator() {
        let host = Ipv4Addr::new(10, 0, 0, 3);
        let mut packet = b"\x42\x02\xab\xcd\xfe\xff\xbd\x02device_discover\x11\x32\xff".to_vec();
        packet.extend(br#"{"deviceId":"{\"UDID\":\"A6C02D\"}","devicename":"Pad\u202e\n","wlanIp":"10.0.0.3","type":17,"bType":5,"serviceData":"foo:1,port:5684,","capabilityBitmap":[455]}"#);
        packet.push(0);
        let (peer, ack) = decode(&packet, host).unwrap();
        assert_eq!(peer.id, "A6C02D");
        assert_eq!(peer.kind, "tablet");
        assert_eq!(peer.name, "Pad");
        assert!(peer.accepts);
        assert_eq!(ack, Some([0x60, 0, 0xab, 0xcd]));
        assert!(decode(&packet, Ipv4Addr::LOCALHOST).is_none());
        packet[8] = b'X';
        assert!(decode(&packet, host).is_none());
    }

    #[test]
    fn beacons_queries_and_answers_round_trip_and_reject_truncation() {
        for host in [
            Ipv4Addr::new(10, 0, 0, 1),
            Ipv4Addr::new(192, 168, 123, 145),
        ] {
            for m in [Message::Beacon, Message::Query, Message::Answer] {
                let device = Device {
                    id: "ABCDEF012345".into(),
                    name: "分享📱".into(),
                    mobile: true,
                };
                let packet = device.encode(host, m);
                let (peer, ack) = decode(&packet, host).unwrap();
                assert_eq!(peer.name, device.name);
                assert_eq!(peer.id, device.id);
                assert_eq!(peer.port, PORT);
                assert_eq!(peer.kind, "phone");
                assert_eq!(ack.is_some(), m != Message::Beacon);
                for end in 0..packet.len() {
                    assert!(decode(&packet[..end], host).is_none());
                }
            }
        }
    }
}
