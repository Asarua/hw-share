// StarRiver interoperability via Fenxiang / HiShare (PolyForm Noncommercial 1.0.0)
// Required Notice: Copyright (c) 2026 LCH (https://github.com/SoulLinkIly/HiShare)
//! Only this adapter enumerates system interfaces. Do not fall back to
//! 255.255.255.255 on failure: doing so would also advertise on tunnels.

use if_addrs::{get_if_addrs, IfAddr};
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Subnet {
    pub local: Ipv4Addr,
    mask: u32,
}

impl Subnet {
    fn new(local: Ipv4Addr, mask: Ipv4Addr) -> Option<Self> {
        let mask = u32::from(mask);
        let prefix = mask.leading_ones();
        if !(1..=30).contains(&prefix) || prefix != mask.count_ones() || !lan_address(local) {
            return None;
        }
        let subnet = Self { local, mask };
        subnet.contains(local).then_some(subnet)
    }

    fn network(self) -> u32 {
        u32::from(self.local) & self.mask
    }

    pub fn broadcast(self) -> Ipv4Addr {
        Ipv4Addr::from(self.network() | !self.mask)
    }

    fn contains(self, ip: Ipv4Addr) -> bool {
        u32::from(ip) & self.mask == self.network()
            && u32::from(ip) != self.network()
            && ip != self.broadcast()
    }
}

pub(super) fn route(interfaces: &[Subnet], remote: Ipv4Addr) -> Option<Subnet> {
    if !lan_address(remote) || interfaces.iter().any(|s| s.local == remote) {
        return None;
    }
    interfaces
        .iter()
        .copied()
        .filter(|s| s.contains(remote))
        .max_by_key(|s| s.mask)
}

fn lan_address(ip: Ipv4Addr) -> bool {
    !matches!(
        ip.octets(),
        [0 | 127 | 224..=255, ..]
            | [100, 64..=127, ..]
            | [169, 254, ..]
            | [198, 18..=19, ..]
            | [192, 168, 137, _]
    )
}

fn lan_interface(name: &str) -> bool {
    // Retain Fenxiang's virtual, WWAN and VPN filter. Cellular tokens must
    // match whole words: e.g. Realtek contains "lte" and Wi-Fi may say 5GHz.
    const PREFIXES: &[&str] = &[
        "docker", "veth", "virbr", "br-", "bridge", "utun", "tun", "tap", "ppp", "pdp_ip", "awdl",
        "llw", "wg", "ipsec", "ip6tnl", "p2p-", "dummy", "zt",
    ];
    const BLOCKED: &[&str] = &[
        "sing-tun",
        "singbox",
        "sing_tun",
        "wintun",
        "clash",
        "mihomo",
        "metacubex",
        "nekobox",
        "nekoray",
        "v2ray",
        "shadowsocks",
        "xray",
        "tun2socks",
        "easytier",
        "tailscale",
        "zerotier",
        "wireguard",
        "nordlynx",
        "surfshark",
        "expressvpn",
        "protonvpn",
        "mullvad",
        "warp",
        "cloudflare",
        "atrust",
        "sangfor",
        "easyconnect",
        "anyconnect",
        "fortinet",
        "fortissl",
        "globalprotect",
        "pulse secure",
        "ivanti",
        "array ssl",
        "softether",
        "openvpn",
        "tap-windows",
        "tap0901",
        "vpn",
        "tunnel",
        "wi-fi direct",
        "vmware",
        "vmnet",
        "virtualbox",
        "vbox",
        "hyper-v",
        "vethernet",
        "wsl",
        "radmin",
        "hamachi",
        "npcap",
        "loopback",
        "teredo",
        "isatap",
        "6to4",
        "bluetooth",
        "wan miniport",
        "kernel debug",
        "flclash",
        "verge",
        "wwan",
        "mobile broadband",
        "cellular",
        "mbim",
        "gobinet",
        "rmnet",
        "手机网络",
        "移动宽带",
        "蜂窝",
        "数据网络",
        "蓝牙",
        "虚拟",
        "隧道",
        "fibocom",
        "quectel",
        "sierra wireless",
        "aircard",
        "telit",
        "simcom",
        "meig",
        "u-blox",
        "intel(r) xmm",
        "snapdragon x5",
        "snapdragon x6",
        "snapdragon x7",
        "huawei mobile connect",
        "zte mobile",
        "广和通",
        "移远",
        "nr 5g",
        "5g ww",
        "5g modem",
    ];
    let lower = name.to_ascii_lowercase();
    !lower.is_empty()
        && !PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
        && !BLOCKED.iter().any(|token| lower.contains(token))
        && !lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| {
                matches!(
                    word,
                    "lte"
                        | "4g"
                        | "qmi"
                        | "wcdma"
                        | "hsdpa"
                        | "hspa"
                        | "cdma"
                        | "umts"
                        | "gprs"
                        | "evdo"
                )
            })
}

pub(super) fn active() -> Vec<Subnet> {
    let mut networks: Vec<_> = get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.is_oper_up() && lan_interface(&i.name))
        .filter_map(|i| match i.addr {
            IfAddr::V4(v4) if v4.broadcast.is_some() => Subnet::new(v4.ip, v4.netmask),
            _ => None,
        })
        .collect();
    networks.sort_unstable_by_key(|s| (s.network(), s.mask, s.local));
    networks.dedup_by_key(|s| (s.network(), s.mask));
    networks.truncate(16);
    networks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_interfaces_and_usb_tethers_only() {
        for name in [
            "en0",
            "Realtek 5GHz",
            "Wi-Fi",
            "以太网",
            "wlan0",
            "Remote NDIS",
            "rndis0",
        ] {
            assert!(lan_interface(name), "{name}");
        }
        for name in [
            "pdp_ip0",
            "rmnet_data1",
            "wwan0",
            "HUAWEI Mobile Broadband",
            "LTE 4G",
            "bridge0",
            "utun4",
            "tun0",
            "vEthernet (WSL)",
            "docker0",
            "wg7",
            "Tailscale",
            "Wi-Fi Direct",
        ] {
            assert!(!lan_interface(name), "{name}");
        }
        for ip in [
            "0.0.0.0",
            "127.0.0.1",
            "198.18.2.4",
            "100.88.7.9",
            "169.254.0.3",
            "224.1.1.1",
        ] {
            assert!(!lan_address(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn rejects_invalid_masks_reflections_broadcast_and_off_link_sources() {
        let host = Ipv4Addr::new(192, 168, 2, 5);
        for mask in [0u32, 0xffff_fffe, 0xffff_ffff, 0xff00_ff00] {
            assert_eq!(Subnet::new(host, Ipv4Addr::from(mask)), None);
        }
        let lan = Subnet::new(host, Ipv4Addr::new(255, 255, 255, 0)).unwrap();
        assert_eq!(lan.broadcast(), Ipv4Addr::new(192, 168, 2, 255));
        assert_eq!(route(&[lan], Ipv4Addr::new(192, 168, 2, 10)), Some(lan));
        for ip in [
            host,
            lan.broadcast(),
            Ipv4Addr::new(192, 168, 2, 0),
            Ipv4Addr::new(192, 168, 3, 4),
        ] {
            assert_eq!(route(&[lan], ip), None);
        }
    }
}
