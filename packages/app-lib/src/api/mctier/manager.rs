//! Global room session manager. Holds the single active room connection and
//! exposes snapshot + operations consumed by the Tauri command layer.

use std::sync::Arc;

use tokio::sync::Mutex;

use super::identity::RoomIdentity;
use super::session::{
    ChatEntry, ConnectionPhase, RoomConfig, RoomSession, RoomSessionState,
};

static SESSION: std::sync::LazyLock<Mutex<Option<RoomSession>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));
static STATE: std::sync::LazyLock<Arc<Mutex<RoomSessionState>>> =
    std::sync::LazyLock::new(|| {
        Arc::new(Mutex::new(RoomSessionState::default()))
    });

/// Public snapshot of the room session for the frontend.
#[derive(Clone, Debug, serde::Serialize)]
pub struct RoomSnapshot {
    pub phase: ConnectionPhase,
    pub players: Vec<super::PlayerInfo>,
    pub local_identity: Option<RoomIdentity>,
    pub last_error: Option<String>,
    pub chat: Vec<ChatEntry>,
}

pub async fn snapshot() -> RoomSnapshot {
    let state = STATE.lock().await;
    RoomSnapshot {
        phase: state.phase,
        players: state.players.clone(),
        local_identity: state.local_identity.clone(),
        last_error: state.last_error.clone(),
        chat: state.chat.clone(),
    }
}

/// Connects to a room, replacing any active session.
pub async fn connect(
    config: RoomConfig,
    client_version: String,
) -> eyre::Result<()> {
    disconnect().await;
    let session =
        RoomSession::connect(config, client_version, STATE.clone()).await?;
    *SESSION.lock().await = Some(session);
    Ok(())
}

pub async fn disconnect() {
    let mut guard = SESSION.lock().await;
    *guard = None;
    let mut state = STATE.lock().await;
    state.phase = ConnectionPhase::Disconnected;
    state.players.clear();
    state.chat.clear();
    state.last_error = None;
}

pub async fn is_connected() -> bool {
    SESSION.lock().await.is_some()
}

pub async fn request_players() -> eyre::Result<()> {
    let guard = SESSION.lock().await;
    let session = guard
        .as_ref()
        .ok_or_else(|| eyre::eyre!("no active room session"))?;
    session.request_players().await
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
    let guard = SESSION.lock().await;
    let session = guard
        .as_ref()
        .ok_or_else(|| eyre::eyre!("no active room session"))?;
    session.send_chat(trimmed).await
}
