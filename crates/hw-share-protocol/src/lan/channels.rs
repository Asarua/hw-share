//! StarRiver control, preview and data channels. Channels are always bound to
//! the selected peer's IP. An invitation cannot redirect a connection elsewhere.
// Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)
use super::{
    auth::{decode, encode, Invitation, Session, PACKAGE},
    dfile,
    wire::*,
    Job,
};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use hw_share_contracts::FileGrant;
use serde_json::{json, Value};
use std::{
    io::{self, Write},
    net::{IpAddr, TcpListener, TcpStream},
    sync::Arc,
    time::{Duration, Instant},
};
const META: u32 = 0xffff0002;
const META_ACK: u32 = 0xffff0008;
const DATA: u32 = 0xffff0004;
const BYTE_BUS: &str = "IShareReceiverBytesSession";
const FILE_BUS: &str = "IShareReceiverFileSession";
type Key = [u8; 32];

pub struct Control<'a> {
    tcp: &'a TcpStream,
    id: &'a Identity,
    name: &'a str,
    job: &'a Job,
    session: Session,
    local: IpAddr,
    peer: IpAddr,
    seq: u64,
    mobile: bool,
}
struct Preview {
    tcp: Arc<TcpStream>,
    key: Key,
}

fn key_of(v: &Value) -> Result<Key> {
    let bytes = STANDARD.decode(v["SESSION_KEY"].as_str().context("缺少通道密钥")?)?;
    Ok(bytes.as_slice().try_into()?)
}
fn command(tag: u32, body: &[u8]) -> Vec<u8> {
    tlv(1, &tlv(tag, body))
}
fn address(tag: u32, ip: IpAddr) -> Vec<u8> {
    let ip = ip.to_string();
    if tag == 10 {
        return tlv(10, &tlv(1, ip.as_bytes()));
    }
    tlv(
        tag,
        &[
            tlv(1, b""),
            tlv(2, b""),
            tlv(3, if tag == 5 { b"true" } else { b"" }),
            tlv(4, ip.as_bytes()),
        ]
        .concat(),
    )
}
fn ticket() -> u64 {
    u64::from_le_bytes(random())
}
fn pending(socket: &TcpStream) -> Result<bool> {
    socket.set_read_timeout(Some(Duration::from_millis(35)))?;
    let ready = socket.peek(&mut [0u8]);
    socket.set_read_timeout(Some(Duration::from_secs(15)))?;
    match ready {
        Ok(0) => bail!("对端已断开连接。"),
        Ok(_) => Ok(true),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            Ok(false)
        }
        Err(e) => Err(e.into()),
    }
}
fn raw_channel(mut tcp: &TcpStream, key: &Key) -> Result<(Header, Vec<u8>)> {
    let f = read_frame(&mut tcp)?;
    open_channel(
        &Frame::wrapped(21, frame(f.module, f.seq, f.flags, &f.body)?),
        key,
    )
}
impl Preview {
    fn send(&mut self, ctl: &Control, seq: u32, data: &[u8]) -> Result<()> {
        let inner = encrypted_envelope(&ctl.id.hash, &ctl.session.key, data)?;
        self.tcp
            .as_ref()
            .write_all(&bytes_frame(&self.key, &inner, seq)?)?;
        Ok(())
    }
    fn read(&mut self, ctl: &Control) -> Result<Vec<u8>> {
        let (_, body) = read_bytes(&mut self.tcp.as_ref(), &self.key)?;
        open(&Frame::wrapped(9, body), &ctl.session.key)
    }
    fn announce(&mut self, ctl: &Control, files: &[FileGrant]) -> Result<()> {
        let names = files
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>()
            .join("|");
        // Do not disclose the original modification times or local paths.
        let times = vec![hw_share_contracts::now(); files.len()];
        let meta =
            json!({"date_added":times,"date_taken":times,"detail_time":vec!["";files.len()]});
        self.send(
            ctl,
            0,
            &tlv(
                8,
                &[
                    tlv(11, names.as_bytes()),
                    tlv(13, meta.to_string().as_bytes()),
                ]
                .concat(),
            ),
        )
    }
    fn wait_ok(&mut self, ctl: &mut Control, prior: bool) -> Result<()> {
        if prior {
            return Ok(());
        }
        let (mut accepted, mut echoed) = (true, false);
        let deadline = Instant::now() + Duration::from_secs(if ctl.session.apple { 2 } else { 12 });
        while Instant::now() < deadline {
            ctl.job.check()?;
            if pending(&self.tcp)? && ctl.handle(&self.read(ctl)?, &mut accepted, &mut echoed)? {
                return Ok(());
            }
            if pending(ctl.tcp)? {
                let f = read_frame(&mut ctl.tcp)?;
                if f.module == 9
                    && ctl.handle(&open(&f, &ctl.session.key)?, &mut accepted, &mut echoed)?
                {
                    return Ok(());
                }
            }
        }
        // Some Apple peers do not send previewOK, but did send user_confirm.
        ensure!(ctl.session.apple, "等待对端确认文件清单超时。");
        Ok(())
    }
}

impl<'a> Control<'a> {
    pub fn new(
        tcp: &'a TcpStream,
        id: &'a Identity,
        name: &'a str,
        mobile: bool,
        job: &'a Job,
        session: Session,
    ) -> Result<Self> {
        let local = tcp.local_addr()?.ip();
        let peer = tcp.peer_addr()?.ip();
        Ok(Self {
            tcp,
            id,
            name,
            mobile,
            job,
            session,
            local,
            peer,
            seq: 6,
        })
    }
    fn emit(&mut self, body: &[u8]) -> Result<()> {
        self.tcp.write_all(&encrypted(
            &self.id.hash,
            &self.session.key,
            body,
            self.seq,
        )?)?;
        self.seq += 1;
        Ok(())
    }
    fn channel(&mut self, h: Header, body: &[u8]) -> Result<()> {
        self.tcp
            .write_all(&channel(&self.session.key, h, body, self.seq)?)?;
        self.seq += 1;
        Ok(())
    }
    fn meta(&mut self, reply: Option<Header>, receiver: bool) -> Result<()> {
        let h = match reply {
            Some(header) if !receiver && !self.session.apple => header,
            _ => (META, 5, ticket(), 0, 0),
        };
        let mut msg = json!({"DEVICE_NAME":self.name, "DEVICE_TYPE_ID":super::device_type(self.mobile),
            "META_NODE_ID":if receiver{&self.id.hash_sha256}else{&self.id.node},"FLAG":100});
        // Harmony peers select the extended preview header if we advertise
        // concurrent meta sessions. raw_channel uses the standard 24-byte header.
        if self.session.apple {
            msg["META_AUTH_CAPA"] = json!(1);
            msg["TOKEN_ID"] = json!(format!("{:064}", 1));
        }
        self.channel(h, msg.to_string().as_bytes())?;
        self.channel((META_ACK, 5, h.2, 0, 0), b"META_DEVICE_INFO_ACK\0")
    }
    fn handle(&mut self, body: &[u8], accepted: &mut bool, echoed: &mut bool) -> Result<bool> {
        let mut preview = false;
        for (tag, value) in tlvs(body)? {
            match tag {
                1 => {
                    for (_, cmd) in tlvs(value)? {
                        match cmd {
                            b"user_reject" | b"receiverCancel" | b"senderCancel" => {
                                bail!("对方拒绝或取消了本次传输。")
                            }
                            b"user_confirm" => *accepted = true,
                            b"previewOK" => preview = true,
                            _ => {}
                        }
                    }
                }
                4 => self.emit(&address(5, self.local))?,
                10 if !*echoed => {
                    *echoed = true;
                    self.emit(&address(10, self.local))?;
                }
                _ => {}
            }
        }
        Ok(preview)
    }
    fn dial(&self, msg: &Value, ip_field: &str) -> Result<Arc<TcpStream>> {
        let addr = msg[ip_field]
            .as_str()
            .context("缺少通道地址")?
            .parse::<IpAddr>()?;
        ensure!(addr == self.peer, "设备地址已改变，请重新选择。");
        let port = u16::try_from(msg["P2P_PORT"].as_u64().context("无效端口")?)?;
        ensure!(port > 0, "无效端口");
        self.job.connect((addr, port).into())
    }
    fn accept_channel(&mut self, h: Header, mut reply: Value) -> Result<Arc<TcpStream>> {
        let server = TcpListener::bind((self.local, 0))?;
        server.set_nonblocking(true)?;
        reply["P2P_PORT"] = json!(server.local_addr()?.port());
        self.channel((DATA, h.1, h.2, 1, 0), &encode(reply))?;
        let until = Instant::now() + Duration::from_secs(15);
        while Instant::now() < until {
            self.job.check()?;
            match server.accept() {
                Ok((socket, remote)) if remote.ip() == self.peer => return self.job.track(socket),
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(12))
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!("连接数据通道超时")
    }
    fn request(&self, byte: bool, key: &Key) -> Vec<u8> {
        let apple = self.session.apple;
        let sender = if byte {
            "IShareSenderBytesSession"
        } else {
            "IShareSenderFileSession"
        };
        let mut msg = json!({"CODE":if byte{1}else{1538},"API_VERSION":2,
            "BUS_NAME":if byte{BYTE_BUS}else{FILE_BUS},
            "CLIENT_BUS_NAME":if apple{format!("{}_{}",sender,self.id.id)}else{sender.into()},
            "PKG_NAME":PACKAGE,"TRANS_CAPABILITY":if apple{19}else{0},
            "DEVICE_ID":if apple{&self.id.node}else{&self.id.id},
            "BUSINESS_TYPE":if !byte{3}else if apple{2}else{1},"SESSION_KEY":STANDARD.encode(key)});
        let rest = if byte {
            json!({"MTU_SIZE":4194304,"ROUTE_TYPE":2,"TRANS_FLAGS":2})
        } else {
            json!({"MY_CHANNEL_ID":if apple{2}else{1},"MY_IP":self.local,"CHANNEL_TYPE":1,
                "STREAM_TYPE":if apple{0}else{255},"UDP_CONN_TYPE":1,"UDP_CHANNEL_CAPABILITY":0})
        };
        msg.as_object_mut()
            .unwrap()
            .extend(rest.as_object().unwrap().clone());
        encode(msg)
    }
    fn connect_preview(&self, msg: &Value) -> Result<Preview> {
        let tcp = self.dial(msg, "P2P_IP")?;
        let key = random::<32>();
        let flags = if self.session.apple { 0x90 } else { 0x94 };
        let hello = channel(
            &self.session.key,
            (MAGIC, 6, ticket(), flags, 0),
            &self.request(true, &key),
            0,
        )?;
        tcp.as_ref().write_all(&hello[24..])?;
        let (h, _) = raw_channel(&tcp, &self.session.key)?;
        ensure!(h.1 == 6, "字节通道握手失败");
        Ok(Preview { tcp, key })
    }
    fn accept_preview(&mut self, h: Header) -> Result<Preview> {
        let tcp =
            self.accept_channel(h, json!({"CODE":3,"P2P_IP":self.local,"PROTOCOL_TYPE":4}))?;
        let (header, body) = raw_channel(&tcp, &self.session.key)?;
        let obj = decode(&body)?;
        ensure!(
            header.1 == 6 && obj["CODE"] == 1 && obj["BUS_NAME"] == BYTE_BUS,
            "无效的字节通道"
        );
        let key = key_of(&obj)?;
        let apple = self.session.apple;
        let mut msg = json!({"API_VERSION":2,"CODE":1,"DEVICE_ID":if apple{""}else{&self.id.hash_sha256},
            "MTU_SIZE":if apple{4194304}else{1048576},"PKG_NAME":PACKAGE,"TRANS_CAPABILITY":0});
        if !apple {
            msg["AUTH_STATE"] = json!("");
        }
        let ack = channel(
            &self.session.key,
            (header.0, 6, header.2, header.3 | 1, 0),
            &encode(msg),
            0,
        )?;
        tcp.as_ref().write_all(&ack[24..])?;
        Ok(Preview { tcp, key })
    }

    pub fn send(
        &mut self,
        files: &[FileGrant],
        progress: &mut dyn FnMut(&str, u64) -> Result<()>,
    ) -> Result<()> {
        let mut confirmed = false;
        let mut echoed = false;
        let mut sent_meta = false;
        let mut preview = None;
        let mut preview_ok = false;
        let file_key = random::<32>();
        let mut rendezvous = None;
        self.tcp.set_read_timeout(Some(Duration::from_secs(40)))?;
        for _ in 0..64 {
            self.job.check()?;
            let f = read_frame(&mut self.tcp)?;
            if f.module == 9 {
                let was = confirmed;
                preview_ok |=
                    self.handle(&open(&f, &self.session.key)?, &mut confirmed, &mut echoed)?;
                if confirmed && !was {
                    self.emit(&address(4, self.local))?;
                    self.emit(&address(10, self.local))?;
                    if self.session.apple {
                        self.meta(None, false)?;
                        sent_meta = true;
                    }
                }
                continue;
            }
            ensure!(confirmed, "对方尚未同意接收。");
            if f.body.is_empty() {
                continue;
            }
            let (h, payload) = open_channel(&f, &self.session.key)?;
            match (h.0, h.1, h.3) {
                (META, _, _) if !sent_meta => {
                    self.meta(Some(h), false)?;
                    sent_meta = true;
                }
                (META_ACK, _, _) if rendezvous.is_none() => {
                    let server = TcpListener::bind((self.local, 0))?;
                    let body = encode(
                        json!({"CODE":3,"P2P_IP":self.local,"P2P_PORT":server.local_addr()?.port(),"PROTOCOL_TYPE":4}),
                    );
                    self.channel((DATA, 16, ticket(), 0, 0), &body)?;
                    rendezvous = Some(server);
                }
                (DATA, 16, 1) if rendezvous.is_some() && preview.is_none() => {
                    let mut p = self.connect_preview(&decode(&payload)?)?;
                    if self.session.apple {
                        p.announce(self, files)?;
                    }
                    preview = Some(p);
                    self.channel((DATA, 17, ticket(), 0, 0), &self.request(false, &file_key))?;
                }
                (DATA, 17, 1) => {
                    let mut p = preview.take().context("缺少字节通道")?;
                    let stream = self.dial(&decode(&payload)?, "MY_IP")?;
                    let session = dfile::setup_send(&stream, &file_key, self.session.apple)?;
                    if !self.session.apple {
                        p.announce(self, files)?;
                    }
                    p.wait_ok(self, preview_ok)?;
                    progress(&files[0].name, 0)?;
                    dfile::send(&stream, &session, files, progress)?;
                    return Ok(());
                }
                _ => {}
            }
        }
        bail!("对方未建立数据通道。")
    }

    pub fn decide(&mut self, accepted: bool) -> Result<()> {
        self.emit(&command(
            1,
            if accepted {
                b"user_confirm"
            } else {
                b"user_reject"
            },
        ))
    }

    pub fn receive(
        &mut self,
        invite: &Invitation,
        receipt: &mut dfile::Receipt<'_>,
        progress: &mut dyn FnMut(&str, u64) -> Result<()>,
    ) -> Result<()> {
        let mut preview = None;
        let mut accepted = true;
        let mut echoed = false;
        let mut meta = false;
        for _ in 0..64 {
            self.job.check()?;
            let f = read_frame(&mut self.tcp)?;
            if f.module == 9 {
                self.handle(&open(&f, &self.session.key)?, &mut accepted, &mut echoed)?;
                if echoed && !meta && self.session.apple {
                    self.meta(None, true)?;
                    meta = true;
                }
                continue;
            }
            if f.body.is_empty() {
                continue;
            }
            let (h, body) = open_channel(&f, &self.session.key)?;
            match (h.0, h.1, h.3) {
                (META, _, _) if !meta => {
                    self.meta(Some(h), true)?;
                    meta = true;
                }
                (DATA, 16, 0) if preview.is_none() => {
                    ensure!(decode(&body)?["CODE"] == 3, "无效的通道请求");
                    preview = Some(self.accept_preview(h)?);
                }
                (DATA, 17, 0) => {
                    let mut p = preview.take().context("缺少字节通道")?;
                    let msg = decode(&body)?;
                    ensure!(
                        msg["CODE"] == 1538 && msg["BUS_NAME"] == FILE_BUS,
                        "无效的文件通道请求"
                    );
                    let key = key_of(&msg)?;
                    let reply = json!({"MY_CHANNEL_ID":1,"MY_IP":self.local,"CODE":1538,"STREAM_TYPE":255,
                        "PKG_NAME":PACKAGE,"BUSINESS_TYPE":3,"API_VERSION":0,"TRANS_CAPABILITY":0,"UDP_CHANNEL_CAPABILITY":0});
                    let stream = self.accept_channel(h, reply)?;
                    let session = dfile::setup_receive(&stream, &key, self.session.apple)?;
                    let list = p.read(self)?;
                    require(&list, 8)?;
                    let ok = command(8, b"previewOK");
                    if list.len() >= 1000 {
                        self.emit(&ok)?;
                    } else {
                        p.send(self, 0, &ok)?;
                    }
                    let mut last = Instant::now();
                    let mut seq = 1;
                    dfile::receive(
                        &stream,
                        &session,
                        receipt,
                        invite.count,
                        invite.bytes,
                        &mut |name, n| {
                            progress(name, n)?;
                            if n < invite.bytes && last.elapsed() >= Duration::from_secs(1) {
                                let percent = format!(
                                    "dfileRecvPercent#{:.6}",
                                    100. * n as f64 / invite.bytes as f64
                                );
                                p.send(self, seq, &command(9, percent.as_bytes()))?;
                                last = Instant::now();
                                seq += 1;
                            }
                            Ok(())
                        },
                    )?;
                    let _ = p.send(self, seq, &command(9, b"dfileRecvPercent#100.000000"));
                    return Ok(());
                }
                _ => {}
            }
        }
        bail!("未能建立文件通道。")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receiver_advertises_only_the_peers_preview_profile() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let id = Identity::load(&temp.path().join("test.pem"))?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let job = Job::default();
        let client = job.connect(listener.local_addr()?)?;
        let server = job.track(listener.accept()?.0)?;
        let key = random::<32>();
        for apple in [false, true] {
            let session = Session { key, apple };
            let mut ctl = Control::new(&server, &id, "Desktop", false, &job, session)?;
            ctl.meta(Some((META, 5, 7, 0, 0)), true)?;
            let (header, body) = open_channel(&read_frame(&mut client.as_ref())?, &key)?;
            assert_eq!(header.0, META);
            let info = decode(&body)?;
            assert_eq!(info["META_NODE_ID"], id.hash_sha256);
            assert_eq!(info.get("META_AUTH_CAPA").is_some(), apple);
            assert_eq!(info.get("TOKEN_ID").is_some(), apple);
            let (ack, _) = open_channel(&read_frame(&mut client.as_ref())?, &key)?;
            assert_eq!((ack.0, ack.2), (META_ACK, header.2));
        }
        Ok(())
    }
}
