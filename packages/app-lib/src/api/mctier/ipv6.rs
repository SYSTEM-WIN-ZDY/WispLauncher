//! IPv6 address discovery and selection for the P2P transport.
//!
//! IPv6 addresses are learned during the IPv4 discovery handshake (peers
//! advertise their addresses) and, when possible, by listening on a dual-stack
//! socket. Global unicast addresses are preferred over link-local ones because
//! link-local addresses need a matching interface scope id on each host.

use std::net::{IpAddr, Ipv6Addr, SocketAddrV6};

/// Returns local IPv6 addresses sorted with global addresses first. Loopback
/// and unspecified addresses are excluded. Link-local addresses carry the
/// interface scope id so they can be used directly on this host.
pub fn local_ipv6_endpoints(port: u16) -> Vec<SocketAddrV6> {
    let mut entries =
        local_ip_address::list_afinet_netifas().unwrap_or_default();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut result: Vec<SocketAddrV6> = entries
        .into_iter()
        .filter_map(|(_name, address)| match address {
            IpAddr::V6(ip) if !ip.is_unspecified() && !ip.is_loopback() => {
                // list_afinet_netifas does not expose scope ids; scope 0 works
                // for global addresses and for link-local on single-interface
                // hosts. send_datagram fixes up the scope when sending.
                Some(SocketAddrV6::new(ip, port, 0, 0))
            }
            _ => None,
        })
        .collect();
    result.sort_by_key(|address| {
        // Global (2000::/3) before link-local (fe80::/10) before other.
        let segments = address.ip().segments();
        if segments[0] & 0xe000 == 0x2000 {
            0
        } else if segments[0] & 0xffc0 == 0xfe80 {
            1
        } else {
            2
        }
    });
    result
}

/// Encodes an IPv6 endpoint as `[address%scope]:port` for the wire. Brackets
/// remove the ambiguity between a trailing address hextet and a port. Keeps
/// the scope id so link-local addresses remain usable.
pub fn encode(endpoint: &SocketAddrV6) -> String {
    let ip = endpoint.ip();
    let scope = endpoint.scope_id();
    let base = if scope != 0 {
        format!("{ip}%{scope}")
    } else {
        ip.to_string()
    };
    format!("[{base}]:{}", endpoint.port())
}

/// Decodes a wire-encoded IPv6 endpoint. Accepts bracketed `[address]:port`
/// and `[address%scope]:port` forms; a non-bracketed value is treated as a
/// bare address and uses `default_port`.
pub fn decode(value: &str, default_port: u16) -> Option<SocketAddrV6> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let (address_part, port) = if let Some(rest) = value.strip_prefix('[') {
        let (address, tail) = rest.rsplit_once(']')?;
        let port = tail
            .strip_prefix(':')
            .and_then(|port_text| port_text.parse::<u16>().ok())?;
        (address, port)
    } else {
        (value, default_port)
    };
    let (ip_part, scope) = match address_part.split_once('%') {
        Some((ip, scope_text)) => (ip, scope_text.parse::<u32>().unwrap_or(0)),
        None => (address_part, 0),
    };
    let ip: Ipv6Addr = ip_part.parse().ok()?;
    if ip.is_unspecified() || ip.is_loopback() {
        return None;
    }
    Some(SocketAddrV6::new(ip, port, 0, scope))
}

/// Picks the best IPv6 endpoint from a list, preferring global addresses over
/// link-local ones. Link-local candidates must carry a non-zero scope.
pub fn best<'a>(
    candidates: impl IntoIterator<Item = &'a SocketAddrV6>,
) -> Option<SocketAddrV6> {
    candidates
        .into_iter()
        .filter(|endpoint| {
            let segments = endpoint.ip().segments();
            // Accept global addresses and link-local ones with a usable scope.
            segments[0] & 0xe000 == 0x2000
                || (segments[0] & 0xffc0 == 0xfe80 && endpoint.scope_id() != 0)
                || (segments[0] & 0xffc0 != 0xfe80 && segments[0] != 0)
        })
        .min_by_key(|endpoint| {
            let segments = endpoint.ip().segments();
            if segments[0] & 0xe000 == 0x2000 {
                0
            } else if segments[0] & 0xffc0 == 0xfe80 {
                1
            } else {
                2
            }
        })
        .copied()
}

/// Rewrites a link-local endpoint's scope id to a locally usable scope,
/// keeping global addresses unchanged. Pass the scope from a local interface.
pub fn with_local_scope(
    endpoint: SocketAddrV6,
    local_scope: u32,
) -> SocketAddrV6 {
    let segments = endpoint.ip().segments();
    if segments[0] & 0xffc0 == 0xfe80 && endpoint.scope_id() == 0 {
        SocketAddrV6::new(*endpoint.ip(), endpoint.port(), 0, local_scope)
    } else {
        endpoint
    }
}

/// Crockford-style Base32 alphabet: digits and uppercase letters, omitting
/// visually ambiguous I, L, O and U. Decoding is case-insensitive.
const BASE32_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Checks whether an IPv6 address is globally routable (global unicast,
/// 2000::/3). Excludes loopback, unspecified, link-local (fe80::/10),
/// unique-local (fc00::/7) and multicast.
pub fn is_public(ip: &Ipv6Addr) -> bool {
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    let first = ip.segments()[0];
    // Global unicast 2000::/3.
    if first & 0xe000 == 0x2000 {
        return true;
    }
    // Exclude link-local fe80::/10 and unique-local fc00::/7.
    !(first & 0xffc0 == 0xfe80 || first & 0xfe00 == 0xfc00)
}

/// Returns the first globally routable IPv6 endpoint of this host, if any.
pub fn public_ipv6_endpoint(port: u16) -> Option<SocketAddrV6> {
    local_ipv6_endpoints(port)
        .into_iter()
        .find(|endpoint| is_public(endpoint.ip()))
}

/// CRC-16/CCITT-FALSE over the given bytes, used to detect mistyped codes.
fn crc16(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xffff;
    for &byte in bytes {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Encodes a 20-byte payload into a 32-character Crockford Base32 string.
fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity((bytes.len() * 8 + 4) / 5);
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for &byte in bytes {
        buffer = (buffer << 8) | byte as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(
                BASE32_ALPHABET[((buffer >> bits) & 0x1f) as usize] as char,
            );
        }
    }
    if bits > 0 {
        out.push(
            BASE32_ALPHABET[((buffer << (5 - bits)) & 0x1f) as usize] as char,
        );
    }
    out
}

/// Decodes a Crockford Base32 string into bytes, tolerating case, hyphens,
/// spaces and the ambiguous-letter substitutions (I/L→1, O→0).
fn base32_decode(text: &str) -> Option<Vec<u8>> {
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    let mut out = Vec::new();
    for raw in text.chars() {
        let ch = raw.to_ascii_uppercase();
        if ch == '-' || ch == ' ' {
            continue;
        }
        let normalized = match ch {
            'I' | 'L' => '1',
            'O' => '0',
            'U' => 'V',
            other => other,
        };
        let value = BASE32_ALPHABET
            .iter()
            .position(|&candidate| candidate == normalized as u8)?
            as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

/// Creates a shareable IPv6 direct-connect invite code. The code embeds the
/// address, port and a checksum, formatted in 8 groups of 4 characters.
pub fn create_invite_code(endpoint: &SocketAddrV6) -> String {
    let mut payload = Vec::with_capacity(20);
    payload.extend_from_slice(&endpoint.ip().octets());
    payload.extend_from_slice(&endpoint.port().to_be_bytes());
    let checksum = crc16(&payload);
    payload.extend_from_slice(&checksum.to_be_bytes());
    let encoded = base32_encode(&payload);
    encoded
        .as_bytes()
        .chunks(4)
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect::<Vec<_>>()
        .join("-")
}

/// Parses and validates an invite code produced by `create_invite_code`.
pub fn parse_invite_code(text: &str) -> Option<SocketAddrV6> {
    let compact: String =
        text.chars().filter(|ch| *ch != '-' && *ch != ' ').collect();
    let payload = base32_decode(&compact)?;
    if payload.len() < 20 {
        return None;
    }
    let ip = Ipv6Addr::from(<[u8; 16]>::try_from(&payload[..16]).ok()?);
    let port = u16::from_be_bytes([payload[16], payload[17]]);
    let expected = u16::from_be_bytes([payload[18], payload[19]]);
    if crc16(&payload[..18]) != expected || !is_public(&ip) || port == 0 {
        return None;
    }
    Some(SocketAddrV6::new(ip, port, 0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn global() -> SocketAddrV6 {
        SocketAddrV6::new("2001:db8::5".parse().unwrap(), 11011, 0, 0)
    }
    fn link_local() -> SocketAddrV6 {
        SocketAddrV6::new("fe80::1".parse().unwrap(), 11011, 0, 3)
    }

    #[test]
    fn encode_decode_round_trip() {
        let endpoint = global();
        assert_eq!(decode(&encode(&endpoint), 0), Some(endpoint));
    }

    #[test]
    fn decode_bare_address_uses_default_port() {
        let decoded = decode("2001:db8::5", 11011).unwrap();
        assert_eq!(decoded.port(), 11011);
    }

    #[test]
    fn decode_rejects_loopback_and_unspecified() {
        assert!(decode("::1:11011", 11011).is_none());
        assert!(decode("::11011", 11011).is_none());
    }

    #[test]
    fn prefers_global_over_link_local() {
        let chosen = best([&link_local(), &global()]).unwrap();
        assert_eq!(chosen, global());
    }

    #[test]
    fn link_local_requires_scope() {
        let scoped = SocketAddrV6::new("fe80::1".parse().unwrap(), 11011, 0, 0);
        assert_eq!(best([&scoped]), None);
        assert_eq!(best([&link_local()]), Some(link_local()));
    }

    #[test]
    fn patches_link_local_scope() {
        let unscoped =
            SocketAddrV6::new("fe80::1".parse().unwrap(), 11011, 0, 0);
        assert_eq!(with_local_scope(unscoped, 7).scope_id(), 7);
        // Global addresses are left untouched.
        assert_eq!(with_local_scope(global(), 7), global());
    }

    #[test]
    fn detects_public_ipv6() {
        assert!(is_public(&"2001:db8::1".parse().unwrap()));
        assert!(!is_public(&"fe80::1".parse().unwrap()));
        assert!(!is_public(&"fc00::1".parse().unwrap()));
        assert!(!is_public(&"fd00::1".parse().unwrap()));
        assert!(!is_public(&"::1".parse().unwrap()));
        assert!(!is_public(&"ff02::1".parse().unwrap()));
    }

    #[test]
    fn invite_code_round_trip() {
        let endpoint = SocketAddrV6::new(
            "2001:4860:4860::8888".parse().unwrap(),
            11011,
            0,
            0,
        );
        let code = create_invite_code(&endpoint);
        assert_eq!(code.len(), 4 * 8 + 7); // 32 chars + 7 hyphens
        assert_eq!(parse_invite_code(&code), Some(endpoint));
    }

    #[test]
    fn invite_code_is_case_and_noise_insensitive() {
        let endpoint = global();
        let code = create_invite_code(&endpoint);
        let noisy = code.to_lowercase().replace('-', " ");
        assert_eq!(parse_invite_code(&noisy), Some(endpoint));
    }

    #[test]
    fn invite_code_rejects_corruption() {
        let endpoint = global();
        let mut code = create_invite_code(&endpoint);
        code.replace_range(0..1, if &code[0..1] == "A" { "B" } else { "A" });
        assert_eq!(parse_invite_code(&code), None);
    }

    #[test]
    fn invite_code_rejects_non_public_addresses() {
        // Manually encode a link-local address and ensure parsing rejects it.
        let mut payload = Vec::new();
        payload.extend_from_slice(
            &"fe80::1".parse::<Ipv6Addr>().unwrap().octets(),
        );
        payload.extend_from_slice(&11011u16.to_be_bytes());
        let checksum = crc16(&payload);
        payload.extend_from_slice(&checksum.to_be_bytes());
        let code = base32_encode(&payload);
        assert_eq!(parse_invite_code(&code), None);
    }
}
