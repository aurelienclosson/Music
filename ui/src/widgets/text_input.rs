//! Clean single-line text input widget (UTF-8 safe editing, caret, clear button, clipboard paste).

use crate::geometry::{Corners, Rect};
use crate::layout::{HitKind, HitTester, PointerCursor, TextMeasurer, WidgetId};
use crate::platform::{Key, Modifiers};
use crate::scene::{BorderStroke, FontWeight, SceneBuilder, TextAlign, VerticalAlign};
use crate::theme::ThemeTokens;
use crate::widgets::button::{draw_button, ButtonProps};
use crate::widgets::icons::IconKind;
use crate::widgets::InteractionState;

/// Outcome of handling a keyboard or text event in [`TextInputState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputAction {
    None,
    Changed,
    Submitted,
    Cleared,
}

/// Editable single-line UTF-8 text field state.
#[derive(Debug, Clone, Default)]
pub struct TextInputState {
    pub value: String,
    pub cursor_byte: usize,
    pub focused: bool,
    pub selected_all: bool,
    pub max_chars: usize,
}

impl TextInputState {
    pub fn new(max_chars: usize) -> Self {
        Self {
            value: String::new(),
            cursor_byte: 0,
            focused: false,
            selected_all: false,
            max_chars: max_chars.max(1),
        }
    }

    pub fn set_value(&mut self, text: impl Into<String>) {
        self.value = text.into().chars().take(self.max_chars).collect();
        self.cursor_byte = self.value.len();
        self.selected_all = false;
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor_byte = 0;
        self.selected_all = false;
    }

    pub fn insert_text(&mut self, raw: &str) -> TextInputAction {
        let filtered: String = raw
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        if filtered.is_empty() {
            return TextInputAction::None;
        }
        if self.selected_all {
            self.value.clear();
            self.cursor_byte = 0;
            self.selected_all = false;
        }
        let current_chars = self.value.chars().count();
        let remaining = self.max_chars.saturating_sub(current_chars);
        if remaining == 0 {
            return TextInputAction::None;
        }
        let clipped: String = filtered.chars().take(remaining).collect();
        let idx = self.clamped_cursor();
        self.value.insert_str(idx, &clipped);
        self.cursor_byte = idx + clipped.len();
        TextInputAction::Changed
    }

    pub fn handle_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        clipboard: Option<&str>,
    ) -> TextInputAction {
        if !self.focused {
            return TextInputAction::None;
        }
        let pure_ctrl = modifiers.ctrl && !modifiers.alt;
        match key {
            Key::Enter => {
                self.selected_all = false;
                TextInputAction::Submitted
            }
            Key::Escape => {
                self.selected_all = false;
                if !self.value.is_empty() {
                    self.clear();
                    TextInputAction::Cleared
                } else {
                    self.focused = false;
                    TextInputAction::Changed
                }
            }
            Key::Backspace => {
                if self.selected_all && !self.value.is_empty() {
                    self.clear();
                    return TextInputAction::Changed;
                }
                self.selected_all = false;
                let idx = self.clamped_cursor();
                if idx == 0 {
                    return TextInputAction::None;
                }
                if let Some((prev_idx, _)) = self.value[..idx].char_indices().next_back() {
                    self.value.replace_range(prev_idx..idx, "");
                    self.cursor_byte = prev_idx;
                    return TextInputAction::Changed;
                }
                TextInputAction::None
            }
            Key::Delete => {
                if self.selected_all && !self.value.is_empty() {
                    self.clear();
                    return TextInputAction::Changed;
                }
                self.selected_all = false;
                let idx = self.clamped_cursor();
                if idx >= self.value.len() {
                    return TextInputAction::None;
                }
                if let Some(ch) = self.value[idx..].chars().next() {
                    self.value.replace_range(idx..idx + ch.len_utf8(), "");
                    return TextInputAction::Changed;
                }
                TextInputAction::None
            }
            Key::Left => {
                let was_sel = std::mem::take(&mut self.selected_all);
                let idx = self.clamped_cursor();
                if let Some((prev, _)) = self.value[..idx].char_indices().next_back() {
                    self.cursor_byte = prev;
                    return TextInputAction::Changed;
                }
                if was_sel { TextInputAction::Changed } else { TextInputAction::None }
            }
            Key::Right => {
                let was_sel = std::mem::take(&mut self.selected_all);
                let idx = self.clamped_cursor();
                if let Some(ch) = self.value[idx..].chars().next() {
                    self.cursor_byte = idx + ch.len_utf8();
                    return TextInputAction::Changed;
                }
                if was_sel { TextInputAction::Changed } else { TextInputAction::None }
            }
            Key::Home => {
                let was_sel = std::mem::take(&mut self.selected_all);
                if self.cursor_byte != 0 || was_sel {
                    self.cursor_byte = 0;
                    TextInputAction::Changed
                } else {
                    TextInputAction::None
                }
            }
            Key::End => {
                let was_sel = std::mem::take(&mut self.selected_all);
                if self.cursor_byte != self.value.len() || was_sel {
                    self.cursor_byte = self.value.len();
                    TextInputAction::Changed
                } else {
                    TextInputAction::None
                }
            }
            Key::Char('v' | 'V') if pure_ctrl => {
                if let Some(text) = clipboard {
                    self.insert_text(text)
                } else {
                    TextInputAction::None
                }
            }
            Key::Char('a' | 'A') if pure_ctrl => {
                self.cursor_byte = self.value.len();
                self.selected_all = !self.value.is_empty();
                TextInputAction::Changed
            }
            _ => TextInputAction::None,
        }
    }

    fn clamped_cursor(&self) -> usize {
        let mut idx = self.cursor_byte.min(self.value.len());
        while idx > 0 && !self.value.is_char_boundary(idx) {
            idx -= 1;
        }
        idx
    }
}

/// Renders a clean pill text input (no leading magnifying glass, optional clear `×` button).
#[allow(clippy::too_many_arguments)]
pub fn draw_text_input(
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    measurer: &dyn TextMeasurer,
    tokens: &ThemeTokens,
    id: WidgetId,
    clear_id: WidgetId,
    rect: Rect,
    placeholder: &str,
    state: &TextInputState,
    hovered: bool,
    clear_hovered: bool,
) {
    if rect.is_empty() {
        return;
    }
    hits.register(id, rect, HitKind::Interactive, PointerCursor::Text);

    let border = if state.focused {
        Some(BorderStroke::new(tokens.primary.with_alpha(0.90), 1.5))
    } else if hovered {
        Some(BorderStroke::new(tokens.outline.with_alpha(0.72), 1.0))
    } else {
        Some(BorderStroke::new(tokens.search_border, 1.0))
    };

    scene.rounded_rect(rect, Corners::FULL, Some(tokens.search_bg.into()), border);

    let pad_x = 16.0;
    let has_text = !state.value.is_empty();
    let show_clear = has_text && clear_id != WidgetId(0);
    let clear_reserve = if show_clear { 30.0 } else { 0.0 };
    let text_rect = Rect::new(
        rect.x + pad_x,
        rect.y,
        (rect.width - pad_x * 2.0 - clear_reserve).max(12.0),
        rect.height,
    );

    let style = tokens.text_style(
        13.5,
        FontWeight::Medium,
        if has_text {
            tokens.on_surface
        } else {
            tokens.on_surface_variant.with_alpha(0.78)
        },
    );

    scene.with_clip(text_rect, Corners::ZERO, |scene| {
        let shown = if has_text {
            state.value.as_str()
        } else {
            placeholder
        };
        let caret_offset = if state.focused && has_text {
            let prefix = &state.value[..state.clamped_cursor()];
            measurer.measure(prefix, &style, None, 1).width
        } else {
            0.0
        };
        let scroll_x = if state.focused && has_text {
            (caret_offset - (text_rect.width - 8.0)).max(0.0)
        } else {
            0.0
        };

        if state.focused && state.selected_all && has_text {
            let total_w = measurer.measure(&state.value, &style, None, 1).width;
            let sel_w = (total_w - scroll_x).clamp(0.0, text_rect.width);
            let sel_rect = Rect::new(text_rect.x, text_rect.center().y - 10.0, sel_w, 20.0);
            scene.rounded_rect(
                sel_rect,
                Corners::all(4.0),
                Some(tokens.primary.with_alpha(0.28).into()),
                None,
            );
        }

        let draw_rect = if scroll_x > 0.0 {
            Rect::new(
                text_rect.x - scroll_x,
                text_rect.y,
                text_rect.width + scroll_x + 32.0,
                text_rect.height,
            )
        } else {
            text_rect
        };
        scene.text(
            draw_rect,
            shown,
            style.clone(),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            !state.focused,
        );

        if state.focused {
            let caret_x = (text_rect.x + caret_offset - scroll_x).clamp(text_rect.x, text_rect.right() - 1.5);
            let caret_h = 16.0;
            let caret = Rect::new(caret_x, text_rect.center().y - caret_h * 0.5, 1.5, caret_h);
            scene.rounded_rect(caret, Corners::all(1.0), Some(tokens.primary.into()), None);
        }
    });

    if show_clear {
        let clear_rect = Rect::new(rect.right() - 32.0, rect.center().y - 12.0, 24.0, 24.0);
        draw_button(
            scene,
            hits,
            tokens,
            ButtonProps {
                id: clear_id,
                rect: clear_rect,
                variant: crate::widgets::button::ButtonVariant::IconCircle,
                icon: Some(IconKind::Close),
                icon_size: 13.0,
                label: None,
                badge_text: None,
                state: InteractionState {
                    hovered: clear_hovered,
                    ..InteractionState::default()
                },
                icon_color_override: None,
                collapsed: false,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_input_handles_utf8_japanese_insertion_and_backspace_safely() {
        let mut input = TextInputState::new(64);
        input.focused = true;
        assert_eq!(input.insert_text("夜に駆ける"), TextInputAction::Changed);
        assert_eq!(input.value, "夜に駆ける");
        assert_eq!(
            input.handle_key(Key::Backspace, Modifiers::default(), None),
            TextInputAction::Changed
        );
        assert_eq!(input.value, "夜に駆け");
        assert_eq!(
            input.handle_key(Key::Enter, Modifiers::default(), None),
            TextInputAction::Submitted
        );
        assert_eq!(
            input.handle_key(Key::Escape, Modifiers::default(), None),
            TextInputAction::Cleared
        );
        assert!(input.value.is_empty());

        // Ctrl+A selects all so next input replaces it; AltGr (ctrl+alt) does NOT trigger Ctrl+A.
        input.insert_text("Daft Punk");
        let altgr = Modifiers { ctrl: true, shift: false, alt: true };
        assert_eq!(input.handle_key(Key::Char('a'), altgr, None), TextInputAction::None);
        assert!(!input.selected_all);

        let ctrl = Modifiers { ctrl: true, shift: false, alt: false };
        assert_eq!(input.handle_key(Key::Char('a'), ctrl, None), TextInputAction::Changed);
        assert!(input.selected_all);
        input.insert_text("YOASOBI");
        assert_eq!(input.value, "YOASOBI");
        assert!(!input.selected_all);
    }
}
