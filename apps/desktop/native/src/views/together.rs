//! Interactive Listen Together session popover anchored beneath the TopBar icon.

use mizu::geometry::Rect;
use mizu::layout::{HitKind, HitTester, PointerCursor, TextMeasurer, WidgetId};
use mizu::scene::{BorderStroke, FontWeight, SceneBuilder, TextAlign, VerticalAlign};
use mizu::widgets::button::{draw_button, ButtonProps, ButtonVariant};
use mizu::widgets::text_input::draw_text_input;
use mizu::widgets::InteractionState;

use crate::ids::{self, ActionMap, UiAction};
use crate::state::MusicApp;

fn state_for(app: &MusicApp, id: WidgetId) -> InteractionState {
    InteractionState {
        hovered: app.hovered == Some(id),
        pressed: app.pressed == Some(id),
        ..InteractionState::default()
    }
}

pub fn draw_together_popover(
    app: &MusicApp,
    anchor: Rect,
    scene: &mut SceneBuilder,
    hits: &mut HitTester,
    measurer: &dyn TextMeasurer,
    actions: &mut ActionMap,
) {
    let tokens = app.tokens();
    let s = app.strings();
    let pop_w = 304.0;
    let pop_h = if app.together_code.is_some() { 146.0 } else { 196.0 };
    let pop = Rect::new((anchor.right() - pop_w).max(16.0), anchor.bottom() + 8.0, pop_w, pop_h);

    hits.register(ids::OVERLAY_CARD, pop, HitKind::Interactive, PointerCursor::Default);
    scene.rounded_rect(
        pop,
        tokens.shapes.corners_lg(),
        Some(tokens.surface_container_high.into()),
        Some(BorderStroke::new(tokens.outline_variant, 1.0)),
    );

    let px = pop.x + 16.0;
    let pw = pop.width - 32.0;
    scene.text(
        Rect::new(px, pop.y + 14.0, pw, 22.0),
        s.listen_together,
        tokens.text_style(14.0, FontWeight::Bold, tokens.on_surface),
        TextAlign::Start,
        VerticalAlign::Center,
        1,
        true,
    );

    if let Some(ref code) = app.together_code {
        scene.text(
            Rect::new(px, pop.y + 40.0, pw, 18.0),
            s.lt_active_room,
            tokens.text_style(12.0, FontWeight::Medium, tokens.primary),
            TextAlign::Start,
            VerticalAlign::Center,
            1,
            true,
        );
        let code_box = Rect::new(px, pop.y + 64.0, pw, 32.0);
        scene.rounded_rect(
            code_box,
            tokens.shapes.corners_md(),
            Some(tokens.surface_container.into()),
            Some(BorderStroke::new(tokens.outline_variant, 1.0)),
        );
        scene.text(
            code_box,
            format!("{}: {code}", s.lt_code_prefix),
            tokens.text_style(13.0, FontWeight::Bold, tokens.on_surface),
            TextAlign::Center,
            VerticalAlign::Center,
            1,
            true,
        );
        let leave = Rect::new(px, pop.y + 104.0, pw, 30.0);
        actions.bind(ids::LT_LEAVE_BTN, UiAction::LeaveTogetherSession);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::LT_LEAVE_BTN,
                rect: leave,
                variant: ButtonVariant::Tonal,
                icon: None,
                icon_size: 0.0,
                label: Some(s.lt_leave),
                badge_text: None,
                state: state_for(app, ids::LT_LEAVE_BTN),
                icon_color_override: None,
                collapsed: false,
            },
        );
    } else {
        scene.text(
            Rect::new(px, pop.y + 38.0, pw, 34.0),
            s.lt_desc,
            tokens.text_style(12.0, FontWeight::Regular, tokens.on_surface_variant),
            TextAlign::Start,
            VerticalAlign::Top,
            2,
            true,
        );
        let start = Rect::new(px, pop.y + 78.0, pw, 34.0);
        actions.bind(ids::LT_START_SESSION, UiAction::StartTogetherSession);
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps::filled_cta(
                ids::LT_START_SESSION,
                start,
                None,
                s.lt_start_session,
                state_for(app, ids::LT_START_SESSION),
            ),
        );
        let join_in = Rect::new(px, pop.y + 122.0, pw - 96.0, 34.0);
        let join_btn = Rect::new(join_in.right() + 8.0, pop.y + 122.0, 88.0, 34.0);
        actions.bind(ids::LT_JOIN_INPUT, UiAction::FocusTextInput(ids::LT_JOIN_INPUT));
        actions.bind(ids::LT_JOIN_BTN, UiAction::JoinTogetherSession);
        draw_text_input(
            scene,
            hits,
            measurer,
            &tokens,
            ids::LT_JOIN_INPUT,
            WidgetId(0),
            join_in,
            s.lt_join_placeholder,
            &app.together_join_input,
            app.hovered == Some(ids::LT_JOIN_INPUT),
            false,
        );
        draw_button(
            scene,
            hits,
            &tokens,
            ButtonProps {
                id: ids::LT_JOIN_BTN,
                rect: join_btn,
                variant: ButtonVariant::Tonal,
                icon: None,
                icon_size: 0.0,
                label: Some(s.lt_join_btn),
                badge_text: None,
                state: state_for(app, ids::LT_JOIN_BTN),
                icon_color_override: None,
                collapsed: false,
            },
        );
    }
}
