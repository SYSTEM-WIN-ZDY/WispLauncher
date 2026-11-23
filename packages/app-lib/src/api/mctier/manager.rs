//! Global room session manager. Holds the active room transport (P2P or
//! central signaling) and exposes snapshot + operations for the Tauri layer.
//!
//! On connect it prefers P2P when LAN peers are discovered, and falls back to
//! central WebSocket signaling when no peers are found but the server is
//! reachable.

use std::sync::Arc;

use tokio::sync::Mutex;

/// Version string advertised to the MCTier v3 signaling server. The server
/// enforces a minimum client version (3.8.0); Wisp's own version is unrelated
/// to MCTier's protocol compatibility, so we declare a supported protocol
/// version instead of our launcher version.
const MCTIER_PROTOCOL_CLIENT_VERSION: &str = "3.10.0";

use super::identity::RoomIdentity;
use super::p2p::{
    P2pTransport, TransportKind, TransportSelection, auto_select,
};
use super::session::{
    ChatEntry, ConnectionPhase, RoomConfig, RoomSession, RoomSessionState,
};

static SESSION: std::sync::LazyLock<Mutex<Option<RoomSession>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));
static P2P: std::sync::LazyLock<Mutex<Option<P2pTransport>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));
static STATE: std::sync::LazyLock<Arc<Mutex<RoomSessionState>>> =
    std::sync::LazyLock::new(|| {
        Arc::new(Mutex::new(RoomSessionState::default()))
    });
static SELECTION: std::sync::LazyLock<Mutex<Option<TransportSelection>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));
/// Peer IPv6 endpoint from an invite code, for direct dialing.
static DIRECT_TARGET: std::sync::LazyLock<
    Mutex<Option<std::net::SocketAddrV6>>,
> = std::sync::LazyLock::new(|| Mutex::new(None));

/// Public snapshot of the room session for the frontend.
#[derive(Clone, Debug, serde::Serialize)]
pub struct RoomSnapshot {
    pub phase: ConnectionPhase,
    pub players: Vec<super::PlayerInfo>,
    pub local_identity: Option<RoomIdentity>,
    pub last_error: Option<String>,
    pub chat: Vec<ChatEntry>,
    pub transport: Option<TransportKind>,
    pub transport_reason: Option<String>,
    pub p2p_peers: usize,
    /// Virtual IP assigned by EasyTier, when the virtual LAN is active.
    pub easytier_ip: Option<String>,
    /// The selected connection strategy.
    pub strategy: Option<super::strategy::ConnectionStrategy>,
    /// This host's public IPv6 endpoint, when available.
    pub public_ipv6: Option<String>,
    /// Invite code representing our public IPv6 (share with the other party).
    pub invite_code: Option<String>,
}

pub async fn snapshot() -> RoomSnapshot {
    let state = STATE.lock().await;
    let selection = SELECTION.lock().await.clone();
    let p2p_guard = P2P.lock().await;
    let (p2p_peers, listen_port) = match p2p_guard.as_ref() {
        Some(transport) => {
            (transport.peer_count().await, transport.local_port())
        }
        None => (0, super::p2p::P2P_PORT),
    };
    drop(p2p_guard);
    let public = super::ipv6::public_ipv6_endpoint(listen_port);
    RoomSnapshot {
        phase: state.phase,
        players: state.players.clone(),
        local_identity: state.local_identity.clone(),
        last_error: state.last_error.clone(),
        chat: state.chat.clone(),
        transport: selection.as_ref().map(|selection| selection.kind),
        transport_reason: selection.map(|selection| selection.reason),
        p2p_peers,
        easytier_ip: crate::easytier::get_state().await.virtual_ip,
        strategy: SELECTION
            .lock()
            .await
            .as_ref()
            .map(|selection| selection.strategy),
        public_ipv6: public.as_ref().map(|endpoint| endpoint.to_string()),
        invite_code: public.as_ref().map(super::ipv6::create_invite_code),
    }
}

/// How long to wait for LAN peers before deciding central fallback.
const P2P_DISCOVERY_WINDOW: std::time::Duration =
    std::time::Duration::from_millis(2500);

/// Connects to a room, replacing any active session. Tries P2P first, then
/// central signaling. With P2P, chat works on the LAN immediately while the
/// periodic discovery task keeps finding newly joined peers.
pub async fn connect(
    config: RoomConfig,
    _client_version: String,
) -> eyre::Result<()> {
    tracing::info!(?config, "mctier connect: start");
    disconnect().await;

    let key = p256::ecdsa::SigningKey::random(&mut rand::rngs::OsRng);
    let identity = super::identity::generate_identity(&key);
    {
        let mut state = STATE.lock().await;
        state.local_identity = Some(identity.clone());
        state.phase = ConnectionPhase::Connecting;
    }

    // 1. If a peer supplied a direct-connect code, decode it up front. An
    //    invalid code is a hard error so the user can correct it.
    let direct_target = match &config.direct_code {
        Some(code) if !code.trim().is_empty() => Some(
            super::ipv6::parse_invite_code(code)
                .ok_or_else(|| eyre::eyre!("invalid IPv6 invite code"))?,
        ),
        _ => None,
    };
    *DIRECT_TARGET.lock().await = direct_target;

    // 2. Detect a local public IPv6 (2000::/3) on our P2P port.
    let public_ipv6 =
        super::ipv6::public_ipv6_endpoint(super::p2p::P2P_PORT).is_some();

    // 3. Try to form the EasyTier overlay. Failure is not fatal — the strategy
    //    falls back to IPv6 codes or central signaling.
    let mut easytier_ok = false;
    if config.use_easytier && direct_target.is_none() {
        let secret = config
            .lobby_password
            .clone()
            .unwrap_or_else(|| config.lobby_name.clone());
        match crate::easytier::start_network(
            config.lobby_name.clone(),
            secret,
            config.easytier_nodes.clone(),
        )
        .await
        {
            Ok(()) => {
                for _ in 0..40 {
                    if crate::easytier::get_state().await.virtual_ip.is_some() {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(250))
                        .await;
                }
                easytier_ok =
                    crate::easytier::get_state().await.virtual_ip.is_some();
            }
            Err(error) => {
                tracing::warn!(?error, "EasyTier network failed to start");
            }
        }
    }

    tracing::info!(
        easytier_ok,
        public_ipv6,
        "mctier connect:EasyTier/IPv6 probed"
    );

    // 4. Probe central reachability (cheap TCP connect).
    let central_reachable = probe_central(&config.server_url).await;
    tracing::info!(central_reachable, "mctier connect: central probed");

    // 5. Choose the high-level strategy.
    let strategy_input = super::strategy::StrategyInput {
        easytier_ok,
        public_ipv6,
        has_direct_code: direct_target.is_some(),
        central_reachable,
    };
    let strategy = super::strategy::choose(&strategy_input);
    tracing::info!(?strategy, "mctier connect: strategy chosen");

    // 6. Start the P2P transport (used by all strategies except Central).
    let chat_state = STATE.clone();
    let p2p = P2pTransport::start(
        super::p2p::P2P_PORT,
        identity.client_id.clone(),
        config.player_name.clone(),
        Some(Arc::new(
            move |player_id, player_name, content, timestamp| {
                let state = chat_state.clone();
                tokio::spawn(async move {
                    let mut guard = state.lock().await;
                    guard.chat.push(ChatEntry {
                        from: player_id,
                        player_name,
                        content,
                        timestamp,
                    });
                    if guard.chat.len() > 500 {
                        guard.chat.remove(0);
                    }
                });
            },
        )),
        Some(Arc::new(|message| {
            tokio::spawn(async move {
                super::media::on_peer_message(message).await;
            });
        })),
    )
    .await?;
    tracing::info!(
        port = p2p.local_port(),
        "mctier connect: P2P transport started"
    );

    // When a direct code was supplied, dial that peer immediately so it appears
    // in the discovered peer set (and direct chat/media can follow).
    if let Some(target) = direct_target {
        let target_addr = std::net::SocketAddr::V6(target);
        p2p.dial_peer(target_addr).await.ok();
        p2p.remember_peer("direct-peer", "Direct peer", target_addr)
            .await;
    }

    tokio::time::sleep(P2P_DISCOVERY_WINDOW).await;
    let p2p_peers = p2p.peer_count().await;

    // 7. Map the strategy to a transport. Direct/code and EasyTier strategies
    //    all ride the P2P transport; only Central uses the WebSocket session.
    let mut selection = match strategy {
        super::strategy::ConnectionStrategy::Central => auto_select(0, true),
        _ => auto_select(p2p_peers.max(1), central_reachable),
    };
    selection = selection.with_strategy(strategy);

    match selection.kind {
        TransportKind::P2p => {
            let mut state = STATE.lock().await;
            state.phase = ConnectionPhase::Connected;
            *P2P.lock().await = Some(p2p);
        }
        TransportKind::Central => {
            drop(p2p);
            crate::easytier::stop_network().await;
            let session = RoomSession::connect(
                config,
                MCTIER_PROTOCOL_CLIENT_VERSION.to_string(),
                STATE.clone(),
            )
            .await?;
            *SESSION.lock().await = Some(session);
        }
    }

    tracing::info!(?selection, "mctier connect: finished OK");
    *SELECTION.lock().await = Some(selection);
    Ok(())
}

/// Lightweight TCP probe of the central signaling host:port. Returns true if
/// a connection can be established (WebSocket upgrade not required).
async fn probe_central(server_url: &str) -> bool {
    use async_tungstenite::tungstenite::client::IntoClientRequest;
    let Ok(request) = server_url.into_client_request() else {
        return false;
    };
    let Some(host) = request.uri().host() else {
        return false;
    };
    let port = request.uri().port_u16().unwrap_or(443);
    let addr = format!("{host}:{port}");
    match tokio::time::timeout(
        std::time::Duration::from_secs(3),
        tokio::net::TcpStream::connect(&addr),
    )
    .await
    {
        Ok(Ok(_)) => true,
        _ => false,
    }
}

pub async fn disconnect() {
    if let Some(transport) = P2P.lock().await.take() {
        transport.stop();
    }
    crate::easytier::stop_network().await;
    super::media::clear().await;
    *SESSION.lock().await = None;
    *SELECTION.lock().await = None;
    let mut state = STATE.lock().await;
    state.phase = ConnectionPhase::Disconnected;
    state.players.clear();
    state.chat.clear();
    state.last_error = None;
}

pub async fn is_connected() -> bool {
    SESSION.lock().await.is_some() || P2P.lock().await.is_some()
}

pub async fn request_players() -> eyre::Result<()> {
    let guard = SESSION.lock().await;
    if let Some(session) = guard.as_ref() {
        return session.request_players().await;
    }
    // In P2P mode players are discovered automatically; nothing to request.
    Ok(())
}

pub async fn send_chat(text: &str) -> eyre::Result<()> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        eyre::bail!("chat message is empty");
    }
    const MAX_CHAT_TEXT_LENGTH: usize = 1000;
    if trimmed.chars().count() > MAX_CHAT_TEXT_LENGTH {
        eyre::bail!("chat message exceeds {MAX_CHAT_TEXT_LENGTH} characters");
    }

    let selection = SELECTION.lock().await.clone();
    match selection.as_ref().map(|selection| selection.kind) {
        Some(TransportKind::P2p) => {
            let guard = P2P.lock().await;
            let transport = guard
                .as_ref()
                .ok_or_else(|| eyre::eyre!("no active P2P session"))?;
            transport.broadcast_chat(trimmed).await?;
            Ok(())
        }
        _ => {
            let guard = SESSION.lock().await;
            let session = guard
                .as_ref()
                .ok_or_else(|| eyre::eyre!("no active room session"))?;
            session.send_chat(trimmed).await
        }
    }
}

/// Requires an active P2P transport (media/file features need P2P).
async fn require_p2p() -> eyre::Result<()> {
    if P2P.lock().await.is_none() {
        eyre::bail!("media features require an active P2P room connection");
    }
    Ok(())
}

pub async fn send_rtc_signal(
    to: String,
    kind: String,
    session: String,
    payload: String,
) -> eyre::Result<()> {
    require_p2p().await?;
    let guard = P2P.lock().await;
    let transport = guard.as_ref().unwrap();
    super::media::send_signal(transport, &to, &kind, &session, &payload).await
}

pub async fn send_media_state(kind: String, enabled: bool) -> eyre::Result<()> {
    require_p2p().await?;
    let guard = P2P.lock().await;
    let transport = guard.as_ref().unwrap();
    super::media::send_media_state(transport, &kind, enabled).await
}

/// Sends a file to all peers, chunked over P2P datagrams. `bytes` is the raw
/// file content; the frontend reads files into memory before calling.
pub async fn send_file(name: String, bytes: Vec<u8>) -> eyre::Result<String> {
    require_p2p().await?;
    const CHUNK_SIZE: usize = 32 * 1024;
    let id = uuid::Uuid::new_v4().to_string();
    let size = bytes.len() as u64;
    let chunks = super::media::chunk_count(size, CHUNK_SIZE as u64);
    let hash = super::media::sha256_hex(&bytes);
    let guard = P2P.lock().await;
    let transport = guard.as_ref().unwrap();
    use super::p2p::PeerMessage;
    transport
        .broadcast(&PeerMessage::FileOffer {
            player_id: String::new(),
            id: id.clone(),
            name: name.clone(),
            size,
            chunks,
            hash: hash.clone(),
        })
        .await?;
    use base64::Engine;
    for (index, piece) in bytes.chunks(CHUNK_SIZE).enumerate() {
        let data = base64::engine::general_purpose::STANDARD.encode(piece);
        transport
            .broadcast(&PeerMessage::FileChunk {
                player_id: String::new(),
                id: id.clone(),
                index: index as u32,
                data,
            })
            .await?;
    }
    transport
        .broadcast(&PeerMessage::FileEnd {
            player_id: String::new(),
            id: id.clone(),
        })
        .await?;
    Ok(id)
}

pub async fn accept_file(id: String, accepted: bool) -> eyre::Result<()> {
    require_p2p().await?;
    let guard = P2P.lock().await;
    let transport = guard.as_ref().unwrap();
    transport
        .send_to_peer(
            &super::media::incoming_files()
                .await
                .into_iter()
                .find(|file| file.id == id)
                .map(|file| file.from)
                .unwrap_or_default(),
            &super::p2p::PeerMessage::FileAccept {
                player_id: String::new(),
                id,
                accepted,
            },
        )
        .await
}
