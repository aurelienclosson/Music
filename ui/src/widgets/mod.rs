//! Reusable OS-agnostic UI widgets built atop `mizu`'s Display List, HitTester, and ThemeTokens.

pub mod button;
pub mod card;
pub mod icons;
pub mod list;
pub mod scrubber;
pub mod tabs;
pub mod text_input;

/// Interactive visual state shared across buttons, rows, cards, and inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InteractionState {
    pub hovered: bool,
    pub pressed: bool,
    pub active: bool,
    pub disabled: bool,
}
