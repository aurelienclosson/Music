//! Encrypted offline storage and background download manager (`.seao` v2 containers).
//!
//! Downloaded audio streams and cover artwork are stored exclusively inside the application's
//! private internal data directory (`<local_data>/Seaow/Music/offline`) as opaque `.seao` v2
//! binary containers encrypted with 64 KiB chunked ChaCha20-Poly1305 AEAD and HKDF-SHA256
//! per-file keys bound to the installation CSPRNG master key and signed-in account identity.
//!
//! - Zero plaintext `.mp3`, `.ogg`, `.m4a`, or `.webm` files ever touch the filesystem.
//! - Containers carry an authenticated 80-byte header with a per-file 32-byte CSPRNG salt and a
//!   16-byte Poly1305 header tag verifying magic, salt, length, chunk size, and MIME type.
//! - Signing out (`auth_logout`) or switching Google accounts atomically purges all offline
//!   containers, covers, lyrics, queue jobs, and metadata.
//!
//! Module layout:
//! - `model`: persisted index schema, IPC view DTOs, and orphan ownership rules.
//! - `queue`: download queue state machine, generation/revision guards, and unplayable cooldowns.
//! - `store`: `OfflineStore` lifecycle, `.seao` source lookup, snapshot views, and atomic purge.
//! - `sync`: collection sync candidate selection, reconciliation, and atomic enqueue preparation.
//! - `download`: worker loop, HTTP `206` range resume, streaming `.seao` v2 sealing, cover/lyrics cache.
//! - `commands`: main-window-gated Tauri IPC commands.

pub use seaowcore::offline::seao::*;

mod commands;
mod download;
mod model;
mod queue;
mod store;
mod sync;

#[cfg(test)]
mod tests_ownership;
#[cfg(test)]
mod tests_sync;

pub use commands::*;
pub use model::{
    OfflineCollectionRecord, OfflineCollectionView, OfflineStateView, OfflineSyncResult,
    OfflineTrackRecord, OfflineTrackView,
};
pub use store::OfflineStore;
