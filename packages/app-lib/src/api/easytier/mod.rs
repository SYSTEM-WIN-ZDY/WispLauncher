//! EasyTier virtual-LAN process management.
//!
//! Downloads and drives an external `easytier-core` binary so room members can
//! form a virtual network (10.126.126.x) across the internet, after which the
//! MCTier P2P transport can reach peers directly without the central server.
//! Follows the established Terracotta/RedStone external-binary pattern.

mod binary;
mod process;

pub use binary::{
    binary_path, download_binary, easytier_root, is_binary_installed,
    platform_key, validate_node,
};
pub use process::{
    EasyTierState, EasyTierStatus, get_state, start_network, stop_network,
};
