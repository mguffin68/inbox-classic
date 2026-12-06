//! Which addresses a message's pictures may come from (docs/omarchy-pictures-plan.md, part B): only the public
//! internet. A message names its pictures, so without this a message could make the app request addresses on the
//! user's own network (a router's page, a printer, a service on this computer) once its pictures are allowed.
//!
//! [`public_ip`] judges an address, [`public_name`] a host name before it is resolved (names that only a local
//! network or this computer answers), [`picture_port`] the port.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The ports a picture may come from: the web's own, and the two alternatives image servers use
pub const PICTURE_PORTS: [u16; 4] = [80, 443, 8080, 8443];

/// Whether a picture may come from `port`
pub fn picture_port(port: u16) -> bool {
    PICTURE_PORTS.contains(&port)
}

/// Whether `ip` is an address of the public internet: not this computer, a private or shared network, a link, a
/// multicast group, or a range kept for documentation, benchmarks or the future. An IPv4 address carried in an IPv6
/// one (mapped, NAT64, 6to4) is judged as that IPv4 address.
pub fn public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => public_v6(v6),
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let refused = a == 0 // "this network"
        || a == 10 // private (RFC 1918)
        || a == 127 // loopback
        || (a == 100 && (64..128).contains(&b)) // shared address space, carrier-grade NAT (RFC 6598)
        || (a == 169 && b == 254) // link-local
        || (a == 172 && (16..32).contains(&b)) // private
        || (a == 192 && b == 0 && c == 0) // IETF protocol assignments
        || (a == 192 && b == 0 && c == 2) // documentation (TEST-NET-1)
        || (a == 192 && b == 88 && c == 99) // 6to4 relay anycast (deprecated)
        || (a == 192 && b == 168) // private
        || (a == 198 && (18..20).contains(&b)) // benchmarking
        || (a == 198 && b == 51 && c == 100) // documentation (TEST-NET-2)
        || (a == 203 && b == 0 && c == 113) // documentation (TEST-NET-3)
        || a >= 224; // multicast, reserved, broadcast
    !refused
}

fn public_v6(ip: Ipv6Addr) -> bool {
    let segments = ip.segments();
    // the IPv4 address inside, where the IPv6 address only carries one
    let carried = match segments {
        // IPv4-mapped (::ffff:a.b.c.d), always judged as the IPv4 address (::ffff:0.0.0.0 reaches this computer)
        [0, 0, 0, 0, 0, 0xffff, high, low] => Some((high, low)),
        // NAT64, the well-known prefix (RFC 6052)
        [0x64, 0xff9b, 0, 0, 0, 0, high, low] => Some((high, low)),
        // 6to4 (RFC 3056): 2002:aabb:ccdd::/48
        [0x2002, high, low, ..] => Some((high, low)),
        _ => None,
    };
    if let Some((high, low)) = carried {
        let v4 = Ipv4Addr::new((high >> 8) as u8, high as u8, (low >> 8) as u8, low as u8);
        return public_v4(v4);
    }
    let first = segments[0];
    let refused = ip.is_unspecified()
        || ip.is_loopback()
        || (first & 0xfe00) == 0xfc00 // unique local (fc00::/7)
        || (first & 0xffc0) == 0xfe80 // link-local (fe80::/10)
        || (first & 0xffc0) == 0xfec0 // site-local, deprecated (fec0::/10)
        || (first & 0xff00) == 0xff00 // multicast
        || (first == 0x2001 && segments[1] == 0x0db8) // documentation (2001:db8::/32)
        || (first == 0x3fff && segments[1] < 0x1000) // documentation (3fff::/20, RFC 9637)
        || (first == 0x2001 && segments[1] < 0x0200) // IETF protocol assignments, Teredo, benchmarking (2001::/23)
        || first == 0x0100 && segments[1..4] == [0, 0, 0] // discard-only (100::/64)
        || first < 0x0100 // the rest of ::/8: reserved, SIIT (::ffff:0:0:0/96), IPv4-compatible (::a.b.c.d)
        || (first == 0x64 && segments[1] == 0xff9b && segments[2] == 1); // NAT64 for local use (RFC 8215), the IPv4
    // address anywhere in it
    !refused
}

/// Whether `host` (a name, or an address as a URL writes it) may be asked for before it is resolved: not a name only
/// this computer or a local network answers (`localhost`, `.local`, `.internal`, `.lan`, `.home.arpa`, a name with no
/// dot), and an address only when [`public_ip`]. The addresses a public name resolves to are judged after.
pub fn public_name(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let literal = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(&host);
    if let Ok(ip) = literal.parse::<IpAddr>() {
        return public_ip(ip);
    }
    // a number a URL parser reads as an IPv4 address (http://2130706433/, http://0x7f.1/)
    if host.split('.').all(|label| !label.is_empty() && looks_numeric(label)) {
        return false;
    }
    let local = [
        "localhost",
        "local",
        "internal",
        "lan",
        "home.arpa",
        "localdomain",
        "intranet",
        "corp",
    ];
    host.contains('.')
        && !local
            .iter()
            .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

/// A label a URL parser may read as a number: decimal, `0x` hex or octal
fn looks_numeric(label: &str) -> bool {
    label
        .strip_prefix("0x")
        .or_else(|| label.strip_prefix("0X"))
        .map(|hex| hex.chars().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or_else(|| label.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn public_addresses() {
        for address in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.215.14",
            "100.63.255.255",
            "100.128.0.0",
            "172.15.255.255",
            "172.32.0.0",
            "192.0.1.1",
            "192.169.0.1",
            "198.17.255.255",
            "198.20.0.0",
            "223.255.255.255",
            "2606:4700:4700::1111",
            "2a00:1450:4001:80b::200e",
            "2001:4860:4860::8888",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
            "2002:0808:0808::1",
        ] {
            assert!(public_ip(ip(address)), "{address}");
        }
    }

    #[test]
    fn addresses_of_the_users_own_network() {
        for address in [
            // IPv4: each refused range at its edges
            "0.0.0.0",
            "0.255.255.255",
            "10.0.0.1",
            "10.255.255.255",
            "100.64.0.1",
            "100.127.255.255",
            "127.0.0.1",
            "127.255.255.254",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.8",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.7",
            "203.0.113.9",
            "224.0.0.251",
            "239.255.255.250",
            "240.0.0.1",
            "255.255.255.255",
            // IPv6
            "::",
            "::1",
            "fc00::1",
            "fd12:3456:789a::1",
            "fe80::1",
            "febf::1",
            "fec0::1",
            "ff02::fb",
            "2001:db8::1",
            "3fff::1",
            "2001::1",
            "2001:2::1",
            "100::1",
            "::2",
            // IPv4 addresses carried in IPv6 ones are judged as themselves
            "::ffff:127.0.0.1",
            "::ffff:192.168.0.1",
            "::127.0.0.1",
            "64:ff9b::a00:1",
            "64:ff9b:1::c0a8:101",
            "2002:c0a8:0101::1",
            "2002:7f00:0001::",
            // the mapped forms of this network and of addresses nobody routes
            "::ffff:0.0.0.0",
            "::ffff:0.0.0.1",
            "::ffff:0:0",
            "::ffff:0:0:1",
            "64:ff9b:1::808:808",
            "64:ff9b:1:c0a8:101::",
            "::808:808",
        ] {
            assert!(!public_ip(ip(address)), "{address}");
        }
    }

    #[test]
    fn names() {
        for name in [
            "example.com",
            "images.example.co.uk",
            "cdn.example.com.",
            "8.8.8.8",
            "[2606:4700::1111]",
            "a1.example",
        ] {
            assert!(public_name(name), "{name}");
        }
        for name in [
            "localhost",
            "LOCALHOST",
            "localhost.",
            "app.localhost",
            "printer.local",
            "router.lan",
            "nas.home.arpa",
            "metadata.google.internal",
            "server.localdomain",
            "wiki.intranet",
            "files.corp",
            "router",
            "127.0.0.1",
            "192.168.1.1",
            "[::1]",
            "[fe80::1]",
            "2130706433",
            "0x7f.1",
            "0177.0.0.1",
            "127.1",
        ] {
            assert!(!public_name(name), "{name}");
        }
    }

    #[test]
    fn ports() {
        for port in [80, 443, 8080, 8443] {
            assert!(picture_port(port));
        }
        for port in [21, 22, 25, 110, 143, 993, 3000, 5432, 6379, 8000, 9200] {
            assert!(!picture_port(port), "{port}");
        }
    }
}
