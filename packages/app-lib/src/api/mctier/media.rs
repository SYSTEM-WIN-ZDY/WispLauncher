//! WebRTC signaling relay and chunked file-transfer state for rooms.
//!
//! The browser owns the actual `RTCPeerConnection`; this module relays its
//! opaque SDP/ICE payloads between peers and tracks file-transfer progress.

use std::collections::HashMap;
use std::sync::Arc;

use serde::Serialize;
use tokio::sync::Mutex;

use super::p2p::{P2pTransport, PeerMessage};

/// A signaling frame pending delivery to the frontend.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct SignalFrame {
    pub from: String,
    pub kind: String,
    pub session: String,
    pub payload: String,
}

/// State of one participant's media.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MediaPeer {
    pub player_id: String,
    pub voice: bool,
    pub screen: bool,
}

/// Progress of a file being received.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct IncomingFile {
    pub id: String,
    pub from: String,
    pub name: String,
    pub size: u64,
    pub chunks: u32,
    pub received: u32,
    /// hex SHA-256 of the complete file.
    pub hash: String,
    pub status: FileStatus,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Offered,
    Receiving,
    Complete,
    Failed,
}

#[derive(Default)]
struct MediaState {
    signals: Vec<SignalFrame>,
    media_peers: HashMap<String, MediaPeer>,
    incoming: HashMap<String, IncomingFile>,
    /// chunk index -> base64 data, keyed by transfer id
    chunks: HashMap<String, HashMap<u32, String>>,
}

static STATE: std::sync::LazyLock<Arc<Mutex<MediaState>>> =
    std::sync::LazyLock::new(|| Arc::new(Mutex::new(MediaState::default())));

/// Pure helper: compute the number of chunks for a file given a chunk size.
pub fn chunk_count(size: u64, chunk_size: u64) -> u32 {
    if size == 0 {
        return 0;
    }
    size.div_ceil(chunk_size) as u32
}

/// Pure helper: hex-encode a SHA-256 digest.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Handles an inbound peer message, updating shared media state.
pub async fn on_peer_message(message: PeerMessage) {
    let mut state = STATE.lock().await;
    match message {
        PeerMessage::RtcSignal {
            player_id,
            kind,
            session,
            payload,
            ..
        } => {
            state.signals.push(SignalFrame {
                from: player_id,
                kind,
                session,
                payload,
            });
            // Bound the queue so a lost frontend poll cannot grow it forever.
            if state.signals.len() > 512 {
                state.signals.remove(0);
            }
        }
        PeerMessage::MediaState {
            player_id,
            kind,
            enabled,
            ..
        } => {
            let entry = state
                .media_peers
                .entry(player_id.clone())
                .or_insert_with(|| MediaPeer {
                    player_id,
                    voice: false,
                    screen: false,
                });
            match kind.as_str() {
                "voice" => entry.voice = enabled,
                "screen" => entry.screen = enabled,
                _ => {}
            }
        }
        PeerMessage::FileOffer {
            player_id,
            id,
            name,
            size,
            chunks,
            hash,
        } => {
            state.incoming.insert(
                id.clone(),
                IncomingFile {
                    id: id.clone(),
                    from: player_id,
                    name,
                    size,
                    chunks,
                    received: 0,
                    hash,
                    status: FileStatus::Offered,
                },
            );
            state.chunks.entry(id).or_default();
        }
        PeerMessage::FileChunk {
            id, index, data, ..
        } => {
            let bucket = state.chunks.entry(id.clone()).or_default();
            bucket.entry(index).or_insert(data);
            let count = bucket.len() as u32;
            if let Some(transfer) = state.incoming.get_mut(&id)
                && transfer.status != FileStatus::Complete
            {
                transfer.status = FileStatus::Receiving;
                transfer.received = count;
            }
        }
        PeerMessage::FileEnd { id, .. } => {
            if let Some(transfer) = state.incoming.get_mut(&id) {
                transfer.received = transfer.chunks;
                transfer.status = FileStatus::Complete;
            }
        }
        PeerMessage::FileAccept { .. } => {
            // Acceptance is consumed by the sender side (frontend), no state.
        }
        _ => {}
    }
}

/// Drains pending signaling frames to the frontend.
pub async fn drain_signals() -> Vec<SignalFrame> {
    let mut state = STATE.lock().await;
    std::mem::take(&mut state.signals)
}

/// Snapshot of media participant states.
pub async fn media_peers() -> Vec<MediaPeer> {
    STATE.lock().await.media_peers.values().cloned().collect()
}

/// Snapshot of incoming file transfers.
pub async fn incoming_files() -> Vec<IncomingFile> {
    STATE.lock().await.incoming.values().cloned().collect()
}

/// Reassembles a completed transfer and verifies its hash. Returns the raw
/// bytes on success. Pure over the assembled chunk map (passed as base64).
pub fn assemble_and_verify(
    chunks: &HashMap<u32, String>,
    chunks_expected: u32,
    expected_hash: &str,
) -> eyre::Result<Vec<u8>> {
    use base64::Engine;
    let mut bytes = Vec::new();
    for index in 0..chunks_expected {
        let encoded = chunks
            .get(&index)
            .ok_or_else(|| eyre::eyre!("missing file chunk {index}"))?;
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|_| eyre::eyre!("invalid base64 in chunk {index}"))?;
        bytes.extend_from_slice(&decoded);
    }
    let actual = sha256_hex(&bytes);
    if actual != expected_hash {
        eyre::bail!("file hash mismatch");
    }
    Ok(bytes)
}

/// Takes a completed transfer's bytes out of state (verifying on the way).
pub async fn take_completed_file(id: &str) -> eyre::Result<Vec<u8>> {
    let state = STATE.lock().await;
    let transfer = state
        .incoming
        .get(id)
        .ok_or_else(|| eyre::eyre!("transfer not found"))?;
    let chunks = state
        .chunks
        .get(id)
        .ok_or_else(|| eyre::eyre!("transfer chunks not found"))?;
    assemble_and_verify(chunks, transfer.chunks, &transfer.hash)
}

pub async fn clear() {
    let mut state = STATE.lock().await;
    state.signals.clear();
    state.media_peers.clear();
    state.incoming.clear();
    state.chunks.clear();
}

/// Sends an RTC signal to a peer (or all peers if `to` is empty).
pub async fn send_signal(
    transport: &P2pTransport,
    to: &str,
    kind: &str,
    session: &str,
    payload: &str,
) -> eyre::Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let message = PeerMessage::RtcSignal {
        player_id: String::new(),
        kind: kind.to_string(),
        session: session.to_string(),
        payload: payload.to_string(),
        timestamp: now,
    };
    if to.is_empty() {
        transport.broadcast(&message).await?;
    } else {
        transport.send_to_peer(to, &message).await?;
    }
    Ok(())
}

/// Broadcasts a media-state change.
pub async fn send_media_state(
    transport: &P2pTransport,
    kind: &str,
    enabled: bool,
) -> eyre::Result<()> {
    transport
        .broadcast(&PeerMessage::MediaState {
            player_id: String::new(),
            player_name: String::new(),
            kind: kind.to_string(),
            enabled,
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    #[test]
    fn chunk_count_rounds_up() {
        assert_eq!(chunk_count(0, 100), 0);
        assert_eq!(chunk_count(1, 100), 1);
        assert_eq!(chunk_count(100, 100), 1);
        assert_eq!(chunk_count(101, 100), 2);
    }

    #[test]
    fn assembles_and_verifies_file() {
        let data = b"hello world";
        let hash = sha256_hex(data);
        let mut chunks = HashMap::new();
        chunks.insert(
            0,
            base64::engine::general_purpose::STANDARD.encode(b"hello "),
        );
        chunks.insert(
            1,
            base64::engine::general_purpose::STANDARD.encode(b"world"),
        );
        let out = assemble_and_verify(&chunks, 2, &hash).unwrap();
        assert_eq!(out, data);
    }

    #[test]
    fn rejects_hash_mismatch() {
        let mut chunks = HashMap::new();
        chunks.insert(
            0,
            base64::engine::general_purpose::STANDARD.encode(b"hello "),
        );
        chunks.insert(
            1,
            base64::engine::general_purpose::STANDARD.encode(b"world"),
        );
        assert!(assemble_and_verify(&chunks, 2, &"00".repeat(32)).is_err());
    }

    #[test]
    fn rejects_missing_chunk() {
        let mut chunks = HashMap::new();
        chunks.insert(
            0,
            base64::engine::general_purpose::STANDARD.encode(b"only"),
        );
        assert!(
            assemble_and_verify(&chunks, 2, &sha256_hex(b"anything")).is_err()
        );
    }
}
