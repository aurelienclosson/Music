//! Shared lyrics column for the Expanded Player and the docked side panel (`src/ui/lyrics_view.rs`).
//!
//! Lyrics are centered (or left-aligned in the narrow dock), the active line is simply larger and
//! brighter (no highlight box), instrumental breaks show `• • •`, the scrollbar is invisible, and
//! the view follows the song automatically.

use iced::alignment::Horizontal;
use iced::widget::scrollable::{self, RelativeOffset};
use iced::widget::{button, column, scrollable as scroll_widget, text, Column, Space};
use iced::{Element, Length, Task};

use super::widgets::{GOOGLE_SANS_BOLD, GOOGLE_SANS_SEMIBOLD};
use crate::state::{AppState, Message};
use crate::theme::{rgb_to_iced, Rgb};

/// Text shown for instrumental breaks.
pub const INSTRUMENTAL_MARK: &str = "\u{2022} \u{2022} \u{2022}";

/// Visual parameters of a lyrics column.
#[derive(Debug, Clone, Copy)]
pub struct LyricsLook {
    pub active_ink: Rgb,
    pub idle_ink: Rgb,
    pub active_size: f32,
    pub idle_size: f32,
    pub centered: bool,
    /// Blank space above and below the lines so the active line can sit near the middle.
    pub edge_space: f32,
}

/// Stable widget id shared by every lyrics list (only one is visible at a time).
pub fn lyrics_scroll_id() -> scrollable::Id {
    scrollable::Id::new("seaow_lyrics_follow")
}

/// Vertical scrolling with a fully invisible scrollbar.
pub fn invisible_vertical_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(0)
            .scroller_width(0)
            .margin(0),
    )
}

/// Returns `true` when a lyric line carries no singable words.
pub fn is_instrumental_line(raw: &str) -> bool {
    raw.chars()
        .all(|c| c.is_whitespace() || matches!(c as u32, 0x266A | 0x266B) || matches!(c, '\u{2026}' | '.' | '*'))
}

/// Renders the lyrics of the current track (or a friendly placeholder).
pub fn lyrics_view<'a>(state: &'a AppState, look: LyricsLook) -> Element<'a, Message> {
    let tr = state.tr();
    let align = if look.centered {
        Horizontal::Center
    } else {
        Horizontal::Left
    };
    let placeholder = |msg: &'a str| -> Element<'a, Message> {
        text(msg)
            .size(look.idle_size)
            .font(GOOGLE_SANS_SEMIBOLD)
            .width(Length::Fill)
            .align_x(align)
            .color(rgb_to_iced(look.idle_ink, 1.0))
            .into()
    };

    let Some(track) = state.player.current_track() else {
        return placeholder(tr.lyrics_empty_prompt);
    };
    if track.lyrics.lines.is_empty() {
        return placeholder(if track.lyrics_loaded {
            tr.lyrics_none
        } else {
            tr.lyrics_loading
        });
    }

    let synced = track.lyrics.synced;
    let active_idx = if synced {
        state.player.active_lyric_index()
    } else {
        None
    };

    let mut lines = Column::new()
        .spacing(4)
        .width(Length::Fill)
        .push(Space::with_height(look.edge_space));
    for (idx, line) in track.lyrics.lines.iter().enumerate() {
        let active = active_idx == Some(idx);
        let label = if is_instrumental_line(&line.text) {
            INSTRUMENTAL_MARK.to_owned()
        } else {
            line.text.clone()
        };
        let (ink, alpha) = if active || !synced {
            (look.active_ink, 1.0)
        } else {
            (look.idle_ink, 0.78)
        };
        let fg = rgb_to_iced(ink, alpha);
        let mut btn = button(
            text(label)
                .size(if active { look.active_size } else { look.idle_size })
                .font(if active { GOOGLE_SANS_BOLD } else { GOOGLE_SANS_SEMIBOLD })
                .width(Length::Fill)
                .align_x(align)
                .color(fg),
        )
        .width(Length::Fill)
        .padding([8, 6])
        .style(move |_, _| button::Style {
            background: None,
            text_color: fg,
            ..button::Style::default()
        });
        if let Some(ms) = line.start_ms.filter(|_| synced) {
            btn = btn.on_press(Message::SeekTo((ms as f64) / 1000.0));
        }
        lines = lines.push(btn);
    }
    lines = lines.push(Space::with_height(look.edge_space));

    scroll_widget(column![lines].width(Length::Fill))
        .id(lyrics_scroll_id())
        .direction(invisible_vertical_scrollbar())
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

/// Keeps the active lyric line in view; returns a scroll task only when the line changes.
pub fn follow_active_line(state: &mut AppState) -> Task<Message> {
    let Some(track) = state.player.current_track() else {
        state.player.lyrics_follow = None;
        return Task::none();
    };
    if !track.lyrics.synced || track.lyrics.lines.len() < 2 {
        return Task::none();
    }
    let total = track.lyrics.lines.len();
    let track_id = track.id.clone();
    let Some(idx) = state.player.active_lyric_index() else {
        return Task::none();
    };
    let target = Some((track_id, idx));
    if state.player.lyrics_follow == target {
        return Task::none();
    }
    state.player.lyrics_follow = target;
    let y = (idx as f32 / (total - 1) as f32).clamp(0.0, 1.0);
    scrollable::snap_to(lyrics_scroll_id(), RelativeOffset { x: 0.0, y })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instrumental_lines_are_detected_and_rendered_as_dots() {
        assert!(is_instrumental_line(""));
        let n1 = char::from_u32(0x266A).unwrap();
        let n2 = char::from_u32(0x266B).unwrap();
        assert!(is_instrumental_line(&format!("  {n1}  ")));
        assert!(is_instrumental_line(&format!("{n1}{n2}")));
        assert!(is_instrumental_line("..."));
        assert!(!is_instrumental_line("Break free"));
        assert_eq!(INSTRUMENTAL_MARK, "\u{2022} \u{2022} \u{2022}");
    }
}
