//! MCTier-compatible room transport.
//!
//! This module implements the public MCTier signaling wire protocol (v3)
//! independently. No source code is copied from MCTier; only the documented
//! message types and the generic P-256 challenge-response scheme are used so
//! that Wisp rooms and MCTier lobbies can interoperate. See `COPYING.md` for
//! attribution.

mod identity;
mod ipv6;
mod manager;
mod media;
mod p2p;
mod protocol;
mod session;
mod strategy;

pub use strategy::{ConnectionStrategy, StrategyInput};

pub use media::{
    FileStatus, IncomingFile, MediaPeer, SignalFrame, drain_signals,
    incoming_files, media_peers, take_completed_file,
};

pub use identity::{IdentityProof, RoomIdentity};
pub use manager::RoomSnapshot;
pub use p2p::{Peer, PeerMessage, TransportKind, TransportSelection};
pub use protocol::{PlayerInfo, RoomMessage, SignalingEnvelope};
pub use session::{
    ChatEntry, ConnectionPhase, RoomConfig, RoomSession, RoomSessionState,
};

pub use manager::{
    accept_file, connect, disconnect, is_connected, request_players, send_chat,
    send_file, send_media_state, send_rtc_signal, snapshot,
};
