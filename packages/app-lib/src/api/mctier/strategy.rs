//! Connection strategy selection for MCTier-compatible rooms.
//!
//! Decision order (per product requirements):
//! 1. An explicit direct-connect code always wins — dial that IPv6 endpoint.
//! 2. EasyTier up + local public IPv6 → form the overlay, then prefer IPv6
//!    direct links between members that also advertise a public IPv6.
//! 3. EasyTier up + no public IPv6 → normal LAN-style play over the overlay.
//! 4. EasyTier down + local public IPv6 → generate an invite code for the
//!    other party to enter (and accept one from them) for IPv6 direct play.
//! 5. Everything else → fall back to the central signaling server.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStrategy {
    /// Dial a peer's public IPv6 endpoint from an invite code.
    DirectIpv6Code,
    /// EasyTier overlay formed; IPv6 direct preferred among public peers.
    EasytierWithIpv6,
    /// EasyTier overlay formed; use virtual IPv4 LAN.
    EasytierLan,
    /// No EasyTier; local public IPv6 available; exchange invite codes.
    Ipv6CodeExchange,
    /// Fall back to the central signaling server.
    Central,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrategyInput {
    /// Whether the EasyTier virtual network started successfully.
    pub easytier_ok: bool,
    /// Whether this host has a globally routable IPv6 address.
    pub public_ipv6: bool,
    /// Whether a peer's direct-connect code was supplied.
    pub has_direct_code: bool,
    /// Whether the central signaling server is reachable.
    pub central_reachable: bool,
}

/// Pure strategy decision, tested without any network or OS state.
pub fn choose(input: &StrategyInput) -> ConnectionStrategy {
    if input.has_direct_code {
        return ConnectionStrategy::DirectIpv6Code;
    }
    match (
        input.easytier_ok,
        input.public_ipv6,
        input.central_reachable,
    ) {
        (true, true, _) => ConnectionStrategy::EasytierWithIpv6,
        (true, false, _) => ConnectionStrategy::EasytierLan,
        (false, true, _) => ConnectionStrategy::Ipv6CodeExchange,
        (false, false, true) => ConnectionStrategy::Central,
        (false, false, false) => ConnectionStrategy::Ipv6CodeExchange,
    }
}

impl ConnectionStrategy {
    /// Human-readable reason for the UI / diagnostics.
    pub fn reason(self) -> &'static str {
        match self {
            Self::DirectIpv6Code => {
                "dialing a public IPv6 endpoint from invite code"
            }
            Self::EasytierWithIpv6 => {
                "EasyTier overlay up; public IPv6 direct preferred"
            }
            Self::EasytierLan => "EasyTier overlay up; using virtual LAN",
            Self::Ipv6CodeExchange => {
                "EasyTier unavailable; exchange IPv6 invite codes for direct play"
            }
            Self::Central => "central signaling server",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(
        easytier: bool,
        ipv6: bool,
        code: bool,
        central: bool,
    ) -> StrategyInput {
        StrategyInput {
            easytier_ok: easytier,
            public_ipv6: ipv6,
            has_direct_code: code,
            central_reachable: central,
        }
    }

    #[test]
    fn direct_code_always_wins() {
        assert_eq!(
            choose(&input(true, true, true, true)),
            ConnectionStrategy::DirectIpv6Code
        );
    }

    #[test]
    fn easytier_with_public_ipv6_prefers_ipv6() {
        assert_eq!(
            choose(&input(true, true, false, false)),
            ConnectionStrategy::EasytierWithIpv6
        );
    }

    #[test]
    fn easytier_without_public_ipv6_uses_lan() {
        assert_eq!(
            choose(&input(true, false, false, true)),
            ConnectionStrategy::EasytierLan
        );
    }

    #[test]
    fn no_easytier_with_public_ipv6_exchanges_codes() {
        assert_eq!(
            choose(&input(false, true, false, true)),
            ConnectionStrategy::Ipv6CodeExchange
        );
    }

    #[test]
    fn no_easytier_no_ipv6_falls_back_to_central() {
        assert_eq!(
            choose(&input(false, false, false, true)),
            ConnectionStrategy::Central
        );
    }

    #[test]
    fn nothing_available_still_offers_code_exchange() {
        assert_eq!(
            choose(&input(false, false, false, false)),
            ConnectionStrategy::Ipv6CodeExchange
        );
    }
}
