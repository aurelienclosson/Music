//! Android interface-update trust and storage primitives.
//!
//! Authenticated complete releases, a private activation journal and a native
//! boot watchdog. Android runtime behavior still requires device validation.

pub mod manifest;
#[cfg(any(target_os = "android", test))]
mod provider;
#[cfg(any(target_os = "android", test))]
pub(crate) mod runtime;
#[cfg(any(target_os = "android", test))]
pub mod store;

// Include Tauri's hidden command macros as well as functions, so generate_handler
// can register commands through this public module path.
#[cfg(any(target_os = "android", test))]
pub use runtime::*;
