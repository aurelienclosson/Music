//! Encrypted offline storage primitives (`.seao` v2 AEAD containers, HTTP byte ranges,
//! SSRF-safe media URL allowlists) and headless encrypted vault manager.

mod download;
pub mod manager;
pub mod seao;
mod store;
