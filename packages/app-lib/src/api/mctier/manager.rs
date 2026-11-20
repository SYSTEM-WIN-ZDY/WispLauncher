//! Global room session manager. Holds the active room transport (P2P or
//! central signaling) and exposes snapshot + operations for the Tauri layer.
//!
//! On connect it prefers P2P when LAN peers are discovered, and falls back to
//! central WebSocket signaling when no peers are found but the server is
//! reachable.

use std::sync::Arc;

use tokio::sync::Mutex;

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
}

pub async fn snapshot() -> RoomSnapshot {
    let state = STATE.lock().await;
    let selection = SELECTION.lock().await.clone();
    let p2p_peers = match P2P.lock().await.as_ref() {
        Some(transport) => transport.peer_count().await,
        None => 0,
    };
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
    client_version: String,
) -> eyre::Result<()> {
    disconnect().await;

    let key = p256::ecdsa::SigningKey::random(&mut rand::rngs::OsRng);
    let identity = super::identity::generate_identity(&key);
    {
        let mut state = STATE.lock().await;
        state.local_identity = Some(identity.clone());
        state.phase = ConnectionPhase::Connecting;
    }

    // When requested, form the EasyTier virtual LAN first so P2P discovery
    // and chat travel over the 10.126.126.x overlay instead of the LAN.
    if config.use_easytier {
        let secret = config
            .lobby_password
            .clone()
            .unwrap_or_else(|| config.lobby_name.clone());
        crate::easytier::start_network(
            config.lobby_name.clone(),
            secret,
            config.easytier_nodes.clone(),
        )
        .await?;
        // Wait briefly for the virtual IP to be assigned.
        for _ in 0..40 {
            if crate::easytier::get_state().await.virtual_ip.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }

    // Start P2P transport and give discovery a short window to find peers.
    let chat_state = STATE.clone();
    let p2p = P2pTransport::start(
        11011,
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
    )
    .await?;

    tokio::time::sleep(P2P_DISCOVERY_WINDOW).await;
    let p2p_peers = p2p.peer_count().await;

    // Probe central reachability with a short timeout.
    let central_reachable = probe_central(&config.server_url).await;
    let selection = auto_select(p2p_peers, central_reachable);

    match selection.kind {
        TransportKind::P2p => {
            let mut state = STATE.lock().await;
            state.phase = ConnectionPhase::Connected;
            *P2P.lock().await = Some(p2p);
        }
        TransportKind::Central => {
            // Drop P2P to avoid duplicate chat delivery; keep central only.
            drop(p2p);
            let session =
                RoomSession::connect(config, client_version, STATE.clone())
                    .await?;
            *SESSION.lock().await = Some(session);
        }
    }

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
