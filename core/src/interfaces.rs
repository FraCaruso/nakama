// SPDX-License-Identifier: LicenseRef-PolyForm-Noncommercial-1.0.0
// Copyright (c) 2026 Francesco Caruso — https://github.com/FraCaruso/nakama
//
// Rilevamento delle linee utilizzabili: Wi-Fi, iPhone/Android via USB, Ethernet (anche
// router 4G/5G collegati via cavo). Esclude loopback, VPN, AirDrop e interfacce virtuali.

use crate::sys;
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Wifi,
    Ethernet,
    Phone,
    Other,
}

impl LineKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LineKind::Wifi => "wifi",
            LineKind::Ethernet => "ethernet",
            LineKind::Phone => "phone",
            LineKind::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Iface {
    /// Nome di sistema, es. `en0`.
    pub name: String,
    /// Nome leggibile, es. `Wi-Fi` o `iPhone USB`.
    pub label: String,
    pub kind: LineKind,
    pub index: u32,
    pub ipv4: Option<Ipv4Addr>,
    pub ipv4_mask: Option<Ipv4Addr>,
    pub ipv6: Option<Ipv6Addr>,
}

impl Iface {
    pub fn bind_target(&self) -> sys::BindTarget {
        sys::BindTarget {
            name: self.name.clone(),
            index: self.index,
            ipv4: self.ipv4,
            ipv6: self.ipv6,
        }
    }

    /// Vero se `ip` sta nella sottorete IPv4 di questa linea (es. un dispositivo di casa).
    pub fn contains(&self, ip: IpAddr) -> bool {
        match (ip, self.ipv4, self.ipv4_mask) {
            (IpAddr::V4(dest), Some(own), Some(mask)) => {
                let m = u32::from(mask);
                m != 0 && (u32::from(dest) & m) == (u32::from(own) & m)
            }
            _ => false,
        }
    }

    pub fn supports(&self, ip: &IpAddr) -> bool {
        match ip {
            IpAddr::V4(_) => self.ipv4.is_some(),
            IpAddr::V6(_) => self.ipv6.is_some(),
        }
    }
}

/// Prefissi di interfacce che non sono vere linee verso Internet.
const EXCLUDED_PREFIXES: &[&str] = &[
    "lo",
    "utun",
    "awdl",
    "llw",
    "bridge",
    "ap",
    "anpi",
    "gif",
    "stf",
    "docker",
    "veth",
    "br-",
    "tun",
    "tap",
    "wg",
    "tailscale",
    "virbr",
    "vmnet",
    "vboxnet",
    "ipsec",
    "ppp",
    "zt",
];

/// Interfacce forzate con la variabile `NAKAMA_INCLUDE` (separate da virgola), usate nei test.
fn forced() -> Vec<String> {
    std::env::var("NAKAMA_INCLUDE")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn is_excluded(name: &str) -> bool {
    EXCLUDED_PREFIXES.iter().any(|p| name.starts_with(p))
}

fn is_global_v6(ip: &Ipv6Addr) -> bool {
    let s = ip.segments();
    // esclude link-local (fe80::/10), unique-local (fc00::/7), loopback e non specificato
    !(ip.is_loopback()
        || ip.is_unspecified()
        || (s[0] & 0xffc0) == 0xfe80
        || (s[0] & 0xfe00) == 0xfc00)
}

/// Classifica una linea dal nome della "porta hardware" (macOS) o dal nome dell'interfaccia.
pub fn classify(name: &str, hw_port: Option<&str>) -> (LineKind, String) {
    if let Some(port) = hw_port {
        let p = port.to_lowercase();
        let kind = if p.contains("wi-fi") || p.contains("wifi") || p.contains("airport") {
            LineKind::Wifi
        } else if p.contains("iphone")
            || p.contains("ipad")
            || p.contains("android")
            || p.contains("rndis")
        {
            LineKind::Phone
        } else if p.contains("ethernet")
            || p.contains("lan")
            || p.contains("thunderbolt")
            || p.contains("usb")
        {
            LineKind::Ethernet
        } else {
            LineKind::Other
        };
        let label = if kind == LineKind::Phone && p.contains("iphone") {
            "iPhone (USB)".to_string()
        } else if kind == LineKind::Ethernet && !p.contains("thunderbolt bridge") {
            "Ethernet".to_string()
        } else {
            port.to_string()
        };
        return (kind, label);
    }
    let kind = if name.starts_with("wl") {
        LineKind::Wifi
    } else if name.starts_with("usb") || name.starts_with("rndis") {
        LineKind::Phone
    } else if name.starts_with("en") || name.starts_with("eth") {
        LineKind::Ethernet
    } else {
        LineKind::Other
    };
    let label = match kind {
        LineKind::Wifi => "Wi-Fi",
        LineKind::Ethernet => "Ethernet",
        LineKind::Phone => "Telefono (USB)",
        LineKind::Other => name,
    };
    (kind, label.to_string())
}

/// Legge `networksetup -listallhardwareports` (solo macOS): dispositivo → porta hardware.
#[cfg(target_os = "macos")]
pub fn hardware_ports() -> BTreeMap<String, String> {
    let out = std::process::Command::new("/usr/sbin/networksetup")
        .arg("-listallhardwareports")
        .output();
    match out {
        Ok(o) if o.status.success() => parse_hardware_ports(&String::from_utf8_lossy(&o.stdout)),
        _ => BTreeMap::new(),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn hardware_ports() -> BTreeMap<String, String> {
    BTreeMap::new()
}

pub fn parse_hardware_ports(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut port: Option<String> = None;
    for line in text.lines() {
        if let Some(p) = line.strip_prefix("Hardware Port:") {
            port = Some(p.trim().to_string());
        } else if let Some(d) = line.strip_prefix("Device:") {
            if let Some(p) = port.take() {
                map.insert(d.trim().to_string(), p);
            }
        }
    }
    map
}

/// Elenca le linee attive in questo momento.
pub fn list(hw_ports: &BTreeMap<String, String>) -> Vec<Iface> {
    let raw = match sys::interface_addresses() {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };
    let forced = forced();
    let mut by_name: BTreeMap<String, Iface> = BTreeMap::new();
    for a in raw {
        let is_forced = forced.iter().any(|f| f == &a.name);
        if !is_forced {
            if is_excluded(&a.name) || a.flags & sys::IFF_LOOPBACK != 0 {
                continue;
            }
            if a.flags & sys::IFF_UP == 0 || a.flags & sys::IFF_RUNNING == 0 {
                continue;
            }
        }
        let entry = by_name.entry(a.name.clone()).or_insert_with(|| {
            let (kind, label) = classify(&a.name, hw_ports.get(&a.name).map(|s| s.as_str()));
            Iface {
                index: sys::interface_index(&a.name),
                name: a.name.clone(),
                label,
                kind,
                ipv4: None,
                ipv4_mask: None,
                ipv6: None,
            }
        });
        match a.addr {
            IpAddr::V4(v4) => {
                if entry.ipv4.is_none() && (is_forced || !v4.is_link_local()) {
                    entry.ipv4 = Some(v4);
                    entry.ipv4_mask = match a.netmask {
                        Some(IpAddr::V4(m)) => Some(m),
                        _ => None,
                    };
                }
            }
            IpAddr::V6(v6) => {
                if entry.ipv6.is_none() && (is_forced || is_global_v6(&v6)) {
                    entry.ipv6 = Some(v6);
                }
            }
        }
    }
    by_name
        .into_values()
        .filter(|i| i.ipv4.is_some() || i.ipv6.is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_macos_hardware_ports() {
        let text = "\nHardware Port: Wi-Fi\nDevice: en0\nEthernet Address: aa\n\nHardware Port: iPhone USB\nDevice: en7\nEthernet Address: bb\n\nHardware Port: USB 10/100/1000 LAN\nDevice: en8\n";
        let m = parse_hardware_ports(text);
        assert_eq!(m.get("en0").unwrap(), "Wi-Fi");
        assert_eq!(m.get("en7").unwrap(), "iPhone USB");
        assert_eq!(m.get("en8").unwrap(), "USB 10/100/1000 LAN");
    }

    #[test]
    fn classifies_lines() {
        assert_eq!(classify("en0", Some("Wi-Fi")).0, LineKind::Wifi);
        assert_eq!(
            classify("en7", Some("iPhone USB")),
            (LineKind::Phone, "iPhone (USB)".into())
        );
        assert_eq!(
            classify("en8", Some("USB 10/100/1000 LAN")),
            (LineKind::Ethernet, "Ethernet".into())
        );
        assert_eq!(classify("wlan0", None).0, LineKind::Wifi);
        assert_eq!(classify("eth0", None).0, LineKind::Ethernet);
    }

    #[test]
    fn excludes_virtual_interfaces() {
        for n in ["lo0", "utun3", "awdl0", "llw0", "bridge0", "docker0"] {
            assert!(is_excluded(n), "{n}");
        }
        for n in ["en0", "en7", "eth0", "wlan0"] {
            assert!(!is_excluded(n), "{n}");
        }
    }

    #[test]
    fn subnet_match() {
        let i = Iface {
            name: "en0".into(),
            label: "Wi-Fi".into(),
            kind: LineKind::Wifi,
            index: 1,
            ipv4: Some(Ipv4Addr::new(192, 168, 1, 20)),
            ipv4_mask: Some(Ipv4Addr::new(255, 255, 255, 0)),
            ipv6: None,
        };
        assert!(i.contains("192.168.1.1".parse().unwrap()));
        assert!(!i.contains("192.168.2.1".parse().unwrap()));
        assert!(!i.contains("1.1.1.1".parse().unwrap()));
    }
}
