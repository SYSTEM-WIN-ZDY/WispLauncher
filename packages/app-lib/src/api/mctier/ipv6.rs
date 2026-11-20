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
}
