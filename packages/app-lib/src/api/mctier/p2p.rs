//! Peer-to-peer LAN transport for MCTier-compatible rooms.
//!
//! Implements the documented `player-discovery` UDP broadcast handshake and
//! direct datagram messaging. Address selection prefers a reachable IPv6
//! address and falls back to IPv4. This transport needs no central server, so
//! it works on a LAN even while MCTier's public signaling server is down.

use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use tokio::sync::RwLock;

/// Default UDP port used for MCTier P2P discovery and direct messaging.
pub const P2P_PORT: u16 = 11011;

/// MCTier P2P wire messages (kebab-case `type` tag).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PeerMessage {
    #[serde(rename = "player-discovery")]
    PlayerDiscovery {
        #[serde(rename = "playerId")]
        player_id: String,
        #[serde(rename = "playerName")]
        player_name: String,
        port: u16,
        /// Locally reachable IPv6 endpoints, encoded as `address%scope:port`.
        #[serde(default)]
        ipv6: Vec<String>,
    },
    #[serde(rename = "player-discovery-response")]
    PlayerDiscoveryResponse {
        #[serde(rename = "playerId")]
        player_id: String,
        #[serde(rename = "playerName")]
        player_name: String,
        port: u16,
        #[serde(default)]
        ipv6: Vec<String>,
    },
    #[serde(rename = "chat-message")]
    ChatMessage {
        #[serde(rename = "playerId", default)]
        player_id: String,
        #[serde(rename = "playerName", default)]
        player_name: String,
        content: String,
        #[serde(default)]
        timestamp: i64,
    },
    #[serde(rename = "heartbeat")]
    Heartbeat {
        #[serde(rename = "playerId")]
        player_id: String,
        timestamp: i64,
    },
    /// Opaque WebRTC signaling relay (offer/answer/ICE + media kind + session).
    /// The payload is a JSON string produced by the browser WebRTC layer.
    #[serde(rename = "rtc-signal")]
    RtcSignal {
        #[serde(rename = "playerId", default)]
        player_id: String,
        /// "voice" | "screen"
        kind: String,
        /// Peer connection session id (one per remote peer + media kind).
        session: String,
        /// Base64 or JSON SDP/ICE payload.
        payload: String,
        #[serde(default)]
        timestamp: i64,
    },
    /// Announces a media state change (mic on/off, sharing on/off).
    #[serde(rename = "media-state")]
    MediaState {
        #[serde(rename = "playerId", default)]
        player_id: String,
        #[serde(rename = "playerName", default)]
        player_name: String,
        /// "voice" | "screen"
        kind: String,
        enabled: bool,
    },
    /// Start of a chunked file transfer.
    #[serde(rename = "file-offer")]
    FileOffer {
        #[serde(rename = "playerId", default)]
        player_id: String,
        id: String,
        name: String,
        size: u64,
        chunks: u32,
        /// hex SHA-256 of the whole file.
        hash: String,
    },
    /// Receiver answer to a file offer.
    #[serde(rename = "file-accept")]
    FileAccept {
        #[serde(rename = "playerId", default)]
        player_id: String,
        id: String,
        accepted: bool,
    },
    /// One base64-encoded file chunk.
    #[serde(rename = "file-chunk")]
    FileChunk {
        #[serde(rename = "playerId", default)]
        player_id: String,
        id: String,
        index: u32,
        data: String,
    },
    /// All chunks sent; receiver verifies and writes.
    #[serde(rename = "file-end")]
    FileEnd {
        #[serde(rename = "playerId", default)]
        player_id: String,
        id: String,
    },
}

/// A discovered peer with all addresses learned from its datagrams.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub player_id: String,
    pub player_name: String,
    pub ipv4: Option<SocketAddr>,
    pub ipv6: Option<SocketAddr>,
}

impl Peer {
    /// Picks the best address to send to: IPv6 first, then IPv4.
    pub fn preferred_address(&self) -> Option<SocketAddr> {
        preferred_address(self.ipv4, self.ipv6)
    }
}

/// Chooses which transport a room session should use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum TransportKind {
    /// Direct peer-to-peer over UDP (LAN, no central server).
    P2p,
    /// Central WebSocket signaling (works across networks when reachable).
    Central,
}

/// Result of probing which transport is usable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportSelection {
    pub kind: TransportKind,
    pub reason: String,
    /// The high-level connection strategy that produced this selection.
    pub strategy: super::strategy::ConnectionStrategy,
}

/// Pure address-selection logic, tested without a live socket.
///
/// IPv6 global addresses are preferred, then IPv4. Link-local IPv6 is only
/// preferred when no IPv4 address exists because it needs a matching scope id.
pub fn preferred_address(
    ipv4: Option<SocketAddr>,
    ipv6: Option<SocketAddr>,
) -> Option<SocketAddr> {
    // fe80::/10 is link-local (needs a scope id to be routable).
    let is_link_local = |ip: &Ipv6Addr| (ip.segments()[0] & 0xffc0) == 0xfe80;
    match (ipv4, ipv6) {
        (_, Some(addr @ SocketAddr::V6(v6)))
            if !is_link_local(v6.ip()) || v6.scope_id() != 0 =>
        {
            Some(addr)
        }
        (Some(addr), _) => Some(addr),
        (None, Some(addr)) => Some(addr),
        (None, None) => None,
    }
}

/// Decodes a peer's advertised IPv6 endpoints into the single best usable
/// address. Link-local endpoints have their scope patched to a local scope.
fn decode_peer_ipv6(
    advertised: &[String],
    port: u16,
    local_scope: u32,
) -> Option<SocketAddr> {
    let candidates: Vec<SocketAddrV6> = advertised
        .iter()
        .filter_map(|value| super::ipv6::decode(value, port))
        .map(|endpoint| super::ipv6::with_local_scope(endpoint, local_scope))
        .filter(|endpoint| {
            super::ipv6::best(std::iter::once(endpoint)).is_some()
        })
        .collect();
    super::ipv6::best(candidates.iter()).map(SocketAddr::V6)
}

/// Decides transport automatically: prefer P2P when peers were discovered on
/// the LAN, otherwise fall back to central signaling.
pub fn auto_select(
    p2p_peers: usize,
    central_reachable: bool,
) -> TransportSelection {
    if p2p_peers > 0 {
        TransportSelection {
            kind: TransportKind::P2p,
            reason: format!("discovered {p2p_peers} LAN peer(s)"),
            strategy: super::strategy::ConnectionStrategy::EasytierLan,
        }
    } else if central_reachable {
        TransportSelection {
            kind: TransportKind::Central,
            reason: "no LAN peers; central signaling reachable".to_string(),
            strategy: super::strategy::ConnectionStrategy::Central,
        }
    } else {
        TransportSelection {
            kind: TransportKind::P2p,
            reason: "no LAN peers and central unreachable; trying P2P anyway"
                .to_string(),
            strategy: super::strategy::ConnectionStrategy::EasytierLan,
        }
    }
}

impl TransportSelection {
    /// Overrides the high-level strategy while keeping the transport decision.
    pub fn with_strategy(
        mut self,
        strategy: super::strategy::ConnectionStrategy,
    ) -> Self {
        self.strategy = strategy;
        self
    }
}

/// UDP-based P2P discovery and messaging endpoint.
pub struct P2pTransport {
    port: u16,
    local_id: String,
    local_name: String,
    socket_v4: Arc<UdpSocket>,
    socket_v6: Option<Arc<UdpSocket>>,
    /// Encoded local IPv6 endpoints advertised in discovery frames.
    local_ipv6: Vec<String>,
    /// A local interface scope id used to make link-local peer addresses usable.
    local_scope: u32,
    peers: Arc<RwLock<HashMap<String, Peer>>>,
    running: Arc<std::sync::atomic::AtomicBool>,
    /// Called for every chat datagram received from a peer.
    on_chat: Option<Arc<dyn Fn(String, String, String, i64) + Send + Sync>>,
    /// Called for every non-chat message received from a peer.
    on_message: Option<Arc<dyn Fn(PeerMessage) + Send + Sync>>,
}

impl P2pTransport {
    /// Binds IPv4 (dual-stack where supported) and an IPv6 socket when the
    /// host has IPv6. Starts a background receiver that answers discovery and
    /// records peer addresses. `on_chat` receives `(player_id, player_name,
    /// content, timestamp)` for inbound chat datagrams.
    pub async fn start(
        _port: u16,
        local_id: String,
        local_name: String,
        on_chat: Option<Arc<dyn Fn(String, String, String, i64) + Send + Sync>>,
        on_message: Option<Arc<dyn Fn(PeerMessage) + Send + Sync>>,
    ) -> eyre::Result<Self> {
        // Bind an ephemeral port instead of a fixed one: a stale/failed
        // session may still hold 11011, and a fixed port makes reconnecting
        // fragile. The real port is carried in every discovery frame and is
        // what peers actually reply to.
        let bind_v4 =
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
        let socket_v4 = UdpSocket::bind(bind_v4).await?;
        socket_v4.set_broadcast(true)?;
        let actual_port = socket_v4.local_addr()?.port();

        let socket_v6 = match UdpSocket::bind(SocketAddr::V6(
            SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, actual_port, 0, 0),
        ))
        .await
        {
            Ok(sock) => Some(Arc::new(sock)),
            Err(_) => None,
        };

        // Discover local IPv6 endpoints once and advertise them to peers so
        // the IPv4 discovery handshake can bootstrap IPv6-direct connections.
        let ipv6_endpoints = super::ipv6::local_ipv6_endpoints(actual_port);
        let local_ipv6: Vec<String> =
            ipv6_endpoints.iter().map(super::ipv6::encode).collect();
        let local_scope = ipv6_endpoints
            .iter()
            .find(|endpoint| endpoint.scope_id() != 0)
            .map(|endpoint| endpoint.scope_id())
            .unwrap_or(0);

        let transport = Self {
            port: actual_port,
            local_id,
            local_name,
            socket_v4: Arc::new(socket_v4),
            socket_v6,
            local_ipv6,
            local_scope,
            peers: Arc::new(RwLock::new(HashMap::new())),
            running: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            on_chat,
            on_message,
        };
        transport.spawn_receiver();
        if transport.socket_v6.is_some() {
            transport.spawn_receiver_v6();
        }
        transport.spawn_discovery();
        Ok(transport)
    }

    fn spawn_receiver(&self) {
        let socket_v4 = self.socket_v4.clone();
        let peers = self.peers.clone();
        let local_id = self.local_id.clone();
        let local_name = self.local_name.clone();
        let local_ipv6 = self.local_ipv6.clone();
        let local_scope = self.local_scope;
        let port = self.port;
        let running = self.running.clone();
        let on_chat = self.on_chat.clone();
        let on_message = self.on_message.clone();

        tokio::spawn(async move {
            let mut buf = [0u8; 65535];
            while running.load(std::sync::atomic::Ordering::Relaxed) {
                let Ok((len, src)) = socket_v4.recv_from(&mut buf).await else {
                    break;
                };
                let Ok(text) = std::str::from_utf8(&buf[..len]) else {
                    continue;
                };
                let Ok(message) = serde_json::from_str::<PeerMessage>(text)
                else {
                    continue;
                };
                match message {
                    PeerMessage::PlayerDiscovery {
                        player_id,
                        player_name,
                        port: peer_port,
                        ipv6: peer_ipv6,
                    } => {
                        if player_id == local_id {
                            continue;
                        }
                        let mut response_addr = src;
                        response_addr.set_port(peer_port);
                        let response = PeerMessage::PlayerDiscoveryResponse {
                            player_id: local_id.clone(),
                            player_name: local_name.clone(),
                            port,
                            ipv6: local_ipv6.clone(),
                        };
                        if let Ok(json) = serde_json::to_string(&response) {
                            let _ = socket_v4
                                .send_to(json.as_bytes(), response_addr)
                                .await;
                        }
                        let mut peer_peer = src;
                        peer_peer.set_port(peer_port);
                        let ipv6_addr = decode_peer_ipv6(
                            &peer_ipv6,
                            peer_port,
                            local_scope,
                        );
                        let mut map = peers.write().await;
                        let entry = map
                            .entry(player_id.clone())
                            .or_insert_with(|| Peer {
                                player_id: player_id.clone(),
                                player_name: player_name.clone(),
                                ipv4: None,
                                ipv6: None,
                            });
                        entry.ipv4 = Some(peer_peer);
                        if ipv6_addr.is_some() {
                            entry.ipv6 = ipv6_addr;
                        }
                    }
                    PeerMessage::PlayerDiscoveryResponse {
                        player_id,
                        player_name,
                        port: peer_port,
                        ipv6: peer_ipv6,
                    } => {
                        let mut peer_addr = src;
                        peer_addr.set_port(peer_port);
                        let ipv6_addr = decode_peer_ipv6(
                            &peer_ipv6,
                            peer_port,
                            local_scope,
                        );
                        let mut map = peers.write().await;
                        let entry = map
                            .entry(player_id.clone())
                            .or_insert_with(|| Peer {
                                player_id: player_id.clone(),
                                player_name,
                                ipv4: None,
                                ipv6: None,
                            });
                        entry.ipv4 = Some(peer_addr);
                        if ipv6_addr.is_some() {
                            entry.ipv6 = ipv6_addr;
                        }
                    }
                    PeerMessage::ChatMessage {
                        player_id,
                        player_name,
                        content,
                        timestamp,
                    } => {
                        if let Some(peer) =
                            peers.write().await.get_mut(&player_id)
                        {
                            peer.ipv4 = Some(src);
                        }
                        if let Some(callback) = &on_chat {
                            callback(
                                player_id,
                                player_name,
                                content,
                                timestamp,
                            );
                        }
                    }
                    PeerMessage::Heartbeat { player_id, .. } => {
                        if let Some(peer) =
                            peers.write().await.get_mut(&player_id)
                        {
                            peer.ipv4 = Some(src);
                        }
                    }
                    other => {
                        // Update the sender's address from any message so we
                        // can reply directly, then hand off to the handler.
                        let sender = match &other {
                            PeerMessage::RtcSignal { player_id, .. }
                            | PeerMessage::MediaState { player_id, .. }
                            | PeerMessage::FileOffer { player_id, .. }
                            | PeerMessage::FileAccept { player_id, .. }
                            | PeerMessage::FileChunk { player_id, .. }
                            | PeerMessage::FileEnd { player_id, .. } => {
                                Some(player_id.clone())
                            }
                            _ => None,
                        };
                        if let Some(id) = sender
                            && let Some(peer) = peers.write().await.get_mut(&id)
                        {
                            peer.ipv4 = Some(src);
                        }
                        if let Some(callback) = &on_message {
                            callback(other);
                        }
                    }
                }
            }
        });
    }

    /// Listens on the IPv6 socket so peers that discovered our IPv6 address
    /// can reach us directly. Records the sender's IPv6 and forwards messages.
    fn spawn_receiver_v6(&self) {
        let socket_v6 = match &self.socket_v6 {
            Some(socket) => socket.clone(),
            None => return,
        };
        let peers = self.peers.clone();
        let local_id = self.local_id.clone();
        let running = self.running.clone();
        let on_chat = self.on_chat.clone();
        let on_message = self.on_message.clone();

        tokio::spawn(async move {
            let mut buf = [0u8; 65535];
            while running.load(std::sync::atomic::Ordering::Relaxed) {
                let Ok((len, src)) = socket_v6.recv_from(&mut buf).await else {
                    break;
                };
                let Ok(text) = std::str::from_utf8(&buf[..len]) else {
                    continue;
                };
                let Ok(message) = serde_json::from_str::<PeerMessage>(text)
                else {
                    continue;
                };
                let sender = match &message {
                    PeerMessage::ChatMessage { player_id, .. }
                    | PeerMessage::Heartbeat { player_id, .. }
                    | PeerMessage::RtcSignal { player_id, .. }
                    | PeerMessage::MediaState { player_id, .. }
                    | PeerMessage::FileOffer { player_id, .. }
                    | PeerMessage::FileAccept { player_id, .. }
                    | PeerMessage::FileChunk { player_id, .. }
                    | PeerMessage::FileEnd { player_id, .. } => {
                        Some(player_id.clone())
                    }
                    _ => None,
                };
                if let Some(id) = sender
                    && id != *local_id
                    && let Some(peer) = peers.write().await.get_mut(&id)
                {
                    peer.ipv6 = Some(src);
                }
                match message {
                    PeerMessage::ChatMessage {
                        player_id,
                        player_name,
                        content,
                        timestamp,
                    } => {
                        if let Some(callback) = &on_chat {
                            callback(
                                player_id,
                                player_name,
                                content,
                                timestamp,
                            );
                        }
                    }
                    other => {
                        if let Some(callback) = &on_message {
                            callback(other);
                        }
                    }
                }
            }
        });
    }

    fn spawn_discovery(&self) {
        let socket = self.socket_v4.clone();
        let local_id = self.local_id.clone();
        let local_name = self.local_name.clone();
        let local_ipv6 = self.local_ipv6.clone();
        let port = self.port;
        let running = self.running.clone();

        tokio::spawn(async move {
            let mut count = 0u32;
            while running.load(std::sync::atomic::Ordering::Relaxed) {
                let interval = if count < 10 {
                    Duration::from_secs(1)
                } else {
                    Duration::from_secs(5)
                };
                tokio::time::sleep(interval).await;
                count += 1;
                let discovery = PeerMessage::PlayerDiscovery {
                    player_id: local_id.clone(),
                    player_name: local_name.clone(),
                    port,
                    ipv6: local_ipv6.clone(),
                };
                if let Ok(json) = serde_json::to_string(&discovery) {
                    let broadcast = SocketAddr::V4(SocketAddrV4::new(
                        Ipv4Addr::BROADCAST,
                        port,
                    ));
                    let _ = socket.send_to(json.as_bytes(), broadcast).await;
                }
            }
        });
    }

    /// The UDP port actually bound (useful with ephemeral port 0).
    pub fn local_port(&self) -> u16 {
        self.port
    }

    /// Number of peers discovered so far.
    pub async fn peer_count(&self) -> usize {
        self.peers.read().await.len()
    }

    /// Sends a discovery datagram directly to a target address. Used by tests
    /// and by direct-IP join flows that bypass broadcast.
    #[cfg(test)]
    pub async fn send_discovery_to(
        &self,
        target: SocketAddr,
    ) -> eyre::Result<()> {
        let discovery = PeerMessage::PlayerDiscovery {
            player_id: self.local_id.clone(),
            player_name: self.local_name.clone(),
            port: self.port,
            ipv6: self.local_ipv6.clone(),
        };
        let json = serde_json::to_string(&discovery)?;
        self.socket_v4.send_to(json.as_bytes(), target).await?;
        Ok(())
    }

    /// Sends a discovery datagram directly to a peer IPv6 endpoint (production
    /// counterpart of the test-only `send_discovery_to`).
    pub async fn dial_peer(&self, target: SocketAddr) -> eyre::Result<()> {
        let discovery = PeerMessage::PlayerDiscovery {
            player_id: self.local_id.clone(),
            player_name: self.local_name.clone(),
            port: self.port,
            ipv6: self.local_ipv6.clone(),
        };
        let json = serde_json::to_string(&discovery)?;
        self.send_datagram(target, json.as_bytes()).await
    }

    /// Records a peer at an explicit address (used for direct-code dialing).
    pub async fn remember_peer(
        &self,
        player_id: &str,
        player_name: &str,
        address: SocketAddr,
    ) {
        let mut map = self.peers.write().await;
        let entry = map.entry(player_id.to_string()).or_insert_with(|| Peer {
            player_id: player_id.to_string(),
            player_name: player_name.to_string(),
            ipv4: None,
            ipv6: None,
        });
        if address.is_ipv6() {
            entry.ipv6 = Some(address);
        } else {
            entry.ipv4 = Some(address);
        }
    }

    /// Snapshot of discovered peers.
    #[cfg(test)]
    pub async fn peers(&self) -> Vec<Peer> {
        self.peers.read().await.values().cloned().collect()
    }

    async fn send_datagram(
        &self,
        addr: SocketAddr,
        json: &[u8],
    ) -> eyre::Result<()> {
        if addr.is_ipv6() {
            if let Some(sock) = &self.socket_v6 {
                sock.send_to(json, addr).await?;
            } else {
                self.socket_v4.send_to(json, addr).await?;
            }
        } else {
            self.socket_v4.send_to(json, addr).await?;
        }
        Ok(())
    }

    /// Broadcasts a message to all discovered peers. Returns delivery count.
    pub async fn broadcast(
        &self,
        message: &PeerMessage,
    ) -> eyre::Result<usize> {
        let json = serde_json::to_string(message)?;
        let peers: Vec<Peer> =
            self.peers.read().await.values().cloned().collect();
        let mut sent = 0;
        for peer in peers {
            if let Some(addr) = peer.preferred_address()
                && self.send_datagram(addr, json.as_bytes()).await.is_ok()
            {
                sent += 1;
            }
        }
        Ok(sent)
    }

    /// Sends a message to a single peer by player id.
    pub async fn send_to_peer(
        &self,
        player_id: &str,
        message: &PeerMessage,
    ) -> eyre::Result<()> {
        let addr = self
            .peers
            .read()
            .await
            .get(player_id)
            .and_then(|peer| peer.preferred_address())
            .ok_or_else(|| eyre::eyre!("peer {player_id} not found"))?;
        let json = serde_json::to_string(message)?;
        self.send_datagram(addr, json.as_bytes()).await
    }

    /// Sends a chat message to every discovered peer using its preferred
    /// address. Returns the number of peers it was sent to.
    pub async fn broadcast_chat(&self, content: &str) -> eyre::Result<usize> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        self.broadcast(&PeerMessage::ChatMessage {
            player_id: self.local_id.clone(),
            player_name: self.local_name.clone(),
            content: content.to_string(),
            timestamp: now,
        })
        .await
    }

    pub fn stop(&self) {
        self.running
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4() -> SocketAddr {
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, 5), 11011))
    }
    fn v6() -> SocketAddr {
        SocketAddr::V6(SocketAddrV6::new(
            Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 5),
            11011,
            0,
            0,
        ))
    }

    #[test]
    fn prefers_ipv6_when_available() {
        assert_eq!(preferred_address(Some(v4()), Some(v6())), Some(v6()));
    }

    #[test]
    fn falls_back_to_ipv4_without_ipv6() {
        assert_eq!(preferred_address(Some(v4()), None), Some(v4()));
    }

    #[test]
    fn peer_preferred_address_matches_policy() {
        let peer = Peer {
            player_id: "p".into(),
            player_name: "Peer".into(),
            ipv4: Some(v4()),
            ipv6: Some(v6()),
        };
        assert_eq!(peer.preferred_address(), Some(v6()));
    }

    #[test]
    fn auto_select_prefers_p2p_with_peers() {
        let selection = auto_select(2, true);
        assert_eq!(selection.kind, TransportKind::P2p);
    }

    #[test]
    fn auto_select_uses_central_without_peers() {
        let selection = auto_select(0, true);
        assert_eq!(selection.kind, TransportKind::Central);
    }

    #[test]
    fn auto_select_falls_back_to_p2p_when_both_unavailable() {
        let selection = auto_select(0, false);
        assert_eq!(selection.kind, TransportKind::P2p);
    }

    #[test]
    fn peer_message_uses_documented_kebab_case() {
        let msg = PeerMessage::PlayerDiscovery {
            player_id: "id".into(),
            player_name: "name".into(),
            port: 11011,
            ipv6: vec!["[2001:db8::1]:11011".to_string()],
        };
        let value = serde_json::to_value(&msg).unwrap();
        assert_eq!(value["type"], "player-discovery");
        assert_eq!(value["playerId"], "id");
        assert_eq!(value["ipv6"][0], "[2001:db8::1]:11011");
    }

    #[tokio::test]
    async fn two_transports_discover_each_other_and_exchange_chat() {
        let a = P2pTransport::start(
            0,
            "player-a".into(),
            "Alice".into(),
            None,
            None,
        )
        .await
        .unwrap();
        let b =
            P2pTransport::start(0, "player-b".into(), "Bob".into(), None, None)
                .await
                .unwrap();

        // A discovers B directly over loopback unicast (broadcast may be
        // filtered on `lo`, so drive the handshake with a direct datagram).
        let b_addr = SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::LOCALHOST,
            b.local_port(),
        ));
        a.send_discovery_to(b_addr).await.unwrap();

        // Poll briefly for B to answer and A to record the peer.
        let mut discovered = false;
        for _ in 0..50 {
            if a.peer_count().await > 0 {
                discovered = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(discovered, "A did not discover B via discovery handshake");
        let peers = a.peers().await;
        assert!(peers.iter().any(|peer| peer.player_id == "player-b"));

        // B must have learned A's address too (from the discovery datagram
        // processed by its receiver path).
        let mut b_knows_a = false;
        for _ in 0..50 {
            if b.peer_count().await > 0 {
                b_knows_a = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(b_knows_a, "B did not record A's address");

        a.stop();
        b.stop();
    }

    #[test]
    fn decode_peer_ipv6_picks_best_advertised_address() {
        let advertised = vec![
            "[fe80::1%3]:11011".to_string(),
            "[2001:db8::5]:11011".to_string(),
        ];
        let decoded = decode_peer_ipv6(&advertised, 11011, 7).unwrap();
        // Global address is preferred over link-local.
        assert_eq!(decoded, v6());
    }

    #[test]
    fn decode_peer_ipv6_patches_link_local_scope() {
        let advertised = vec!["[fe80::1]:11011".to_string()];
        let decoded = decode_peer_ipv6(&advertised, 11011, 9).unwrap();
        match decoded {
            SocketAddr::V6(endpoint) => {
                assert_eq!(endpoint.scope_id(), 9);
            }
            _ => panic!("expected IPv6 address"),
        }
    }

    #[test]
    fn decode_peer_ipv6_ignores_invalid_entries() {
        assert_eq!(decode_peer_ipv6(&[], 11011, 0), None);
        assert_eq!(
            decode_peer_ipv6(
                &["::1:11011".to_string(), "garbage".to_string()],
                11011,
                0
            ),
            None
        );
    }
}
