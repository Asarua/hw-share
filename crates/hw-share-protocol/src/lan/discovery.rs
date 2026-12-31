// StarRiver interoperability via Fenxiang / HiShare (PolyForm Noncommercial 1.0.0)
// Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)
//! IPv4 discovery runs only while sharing is enabled. A webview selection
//! identifies one observation, not a reusable device ID or network address.

mod coap;
mod interfaces;

use super::wire::Identity;
use anyhow::{anyhow, Context, Result};
use coap::{Advert, Device, Message};
use hw_share_contracts::Peer;
use interfaces::{route, Subnet};
use std::{
    collections::HashMap,
    io::ErrorKind,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const PORT: u16 = 5684;
const TTL: Duration = Duration::from_secs(18);
const POLL: Duration = Duration::from_millis(150);
const MAX_PEERS: usize = 128;

struct Seen {
    advert: Advert,
    last: Instant,
    token: String,
}

impl Seen {
    fn view(&self) -> Peer {
        Peer {
            id: self.token.clone(),
            host: self.advert.host.to_string(),
            port: self.advert.port,
            name: self.advert.name.clone(),
            kind: self.advert.kind,
        }
    }
}

#[derive(Default)]
struct Book {
    entries: Vec<Seen>,
}

impl Book {
    fn prune(&mut self, now: Instant) {
        self.entries.retain(|s| now.duration_since(s.last) <= TTL);
    }

    fn observe(&mut self, advert: Advert, now: Instant) {
        self.prune(now);
        // A changed port, name, role or acceptance flag revokes the old choice.
        let same =
            |s: &Seen| s.advert.host == advert.host && s.advert.id.eq_ignore_ascii_case(&advert.id);
        if let Some(s) = self.entries.iter_mut().find(|s| same(s)) {
            s.last = now;
            if s.advert != advert {
                s.token.clear();
                s.advert = advert;
            }
            return;
        }
        // An identity seen at two addresses or a reused address is ambiguous.
        // Invalidate both tokens even if one side expires before the UI polls.
        for s in &mut self.entries {
            if s.advert.id.eq_ignore_ascii_case(&advert.id) || s.advert.host == advert.host {
                s.token.clear();
            }
        }
        if self.entries.len() < MAX_PEERS {
            self.entries.push(Seen {
                advert,
                last: now,
                token: String::new(),
            });
        }
    }

    fn peers(&mut self, now: Instant) -> Vec<Peer> {
        self.prune(now);
        let mut by_id = HashMap::new();
        let mut by_host = HashMap::new();
        for s in &self.entries {
            *by_id.entry(s.advert.id.to_ascii_lowercase()).or_insert(0) += 1;
            *by_host.entry(s.advert.host).or_insert(0) += 1;
        }
        let mut peers = Vec::new();
        for s in &mut self.entries {
            if !s.advert.accepts
                || by_id[&s.advert.id.to_ascii_lowercase()] != 1
                || by_host[&s.advert.host] != 1
            {
                s.token.clear();
                continue;
            }
            if s.token.is_empty() {
                s.token = format!("{:032x}", rand::random::<u128>());
            }
            peers.push(s.view());
        }
        peers.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.host.cmp(&b.host)));
        peers
    }

    fn resolve(&mut self, peer: &Peer, now: Instant) -> Option<String> {
        self.prune(now);
        self.entries
            .iter()
            .find(|s| !s.token.is_empty() && s.token == peer.id && s.view() == *peer)
            .map(|s| s.advert.id.clone())
    }
}

struct Shared {
    stopped: AtomicBool,
    scan: AtomicBool,
    networks: Mutex<Vec<Subnet>>,
    book: Mutex<Book>,
}

pub struct Discovery {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Discovery {
    pub fn start(identity: &Identity, name: &str, mobile: bool) -> Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))
            .context("无法绑定局域网发现端口 UDP 5684")?;
        socket.set_broadcast(true)?;
        socket.set_read_timeout(Some(POLL))?;
        socket.set_write_timeout(Some(POLL))?;
        let shared = Arc::new(Shared {
            stopped: AtomicBool::new(false),
            scan: AtomicBool::new(true),
            networks: Mutex::new(interfaces::active()),
            book: Mutex::new(Book::default()),
        });
        let device = Device {
            id: identity.id.clone(),
            name: name.trim().chars().take(60).collect(),
            mobile,
        };
        let worker_state = shared.clone();
        let worker = thread::Builder::new()
            .name("lan-discovery".into())
            .spawn(move || run(&worker_state, socket, device))?;
        Ok(Self {
            shared,
            worker: Mutex::new(Some(worker)),
        })
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.shared.book.lock().unwrap().peers(Instant::now())
    }

    pub fn scan(&self) {
        self.shared.book.lock().unwrap().entries.clear();
        self.shared.scan.store(true, Ordering::Release);
    }

    pub fn resolve(&self, peer: &Peer) -> Result<String> {
        // Recheck the adapter just before connecting, even between periodic refreshes.
        let current = interfaces::active();
        if *self.shared.networks.lock().unwrap() != current {
            self.scan();
        }
        self.shared
            .book
            .lock()
            .unwrap()
            .resolve(peer, Instant::now())
            .ok_or_else(|| anyhow!("设备已离线或地址发生变化，请重新选择。"))
    }

    pub fn allows(&self, remote: IpAddr) -> bool {
        match remote {
            IpAddr::V4(ip) => {
                ip.is_loopback() || route(&self.shared.networks.lock().unwrap(), ip).is_some()
            }
            _ => false,
        }
    }

    pub fn name_for(&self, remote: IpAddr) -> Option<String> {
        let mut book = self.shared.book.lock().unwrap();
        book.prune(Instant::now());
        let mut found = book
            .entries
            .iter()
            .filter(|s| IpAddr::V4(s.advert.host) == remote);
        let name = found.next()?.advert.name.clone();
        found.next().is_none().then_some(name)
    }

    pub fn stop(&self) {
        self.shared.stopped.store(true, Ordering::Release);
        if let Some(worker) = self.worker.lock().unwrap().take() {
            let _ = worker.join();
        }
        self.shared.book.lock().unwrap().entries.clear();
        self.shared.networks.lock().unwrap().clear();
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(state: &Shared, socket: UdpSocket, device: Device) {
    let mut networks: Vec<Subnet> = Vec::new();
    let group = Ipv4Addr::new(224, 0, 0, 1);
    let mut next_refresh = Instant::now();
    let mut next_beacon = next_refresh;
    let mut next_query = next_refresh;
    let mut answers: HashMap<Ipv4Addr, Instant> = HashMap::new();
    let mut buf = [0u8; 8192];
    while !state.stopped.load(Ordering::Acquire) {
        let now = Instant::now();
        let force = state.scan.swap(false, Ordering::AcqRel);
        if force || now >= next_refresh {
            next_refresh = now + Duration::from_secs(5);
            let current = interfaces::active();
            if force || networks != current {
                for nic in &networks {
                    let _ = socket.leave_multicast_v4(&group, &nic.local);
                }
                networks = current;
                *state.networks.lock().unwrap() = networks.clone();
                state.book.lock().unwrap().entries.clear();
                answers.clear();
                for nic in &networks {
                    let _ = socket.join_multicast_v4(&group, &nic.local);
                }
                next_beacon = now;
                next_query = now;
            }
        }
        if now >= next_beacon {
            next_beacon = now + Duration::from_millis(900);
            answers.retain(|_, seen| now.duration_since(*seen) < Duration::from_secs(2));
            let query = now >= next_query;
            if query {
                let mut book = state.book.lock().unwrap();
                book.prune(now);
                next_query =
                    now + Duration::from_millis(if book.entries.is_empty() { 1500 } else { 8000 });
            }
            for nic in &networks {
                if state.stopped.load(Ordering::Acquire) {
                    return;
                }
                let target = (nic.broadcast(), PORT);
                let _ = socket.send_to(&device.encode(nic.local, Message::Beacon), target);
                if query {
                    let _ = socket.send_to(&device.encode(nic.local, Message::Query), target);
                }
            }
        }
        let (n, host) = match socket.recv_from(&mut buf) {
            Ok((n, SocketAddr::V4(source))) if n < buf.len() => (n, *source.ip()),
            Err(e)
                if !matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            _ => continue,
        };
        if state.stopped.load(Ordering::Acquire) {
            break;
        }
        let Some(nic) = route(&networks, host) else {
            continue;
        };
        let Some((advert, ack)) = coap::decode(&buf[..n], host) else {
            continue;
        };
        if advert.id.eq_ignore_ascii_case(&device.id) {
            continue;
        }
        let now = Instant::now();
        state.book.lock().unwrap().observe(advert, now);
        if let Some(ack) = ack {
            let _ = socket.send_to(&ack, (host, PORT));
        }
        if answers.len() < MAX_PEERS
            && answers
                .get(&host)
                .is_none_or(|t| now.duration_since(*t) >= Duration::from_secs(2))
        {
            answers.insert(host, now);
            let _ = socket.send_to(&device.encode(nic.local, Message::Answer), (host, PORT));
        }
    }
}

// Exercise the same ID path as a selection in the UI, without advertising on the LAN.
#[cfg(test)]
pub(super) fn selected_id(id: &str) -> String {
    let host = Ipv4Addr::new(192, 168, 1, 12);
    let device = Device {
        id: id.into(),
        name: "Phone".into(),
        mobile: true,
    };
    let packet = device.encode(host, Message::Answer);
    let (advert, _) = coap::decode(&packet, host).unwrap();
    let now = Instant::now();
    let mut book = Book::default();
    book.observe(advert, now);
    let peer = book.peers(now).pop().unwrap();
    book.resolve(&peer, now).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advert(id: &str, host: u8) -> Advert {
        Advert {
            id: id.into(),
            name: "Phone".into(),
            kind: hw_share_contracts::PeerKind::Phone,
            host: Ipv4Addr::new(192, 168, 1, host),
            port: PORT,
            accepts: true,
        }
    }

    #[test]
    fn stable_choice_only_while_entire_advert_matches() {
        let mut book = Book::default();
        let now = Instant::now();
        book.observe(advert("A", 12), now);
        let chosen = book.peers(now).pop().unwrap();
        assert_ne!(chosen.id, "A");
        book.observe(advert("A", 12), now);
        assert_eq!(book.resolve(&chosen, now).as_deref(), Some("A"));
        let mut fake = chosen.clone();
        fake.port += 1;
        assert!(book.resolve(&fake, now).is_none());
        let mut change = advert("A", 12);
        change.accepts = false;
        book.observe(change, now);
        assert!(book.peers(now).is_empty());
        book.observe(advert("A", 12), now);
        assert!(book.resolve(&chosen, now).is_none());
        let refreshed = book.peers(now).pop().unwrap();
        assert_ne!(refreshed.id, chosen.id);
        assert!(book
            .resolve(&refreshed, now + TTL + Duration::from_secs(1))
            .is_none());
    }

    #[test]
    fn ambiguous_endpoint_or_identity_revokes_selection() {
        for conflict in [advert("B", 1), advert("a", 2)] {
            let mut book = Book::default();
            let now = Instant::now();
            book.observe(advert("A", 1), now);
            let peer = book.peers(now).pop().unwrap();
            book.observe(conflict, now);
            assert!(book.resolve(&peer, now).is_none());
            assert!(book.peers(now).is_empty());
            book.observe(advert("A", 1), now + TTL);
            assert_ne!(book.peers(now + TTL + POLL)[0].id, peer.id);
        }
    }
}
