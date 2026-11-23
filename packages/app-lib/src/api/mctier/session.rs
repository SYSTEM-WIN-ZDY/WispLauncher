//! Room session state machine and signaling transport.
//!
//! The connection handshake is factored into a pure state machine so the
//! challenge/register sequence can be tested without a live server.

use std::sync::Arc;

use futures::StreamExt;
use p256::ecdsa::SigningKey;
use serde_json::json;
use tokio::sync::Mutex;

use super::identity::{RoomIdentity, sign_registration};
use super::protocol::{PlayerInfo, RoomMessage, SignalingEnvelope};

/// Current phase of a room connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionPhase {
    Disconnected,
    Connecting,
    AwaitingChallenge,
    Registering,
    Connected,
}

/// Describes a room to join or create.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomConfig {
    pub server_url: String,
    pub player_name: String,
    pub lobby_name: String,
    pub lobby_password: Option<String>,
    pub virtual_ip: String,
    pub entry_mode: String,
    /// Whether to form an EasyTier virtual LAN before P2P discovery.
    #[serde(default)]
    pub use_easytier: bool,
    /// EasyTier peer nodes (used when `use_easytier` is true).
    #[serde(default)]
    pub easytier_nodes: Vec<String>,
    /// Optional peer invite code for direct IPv6 connection.
    #[serde(default)]
    pub direct_code: Option<String>,
}

/// MCTier's signaling server only accepts virtual IPs in 10.126.126.1-254.
/// Coerce an out-of-range value into that subnet, deriving the host octet
/// deterministically from the client id so it stays stable across reconnects.
fn normalize_virtual_ip(requested: &str, client_id: &str) -> String {
    let valid = requested
        .strip_prefix("10.126.126.")
        .and_then(|host| host.parse::<u8>().ok())
        .is_some_and(|host| (1..=254).contains(&host));
    if valid {
        return requested.to_string();
    }
    let seed = client_id
        .chars()
        .filter(|ch| ch.is_ascii_hexdigit())
        .take(2)
        .collect::<String>();
    let host = u8::from_str_radix(&seed, 16).unwrap_or(5).clamp(1, 254);
    format!("10.126.126.{host}")
}

/// Decides whether an inbound challenge frame can be answered, and produces
/// the registration frame on success. Pure: no I/O, no global state.
fn registration_for_challenge(
    config: &RoomConfig,
    key: &SigningKey,
    challenge: &str,
    protocol_version: u8,
    client_version: &str,
) -> eyre::Result<String> {
    if protocol_version != 3 {
        eyre::bail!(
            "unsupported signaling protocol version {protocol_version}"
        );
    }
    let proof = sign_registration(
        key,
        challenge,
        &config.lobby_name,
        &config.virtual_ip,
    )?;
    let virtual_ip =
        normalize_virtual_ip(&config.virtual_ip, &proof.identity.client_id);
    // If normalization changed the IP, re-sign with the normalized value so
    // the canonical signature matches the frame the server receives.
    let proof =
        sign_registration(key, challenge, &config.lobby_name, &virtual_ip)?;
    let frame = SignalingEnvelope::RegisterV3 {
        protocol_version: 3,
        identity_public_key: proof.identity.public_key.clone(),
        challenge_signature: proof.challenge_signature,
        player_name: config.player_name.clone(),
        virtual_ip,
        lobby_name: config.lobby_name.clone(),
        lobby_password: config.lobby_password.clone().unwrap_or_default(),
        entry_mode: config.entry_mode.clone(),
        client_version: client_version.to_string(),
        use_domain: false,
    };
    serde_json::to_string(&frame).map_err(Into::into)
}

/// A single received chat message.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatEntry {
    pub from: String,
    pub player_name: String,
    pub content: String,
    pub timestamp: i64,
}

/// Live room session state shared with the frontend.
#[derive(Clone, Debug)]
pub struct RoomSessionState {
    pub phase: ConnectionPhase,
    pub players: Vec<PlayerInfo>,
    pub local_identity: Option<RoomIdentity>,
    pub last_error: Option<String>,
    pub chat: Vec<ChatEntry>,
}

impl Default for RoomSessionState {
    fn default() -> Self {
        Self {
            phase: ConnectionPhase::Disconnected,
            players: Vec::new(),
            local_identity: None,
            last_error: None,
            chat: Vec::new(),
        }
    }
}

const MAX_CHAT_ENTRIES: usize = 500;

/// A live signaling connection. Owns the write half of the WebSocket and
/// updates shared state as frames arrive.
pub struct RoomSession {
    pub(crate) state: Arc<Mutex<RoomSessionState>>,
    writer: Arc<
        Mutex<
            async_tungstenite::WebSocketSender<
                async_tungstenite::tokio::ConnectStream,
            >,
        >,
    >,
    key: SigningKey,
    config: RoomConfig,
    client_version: String,
    /// Set to true when the session is dropping, to stop the heartbeat task.
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for RoomSession {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// MCTier's signaling server expects a WebSocket ping every ~15s and drops
/// idle connections. Send one at half that interval to stay alive.
const HEARTBEAT_INTERVAL: std::time::Duration =
    std::time::Duration::from_secs(7);

impl RoomSession {
    /// Connects, performs the v3 challenge handshake, and spawns a reader
    /// task that keeps `state` current until the socket closes.
    pub async fn connect(
        config: RoomConfig,
        client_version: String,
        state: Arc<Mutex<RoomSessionState>>,
    ) -> eyre::Result<Self> {
        use async_tungstenite::tungstenite::client::IntoClientRequest;

        let request = config.server_url.clone().into_client_request()?;
        let (socket, _) =
            async_tungstenite::tokio::connect_async(request).await?;
        let (writer, mut reader) = socket.split();

        {
            let mut guard = state.lock().await;
            guard.phase = ConnectionPhase::AwaitingChallenge;
            guard.last_error = None;
        }

        let key = SigningKey::random(&mut rand::rngs::OsRng);

        loop {
            let frame = reader.next().await.ok_or_else(|| {
                eyre::eyre!("signaling server closed before challenge")
            })??;
            let text = match frame {
                async_tungstenite::tungstenite::Message::Text(text) => text,
                async_tungstenite::tungstenite::Message::Close(_) => {
                    eyre::bail!("signaling server closed before challenge")
                }
                _ => continue,
            };
            let message: RoomMessage = serde_json::from_str(&text)?;
            match message {
                RoomMessage::ServerChallenge {
                    challenge,
                    protocol_version,
                    lobby_entry_modes: _,
                } => {
                    let registration = registration_for_challenge(
                        &config,
                        &key,
                        &challenge,
                        protocol_version,
                        &client_version,
                    )?;
                    let mut writer = writer;
                    writer
                        .send(async_tungstenite::tungstenite::Message::Text(
                            registration.into(),
                        ))
                        .await?;
                    let identity = super::identity::generate_identity(&key);
                    let mut guard = state.lock().await;
                    guard.phase = ConnectionPhase::Registering;
                    guard.local_identity = Some(identity);
                    drop(guard);
                    let writer = Arc::new(Mutex::new(writer));
                    let session = Self {
                        state,
                        writer: writer.clone(),
                        key,
                        config,
                        client_version,
                        stop: Arc::new(std::sync::atomic::AtomicBool::new(
                            false,
                        )),
                    };
                    session.spawn_reader(reader);
                    session.spawn_heartbeat(writer);
                    return Ok(session);
                }
                RoomMessage::RegisterError { message } => {
                    eyre::bail!(
                        "registration rejected: {}",
                        message.unwrap_or_default()
                    )
                }
                RoomMessage::VersionTooOld { message } => {
                    eyre::bail!(
                        "server rejected client version: {}",
                        message.unwrap_or_default()
                    )
                }
                _ => continue,
            }
        }
    }

    fn spawn_reader(
        &self,
        mut reader: async_tungstenite::WebSocketReceiver<
            async_tungstenite::tokio::ConnectStream,
        >,
    ) {
        let state = self.state.clone();
        tokio::spawn(async move {
            while let Some(Ok(frame)) = reader.next().await {
                if let async_tungstenite::tungstenite::Message::Text(text) =
                    frame
                {
                    if let Ok(message) =
                        serde_json::from_str::<RoomMessage>(&text)
                    {
                        apply_server_message(&state, message).await;
                    }
                }
            }
            let mut guard = state.lock().await;
            if guard.phase != ConnectionPhase::Disconnected {
                guard.phase = ConnectionPhase::Disconnected;
            }
        });
    }

    /// Keeps the signaling connection alive with periodic pings.
    fn spawn_heartbeat(
        &self,
        writer: Arc<
            Mutex<
                async_tungstenite::WebSocketSender<
                    async_tungstenite::tokio::ConnectStream,
                >,
            >,
        >,
    ) {
        let stop = self.stop.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(HEARTBEAT_INTERVAL);
            interval.tick().await; // first tick is immediate; skip it
            loop {
                interval.tick().await;
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let mut guard = writer.lock().await;
                if guard
                    .send(async_tungstenite::tungstenite::Message::Text(
                        "{\"type\":\"ping\"}".into(),
                    ))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
    }

    /// Sends a JSON frame to the signaling server.
    pub async fn send(&self, value: serde_json::Value) -> eyre::Result<()> {
        let mut writer = self.writer.lock().await;
        writer
            .send(async_tungstenite::tungstenite::Message::Text(
                value.to_string().into(),
            ))
            .await?;
        Ok(())
    }

    pub async fn request_players(&self) -> eyre::Result<()> {
        self.send(json!({ "type": "players-list-request" })).await
    }

    pub async fn send_chat(&self, text: &str) -> eyre::Result<()> {
        let identity = self
            .state
            .lock()
            .await
            .local_identity
            .clone()
            .map(|identity| identity.client_id)
            .unwrap_or_default();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        self.send(json!({
            "type": "chat-message",
            "from": identity,
            "playerId": identity,
            "playerName": self.config.player_name,
            "content": text,
            "timestamp": now,
        }))
        .await
    }

    pub fn config(&self) -> &RoomConfig {
        &self.config
    }

    pub fn client_version(&self) -> &str {
        &self.client_version
    }

    pub fn signing_key(&self) -> &SigningKey {
        &self.key
    }
}

/// Applies a server frame to shared state. Pure over the state passed in.
async fn apply_server_message(
    state: &Arc<Mutex<RoomSessionState>>,
    message: RoomMessage,
) {
    let mut guard = state.lock().await;
    match message {
        RoomMessage::RegisterSuccess { .. } => {
            guard.phase = ConnectionPhase::Connected;
        }
        RoomMessage::RegisterError { message } => {
            guard.last_error = message;
            guard.phase = ConnectionPhase::Disconnected;
        }
        RoomMessage::VersionTooOld { message } => {
            guard.last_error = message.or_else(|| {
                Some("signaling server rejected this client version".into())
            });
            guard.phase = ConnectionPhase::Disconnected;
        }
        RoomMessage::PlayersList { players } => {
            guard.players = players;
        }
        RoomMessage::PlayerJoined {
            player_id,
            player_name,
        } => {
            if !guard.players.iter().any(|p| p.player_id == player_id) {
                guard.players.push(PlayerInfo {
                    player_id,
                    player_name,
                });
            }
        }
        RoomMessage::PlayerLeft { player_id } => {
            guard.players.retain(|p| p.player_id != player_id);
        }
        RoomMessage::ChatMessage {
            from,
            player_name,
            content,
            timestamp,
            ..
        } => {
            guard.chat.push(ChatEntry {
                from,
                player_name,
                content,
                timestamp: timestamp.unwrap_or_default(),
            });
            if guard.chat.len() > MAX_CHAT_ENTRIES {
                guard.chat.remove(0);
            }
        }
        RoomMessage::Pong => {}
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_out_of_range_virtual_ip() {
        let normalized = normalize_virtual_ip("10.114.0.2", "a1b2c3");
        assert!(normalized.starts_with("10.126.126."));
        let host: u8 = normalized.rsplit('.').next().unwrap().parse().unwrap();
        assert!((1..=254).contains(&host));
    }

    #[test]
    fn keeps_valid_virtual_ip() {
        assert_eq!(
            normalize_virtual_ip("10.126.126.42", "a1b2c3"),
            "10.126.126.42"
        );
    }

    fn config() -> RoomConfig {
        RoomConfig {
            server_url: "ws://localhost:11011".to_string(),
            player_name: "Wisp".to_string(),
            lobby_name: "Lobby".to_string(),
            lobby_password: None,
            virtual_ip: "10.114.0.2".to_string(),
            entry_mode: "create".to_string(),
            use_easytier: false,
            easytier_nodes: Vec::new(),
            direct_code: None,
        }
    }

    #[test]
    fn registration_rejects_wrong_protocol_version() {
        let key = SigningKey::from_bytes((&[3u8; 32]).into()).unwrap();
        let result = registration_for_challenge(
            &config(),
            &key,
            &"a".repeat(64),
            2,
            "0.0.1-beta1",
        );
        assert!(result.is_err());
    }

    #[test]
    fn registration_produces_register_v3_frame() {
        let key = SigningKey::from_bytes((&[3u8; 32]).into()).unwrap();
        let frame = registration_for_challenge(
            &config(),
            &key,
            &"a".repeat(64),
            3,
            "0.0.1-beta1",
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&frame).unwrap();
        assert_eq!(value["type"], "register-v3");
        assert_eq!(value["protocolVersion"], 3);
        assert_eq!(value["entryMode"], "create");
        assert_eq!(value["clientVersion"], "0.0.1-beta1");
    }

    #[tokio::test]
    async fn server_frames_update_shared_state() {
        let state = Arc::new(Mutex::new(RoomSessionState::default()));
        apply_server_message(
            &state,
            RoomMessage::RegisterSuccess {
                player_id: "me".to_string(),
            },
        )
        .await;
        assert_eq!(state.lock().await.phase, ConnectionPhase::Connected);
        apply_server_message(
            &state,
            RoomMessage::PlayerJoined {
                player_id: "p1".to_string(),
                player_name: "Peer".to_string(),
            },
        )
        .await;
        assert_eq!(state.lock().await.players.len(), 1);
        apply_server_message(
            &state,
            RoomMessage::PlayerLeft {
                player_id: "p1".to_string(),
            },
        )
        .await;
        assert!(state.lock().await.players.is_empty());
    }
}
