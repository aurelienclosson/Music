//! Frame-rate-independent UI transition animations, sidebar playlist drag-and-drop state, and
//! playlist cover editor state for `SeaowDesktop`.

use mizu::scene::animation::SmoothFloat;
use mizu::scene::ImageId;

/// Cohesive 120 Hz+ ProMotion-style transitions across Sanctuary, routes, modals, and popovers.
///
/// Every [`SmoothFloat`] settles cleanly to its exact target so idle CPU returns to `0.0%`.
#[derive(Debug, Clone)]
pub struct UiTransitions {
    /// Fullscreen Sanctuary open (`1.0`) / closed (`0.0`) progress.
    pub sanctuary: SmoothFloat,
    /// Stage route / mood / tab fade-and-glide (`0.0 -> 1.0`).
    pub route: SmoothFloat,
    /// Modal / overlay scrim fade + card rise (`0.0 -> 1.0`).
    pub overlay: SmoothFloat,
    /// Settings right-pane section switch transition (`0.0 -> 1.0`).
    pub settings_tab: SmoothFloat,
    /// Listen Together popover fade + drop (`0.0 -> 1.0`).
    pub together: SmoothFloat,
    sanctuary_was_visible: bool,
}

impl Default for UiTransitions {
    fn default() -> Self {
        Self::new()
    }
}

impl UiTransitions {
    pub fn new() -> Self {
        Self {
            sanctuary: SmoothFloat::new(0.0, 14.0),
            route: SmoothFloat::new(1.0, 15.0),
            overlay: SmoothFloat::new(1.0, 18.0),
            settings_tab: SmoothFloat::new(1.0, 16.0),
            together: SmoothFloat::new(0.0, 18.0),
            sanctuary_was_visible: false,
        }
    }

    pub fn open_sanctuary(&mut self) {
        self.sanctuary.set_target(1.0);
        self.sanctuary_was_visible = true;
    }

    pub fn close_sanctuary(&mut self) {
        self.sanctuary.set_target(0.0);
    }

    pub fn snap_sanctuary_closed(&mut self) {
        self.sanctuary.snap(0.0);
        self.sanctuary_was_visible = false;
    }

    pub fn trigger_route(&mut self) {
        self.route.snap(0.0);
        self.route.set_target(1.0);
    }

    pub fn trigger_overlay(&mut self) {
        self.overlay.snap(0.0);
        self.overlay.set_target(1.0);
    }

    pub fn trigger_settings_tab(&mut self) {
        self.settings_tab.snap(0.0);
        self.settings_tab.set_target(1.0);
    }

    pub fn set_together_open(&mut self, open: bool) {
        if open {
            self.together.snap(0.0);
            self.together.set_target(1.0);
        } else {
            self.together.snap(0.0);
        }
    }

    /// Returns `true` while Sanctuary is either open or animating out.
    #[inline]
    pub fn sanctuary_visible(&self) -> bool {
        self.sanctuary.value() > 0.005 || self.sanctuary.target() > 0.5
    }

    /// Returns `true` when any UI transition still needs frames.
    #[inline]
    pub fn is_moving(&self) -> bool {
        self.sanctuary.is_moving()
            || self.route.is_moving()
            || self.overlay.is_moving()
            || self.settings_tab.is_moving()
            || self.together.is_moving()
    }

    /// Advances all active UI transitions. Returns `(any_moved, sanctuary_just_closed)`.
    pub fn step(&mut self, dt_secs: f32) -> (bool, bool) {
        let m1 = self.sanctuary.step(dt_secs);
        let m2 = self.route.step(dt_secs);
        let m3 = self.overlay.step(dt_secs);
        let m4 = self.settings_tab.step(dt_secs);
        let m5 = self.together.step(dt_secs);
        let moved = m1 || m2 || m3 || m4 || m5;

        let now_visible = self.sanctuary_visible();
        let just_closed = self.sanctuary_was_visible && !now_visible;
        if just_closed {
            self.sanctuary.snap(0.0);
            self.sanctuary_was_visible = false;
        } else if now_visible {
            self.sanctuary_was_visible = true;
        }
        (moved, just_closed)
    }
}

/// Active sidebar playlist hold-and-drag reordering gesture with iPhone SpringBoard elevation.
#[derive(Debug, Clone)]
pub struct PlaylistDragState {
    pub from_index: usize,
    pub id: String,
    pub kind: String,
    pub start_y: f32,
    pub current_y: f32,
    pub grab_offset_y: f32,
    pub active: bool,
    pub target_slot: usize,
    pub dest_index: usize,
    pub lift: SmoothFloat,
    pub dest_smooth: SmoothFloat,
}

impl PlaylistDragState {
    pub fn new(
        from_index: usize,
        id: String,
        kind: String,
        start_y: f32,
        grab_offset_y: f32,
    ) -> Self {
        Self {
            from_index,
            id,
            kind,
            start_y,
            current_y: start_y,
            grab_offset_y,
            active: false,
            target_slot: from_index,
            dest_index: from_index,
            lift: SmoothFloat::new(0.0, 24.0),
            dest_smooth: SmoothFloat::new(from_index as f32, 22.0),
        }
    }

    /// Updates pointer Y and computes both the visual destination index (`0..total`) and
    /// `reorder_playlist` insertion slot (`0..=total`).
    pub fn update(&mut self, y: f32, list_top: f32, scroll_y: f32, stride: f32, total: usize) -> bool {
        let prev_active = self.active;
        let prev_dest = self.dest_index;
        let prev_y = self.current_y;
        self.current_y = y;
        if !self.active && (y - self.start_y).abs() >= 5.0 {
            self.active = true;
            self.lift.set_target(1.0);
        }
        if self.active && total > 0 && stride > 0.0 {
            let card_center_y = y - self.grab_offset_y + 22.0;
            let rel = (card_center_y - list_top + scroll_y).max(0.0);
            let next_dest = ((rel / stride).floor() as usize).min(total.saturating_sub(1));
            self.dest_index = next_dest;
            self.target_slot = if next_dest >= self.from_index {
                next_dest + 1
            } else {
                next_dest
            };
            self.dest_smooth.set_target(next_dest as f32);
        }
        self.active != prev_active || self.dest_index != prev_dest || (y - prev_y).abs() > 0.25
    }

    /// Steps spring lift and sibling displacement animations at native VSync refresh rate.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let m1 = self.lift.step(dt_secs);
        let m2 = self.dest_smooth.step(dt_secs);
        m1 || m2
    }
}

/// Pending playlist cover modification inside the "Edit Playlist" modal.
#[derive(Debug, Clone, Default)]
pub enum ModalCoverEdit {
    #[default]
    Unchanged,
    Replace {
        data_uri: String,
        preview_id: ImageId,
    },
    Remove,
}
