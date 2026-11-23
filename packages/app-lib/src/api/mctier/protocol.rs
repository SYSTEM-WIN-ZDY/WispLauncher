//! MCTier signaling v3 wire messages.
//!
//! Field names follow the documented protocol (`shared/signaling-protocol.json`)
//! so a Wisp client and an MCTier client can read each other's frames. Payload
//! validation and permission checks remain the responsibility of the caller.

use serde::{Deserialize, Serialize};

/// Outbound frames the client sends to the signaling server.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum SignalingEnvelope {
    RegisterV3 {
        #[serde(rename = "protocolVersion")]
        protocol_version: u8,
        #[serde(rename = "identityPublicKey")]
        identity_public_key: String,
        #[serde(rename = "challengeSignature")]
        challenge_signature: String,
        #[serde(rename = "playerName")]
        player_name: String,
        #[serde(rename = "virtualIp")]
        virtual_ip: String,
        #[serde(rename = "lobbyName")]
        lobby_name: String,
        /// The server requires a string (empty string for no password); a
        /// JSON `null` or omitted field is rejected as an invalid registration.
        #[serde(rename = "lobbyPassword")]
        lobby_password: String,
        #[serde(rename = "entryMode")]
        entry_mode: String,
        #[serde(rename = "clientVersion")]
        client_version: String,
        #[serde(rename = "useDomain")]
        use_domain: bool,
    },
    PlayersListRequest,
    Leave,
    Ping,
}

/// Inbound frames the client consumes from the signaling server. Unrecognized
/// types are preserved so forward-compatible servers do not break the client.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum RoomMessage {
    ServerChallenge {
        challenge: String,
        #[serde(rename = "protocolVersion", default)]
        protocol_version: u8,
        #[serde(rename = "lobbyEntryModes", default)]
        lobby_entry_modes: bool,
    },
    RegisterSuccess {
        #[serde(rename = "playerId", default)]
        player_id: String,
    },
    RegisterError {
        message: Option<String>,
    },
    VersionTooOld {
        message: Option<String>,
    },
    PlayersList {
        players: Vec<PlayerInfo>,
    },
    PlayerJoined {
        #[serde(rename = "playerId", default)]
        player_id: String,
        #[serde(rename = "playerName", default)]
        player_name: String,
    },
    PlayerLeft {
        #[serde(rename = "playerId", default)]
        player_id: String,
    },
    HostChanged {
        #[serde(rename = "playerId", default)]
        player_id: String,
    },
    ChatMessage {
        #[serde(default)]
        from: String,
        #[serde(rename = "playerId", default)]
        player_id: String,
        #[serde(rename = "playerName", default)]
        player_name: String,
        content: String,
        #[serde(default)]
        timestamp: Option<i64>,
    },
    Pong,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerInfo {
    #[serde(rename = "playerId", default)]
    pub player_id: String,
    #[serde(rename = "playerName", default)]
    pub player_name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_is_decoded_from_server_frame() {
        let frame = r#"{"type":"server-challenge","challenge":"abcd","protocolVersion":3,"lobbyEntryModes":true}"#;
        let parsed: RoomMessage = serde_json::from_str(frame).unwrap();
        assert_eq!(
            parsed,
            RoomMessage::ServerChallenge {
                challenge: "abcd".to_string(),
                protocol_version: 3,
                lobby_entry_modes: true,
            }
        );
    }

    #[test]
    fn register_v3_serializes_with_documented_field_names() {
        let frame = SignalingEnvelope::RegisterV3 {
            protocol_version: 3,
            identity_public_key: "der".to_string(),
            challenge_signature: "sig".to_string(),
            player_name: "Wisp".to_string(),
            virtual_ip: "10.114.0.2".to_string(),
            lobby_name: "Lobby".to_string(),
            lobby_password: String::new(),
            entry_mode: "create".to_string(),
            client_version: "0.0.1-beta1".to_string(),
            use_domain: false,
        };
        let value = serde_json::to_value(&frame).unwrap();
        assert_eq!(value["type"], "register-v3");
        assert_eq!(value["protocolVersion"], 3);
        assert_eq!(value["playerName"], "Wisp");
        assert_eq!(value["lobbyName"], "Lobby");
        assert_eq!(value["virtualIp"], "10.114.0.2");
        assert_eq!(value["identityPublicKey"], "der");
    }

    #[test]
    fn unknown_inbound_types_are_forward_compatible() {
        let frame = r#"{"type":"some-future-message","payload":1}"#;
        let parsed: RoomMessage = serde_json::from_str(frame).unwrap();
        assert_eq!(parsed, RoomMessage::Unknown);
    }

    #[test]
    fn chat_message_decodes() {
        let frame = r#"{"type":"chat-message","from":"peer","playerId":"p1","playerName":"Alice","content":"hi","timestamp":123}"#;
        let parsed: RoomMessage = serde_json::from_str(frame).unwrap();
        assert_eq!(
            parsed,
            RoomMessage::ChatMessage {
                from: "peer".to_string(),
                player_id: "p1".to_string(),
                player_name: "Alice".to_string(),
                content: "hi".to_string(),
                timestamp: Some(123),
            }
        );
    }
}
