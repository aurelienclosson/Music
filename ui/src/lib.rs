//! `mizu` — Lightweight native cross-platform 2D UI engine.
//!
//! Architecture:
//! - [`geometry`] & [`color`]: Pure 2D DIP geometry, sRGB colors, linear gradients, WCAG contrast.
//! - [`scene`]: OS-agnostic Display List (`RoundedRect`, `Image` with bounded LRU cache, `Text`
//!   with ellipsis truncation, `Path`, `Clip`, `Opacity`, on-demand `AnimationClock`).
//! - [`layout`]: Flexbox & CSS Grid layout powered by `taffy 0.17`, scroll registries, clip-aware
//!   hit-testing, and pluggable text measurement.
//! - [`theme`]: Semantic design tokens with built-in Espresso Dark and Crema Light presets.
//! - [`widgets`]: Reusable buttons, vector icons, borderless cards, Hero spotlight, scrollable
//!   lists & track rows, typographic/segmented tabs, `PixelWave` scrubber, and UTF-8 text input.
//! - [`platform`]: `Backend` & `Application` traits, deterministic [`platform::headless`] backend
//!   for `cargo test`, and native Windows `Win32 + DWM + Direct2D 1.1 + DirectWrite` backend.

pub mod color;
pub mod geometry;
pub mod layout;
pub mod platform;
pub mod scene;
pub mod theme;
pub mod widgets;
