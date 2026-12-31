//! Flexbox/Grid layout engine (`taffy 0.17`), text measurement hook, scroll state management,
//! and clip-aware front-to-back hit-testing.

pub mod style;

pub use style::{AlignContent, AlignItems, Display, FlexDirection, FlexWrap, JustifyContent, LayoutStyle};

use std::collections::HashMap;

use taffy::prelude as tf;

use crate::geometry::{Point, Rect, Size};
use crate::scene::TextStyle;

/// Identifier for interactive widgets, scroll containers, and hit-test regions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WidgetId(pub u64);

impl WidgetId {
    /// Derives a deterministic stable ID from a string label using 64-bit FNV-1a.
    pub fn from_label(label: &str) -> Self {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in label.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Self(h)
    }

    /// Combines a namespace label and index into a collision-resistant [`WidgetId`].
    pub fn indexed(namespace: &str, index: usize) -> Self {
        let mut h = Self::from_label(namespace).0;
        h ^= index as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        Self(h)
    }
}

/// Mouse cursor shape requested by a hovered hit target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PointerCursor {
    #[default]
    Default,
    Pointer,
    Text,
    Grabbing,
    ResizeEW,
}

/// Platform-agnostic text measurement contract plugged directly into `taffy`.
pub trait TextMeasurer {
    /// Measures `text` styled with `style`, optionally constrained to `max_width` DIPs and
    /// `max_lines` wrapped lines.
    fn measure(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
        max_lines: u16,
    ) -> Size;
}

/// Deterministic proportional text measurer for headless tests and fallback contexts.
#[derive(Debug, Default, Clone, Copy)]
pub struct FallbackTextMeasurer;

impl FallbackTextMeasurer {
    fn char_advance(ch: char, size: f32) -> f32 {
        let cp = ch as u32;
        // East Asian wide / CJK / fullwidth / emoji approximations.
        let wide = (0x1100..=0x115F).contains(&cp)
            || (0x2E80..=0xA4CF).contains(&cp)
            || (0xAC00..=0xD7A3).contains(&cp)
            || (0xF900..=0xFAFF).contains(&cp)
            || (0xFE10..=0xFE6F).contains(&cp)
            || (0xFF00..=0xFF60).contains(&cp)
            || (0x1F300..=0x1FAFF).contains(&cp);
        if wide {
            size * 1.0
        } else if ch == ' ' {
            size * 0.28
        } else if matches!(ch, 'i' | 'l' | 'I' | '.' | ',' | ':' | ';' | '!' | '|' | '\'') {
            size * 0.30
        } else if matches!(ch, 'm' | 'M' | 'w' | 'W') {
            size * 0.80
        } else {
            size * 0.56
        }
    }
}

impl TextMeasurer for FallbackTextMeasurer {
    fn measure(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
        max_lines: u16,
    ) -> Size {
        let line_h = style.line_height.max(style.size * 1.2);
        if text.is_empty() {
            return Size::new(0.0, line_h);
        }
        let max_w = max_width.filter(|w| w.is_finite() && *w > 0.0);
        let limit_lines = max_lines.max(1) as usize;

        let mut lines = 1usize;
        let mut cur_w = 0.0f32;
        let mut peak_w = 0.0f32;

        for ch in text.chars() {
            if ch == '\n' {
                peak_w = peak_w.max(cur_w);
                cur_w = 0.0;
                if lines < limit_lines {
                    lines += 1;
                } else {
                    break;
                }
                continue;
            }
            let adv = Self::char_advance(ch, style.size) + style.letter_spacing;
            if let Some(mw) = max_w {
                if cur_w + adv > mw && cur_w > 0.0 && lines < limit_lines {
                    peak_w = peak_w.max(cur_w);
                    cur_w = adv;
                    lines += 1;
                    continue;
                }
            }
            cur_w += adv;
        }
        peak_w = peak_w.max(cur_w);
        let width = match max_w {
            Some(mw) => peak_w.min(mw),
            None => peak_w,
        };
        Size::new(width.ceil(), (lines as f32 * line_h).ceil())
    }
}

/// Optional intrinsic context attached to leaf nodes in [`LayoutTree`].
#[derive(Debug, Clone)]
pub enum NodeContext {
    None,
    Text {
        text: String,
        style: TextStyle,
        max_lines: u16,
    },
}

/// Wrapper around `taffy::TaffyTree<NodeContext>` computing Flexbox and CSS Grid layouts.
pub struct LayoutTree {
    tree: tf::TaffyTree<NodeContext>,
}

impl Default for LayoutTree {
    fn default() -> Self {
        Self::new()
    }
}

impl LayoutTree {
    pub fn new() -> Self {
        Self {
            tree: tf::TaffyTree::new(),
        }
    }

    pub fn clear(&mut self) {
        self.tree.clear();
    }

    pub fn new_leaf(&mut self, style: impl Into<tf::Style>) -> tf::NodeId {
        self.tree
            .new_leaf_with_context(style.into(), NodeContext::None)
            .expect("taffy leaf allocation")
    }

    pub fn new_text_leaf(
        &mut self,
        style: impl Into<tf::Style>,
        text: impl Into<String>,
        text_style: TextStyle,
        max_lines: u16,
    ) -> tf::NodeId {
        self.tree
            .new_leaf_with_context(
                style.into(),
                NodeContext::Text {
                    text: text.into(),
                    style: text_style,
                    max_lines: max_lines.max(1),
                },
            )
            .expect("taffy text leaf allocation")
    }

    pub fn new_with_children(
        &mut self,
        style: impl Into<tf::Style>,
        children: &[tf::NodeId],
    ) -> tf::NodeId {
        self.tree
            .new_with_children(style.into(), children)
            .expect("taffy container allocation")
    }

    /// Computes Flexbox/Grid layout for `root` inside `viewport` using `measurer` for text leaves.
    pub fn compute(&mut self, root: tf::NodeId, viewport: Size, measurer: &dyn TextMeasurer) {
        let available = tf::Size {
            width: tf::AvailableSpace::Definite(viewport.width.max(0.0)),
            height: tf::AvailableSpace::Definite(viewport.height.max(0.0)),
        };
        let _ = self.tree.compute_layout_with_measure(
            root,
            available,
            |inputs, _node_id, node_ctx, _style| {
                let known_dims = inputs.known_dimensions;
                if let (Some(w), Some(h)) = (known_dims.width, known_dims.height) {
                    return taffy::LayoutOutput::from_outer_size(tf::Size {
                        width: w,
                        height: h,
                    });
                }
                let size = match node_ctx {
                    Some(NodeContext::Text {
                        text,
                        style,
                        max_lines,
                    }) => {
                        let max_w = known_dims.width.or(match inputs.available_space.width {
                            tf::AvailableSpace::Definite(w) => Some(w),
                            _ => None,
                        });
                        let measured = measurer.measure(text, style, max_w, *max_lines);
                        tf::Size {
                            width: known_dims.width.unwrap_or(measured.width),
                            height: known_dims.height.unwrap_or(measured.height),
                        }
                    }
                    _ => tf::Size {
                        width: known_dims.width.unwrap_or(0.0),
                        height: known_dims.height.unwrap_or(0.0),
                    },
                };
                taffy::LayoutOutput::from_outer_size(size)
            },
        );
    }

    /// Returns the local layout box relative to the node's parent.
    pub fn local_rect(&self, node: tf::NodeId) -> Rect {
        let l = self.tree.layout(node).expect("valid taffy node");
        Rect::new(l.location.x, l.location.y, l.size.width, l.size.height)
    }

    /// Resolves absolute window-space rectangles for every node reachable from `root`.
    pub fn resolve_absolute_rects(&self, root: tf::NodeId, origin: Point) -> HashMap<tf::NodeId, Rect> {
        let mut out = HashMap::new();
        self.collect_rects(root, origin, &mut out);
        out
    }

    fn collect_rects(&self, node: tf::NodeId, parent_origin: Point, out: &mut HashMap<tf::NodeId, Rect>) {
        let local = self.local_rect(node);
        let abs = Rect::new(
            parent_origin.x + local.x,
            parent_origin.y + local.y,
            local.width,
            local.height,
        );
        out.insert(node, abs);
        if let Ok(children) = self.tree.children(node) {
            for child in children {
                self.collect_rects(child, abs.origin(), out);
            }
        }
    }
}

/// Axis-aligned scroll offset, smooth exponential target, and content/viewport bounds for one
/// scroll container.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollOffset {
    pub x: f32,
    pub y: f32,
    pub target_x: f32,
    pub target_y: f32,
    pub content_width: f32,
    pub content_height: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
}

const SCROLL_INERTIA_SPEED: f32 = 13.5;
const SCROLL_SNAP_EPSILON: f32 = 0.15;

impl ScrollOffset {
    #[inline]
    pub fn max_x(&self) -> f32 {
        (self.content_width - self.viewport_width).max(0.0)
    }

    #[inline]
    pub fn max_y(&self) -> f32 {
        (self.content_height - self.viewport_height).max(0.0)
    }

    #[inline]
    pub fn is_moving(&self) -> bool {
        (self.target_x - self.x).abs() > SCROLL_SNAP_EPSILON
            || (self.target_y - self.y).abs() > SCROLL_SNAP_EPSILON
    }

    pub fn update_bounds(&mut self, viewport: Size, content: Size) {
        self.viewport_width = viewport.width.max(0.0);
        self.viewport_height = viewport.height.max(0.0);
        self.content_width = content.width.max(0.0);
        self.content_height = content.height.max(0.0);
        self.clamp();
    }

    /// Immediately shifts scroll position and target (used for direct/programmatic jumps & tests).
    pub fn scroll_by(&mut self, dx: f32, dy: f32) -> bool {
        if !dx.is_finite() || !dy.is_finite() {
            return false;
        }
        let prev_x = self.x;
        let prev_y = self.y;
        self.x = (self.x + dx).clamp(0.0, self.max_x());
        self.y = (self.y + dy).clamp(0.0, self.max_y());
        self.target_x = self.x;
        self.target_y = self.y;
        (self.x - prev_x).abs() > 1e-3 || (self.y - prev_y).abs() > 1e-3
    }

    /// Nudges the exponential inertia target by `(dx, dy)` for buttery 60–120 Hz scrolling.
    pub fn scroll_by_smooth(&mut self, dx: f32, dy: f32) -> bool {
        if !dx.is_finite() || !dy.is_finite() {
            return false;
        }
        let prev_tx = self.target_x;
        let prev_ty = self.target_y;
        self.target_x = (self.target_x + dx).clamp(0.0, self.max_x());
        self.target_y = (self.target_y + dy).clamp(0.0, self.max_y());
        (self.target_x - prev_tx).abs() > 1e-3
            || (self.target_y - prev_ty).abs() > 1e-3
            || self.is_moving()
    }

    /// Sets an absolute smooth target offset (used by Sanctuary synced lyrics auto-scroll).
    pub fn scroll_to_smooth(&mut self, x: f32, y: f32) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        let next_tx = x.clamp(0.0, self.max_x());
        let next_ty = y.clamp(0.0, self.max_y());
        let changed = (next_tx - self.target_x).abs() > SCROLL_SNAP_EPSILON
            || (next_ty - self.target_y).abs() > SCROLL_SNAP_EPSILON;
        self.target_x = next_tx;
        self.target_y = next_ty;
        changed || self.is_moving()
    }

    /// Advances smooth scrolling with `dt`-independent exponential decay; snaps cleanly to target
    /// so CPU returns to exact `0%` once settled.
    pub fn step_inertia(&mut self, dt_secs: f32) -> bool {
        if !self.is_moving() {
            self.x = self.target_x;
            self.y = self.target_y;
            return false;
        }
        let dt = dt_secs.clamp(0.0, 0.05);
        let alpha = 1.0 - (-SCROLL_INERTIA_SPEED * dt).exp();
        self.x += (self.target_x - self.x) * alpha;
        self.y += (self.target_y - self.y) * alpha;
        if (self.target_x - self.x).abs() <= SCROLL_SNAP_EPSILON {
            self.x = self.target_x;
        }
        if (self.target_y - self.y).abs() <= SCROLL_SNAP_EPSILON {
            self.y = self.target_y;
        }
        self.clamp();
        self.is_moving()
    }

    pub fn clamp(&mut self) {
        if !self.x.is_finite() {
            self.x = 0.0;
        }
        if !self.y.is_finite() {
            self.y = 0.0;
        }
        if !self.target_x.is_finite() {
            self.target_x = self.x;
        }
        if !self.target_y.is_finite() {
            self.target_y = self.y;
        }
        let mx = self.max_x();
        let my = self.max_y();
        self.x = self.x.clamp(0.0, mx);
        self.y = self.y.clamp(0.0, my);
        self.target_x = self.target_x.clamp(0.0, mx);
        self.target_y = self.target_y.clamp(0.0, my);
    }
}

/// Persistent map of scroll containers keyed by [`WidgetId`].
#[derive(Debug, Default)]
pub struct ScrollRegistry {
    states: HashMap<WidgetId, ScrollOffset>,
}

impl ScrollRegistry {
    pub fn get(&self, id: WidgetId) -> ScrollOffset {
        self.states.get(&id).copied().unwrap_or_default()
    }

    pub fn set_bounds(&mut self, id: WidgetId, viewport: Size, content: Size) -> ScrollOffset {
        let entry = self.states.entry(id).or_default();
        entry.update_bounds(viewport, content);
        *entry
    }

    pub fn scroll_by(&mut self, id: WidgetId, dx: f32, dy: f32) -> bool {
        self.states
            .get_mut(&id)
            .is_some_and(|s| s.scroll_by(dx, dy))
    }

    pub fn scroll_by_smooth(&mut self, id: WidgetId, dx: f32, dy: f32) -> bool {
        self.states
            .get_mut(&id)
            .is_some_and(|s| s.scroll_by_smooth(dx, dy))
    }

    pub fn scroll_to_smooth(&mut self, id: WidgetId, x: f32, y: f32) -> bool {
        self.states
            .get_mut(&id)
            .is_some_and(|s| s.scroll_to_smooth(x, y))
    }

    /// Advances inertial scrolling on all active containers. Returns `(moved, still_active)`.
    pub fn step_inertia(&mut self, dt_secs: f32) -> (bool, bool) {
        let mut moved = false;
        let mut still_active = false;
        for state in self.states.values_mut() {
            if state.is_moving() {
                moved = true;
                if state.step_inertia(dt_secs) {
                    still_active = true;
                }
            }
        }
        (moved, still_active)
    }

    pub fn has_active_inertia(&self) -> bool {
        self.states.values().any(ScrollOffset::is_moving)
    }

    pub fn reset(&mut self, id: WidgetId) {
        if let Some(s) = self.states.get_mut(&id) {
            s.x = 0.0;
            s.y = 0.0;
            s.target_x = 0.0;
            s.target_y = 0.0;
        }
    }
}

/// Classification of an interactive hit-test target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    Interactive,
    ScrollVertical,
    ScrollHorizontal,
    WindowDrag,
}

/// One registered hit-test region in window DIP coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitRegion {
    pub id: WidgetId,
    pub rect: Rect,
    pub clip: Option<Rect>,
    pub kind: HitKind,
    pub cursor: PointerCursor,
}

impl HitRegion {
    #[inline]
    pub fn contains(&self, p: Point) -> bool {
        if !self.rect.contains(p) {
            return false;
        }
        match self.clip {
            Some(c) => c.contains(p),
            None => true,
        }
    }
}

/// Clip-aware front-to-back hit-testing registry rebuilt cleanly on each frame.
#[derive(Debug, Default)]
pub struct HitTester {
    regions: Vec<HitRegion>,
    clip_stack: Vec<Rect>,
}

impl HitTester {
    pub fn clear(&mut self) {
        self.regions.clear();
        self.clip_stack.clear();
    }

    pub fn push_clip(&mut self, rect: Rect) {
        let effective = match self.clip_stack.last().copied() {
            Some(prev) => prev.intersect(rect),
            None => rect,
        };
        self.clip_stack.push(effective);
    }

    pub fn pop_clip(&mut self) {
        self.clip_stack.pop();
    }

    pub fn register(&mut self, id: WidgetId, rect: Rect, kind: HitKind, cursor: PointerCursor) {
        if rect.is_empty() {
            return;
        }
        let clip = self.clip_stack.last().copied();
        if let Some(c) = clip {
            if !rect.intersects(c) {
                return;
            }
        }
        self.regions.push(HitRegion {
            id,
            rect,
            clip,
            kind,
            cursor,
        });
    }

    /// Returns the topmost interactive widget (or window drag region) under `point`.
    pub fn hit_test(&self, point: Point) -> Option<HitRegion> {
        self.regions
            .iter()
            .rev()
            .find(|r| {
                matches!(r.kind, HitKind::Interactive | HitKind::WindowDrag) && r.contains(point)
            })
            .copied()
    }

    /// Returns the topmost scrollable container matching `horizontal` under `point`.
    pub fn hit_test_scroll(&self, point: Point, horizontal: bool) -> Option<HitRegion> {
        let want = if horizontal {
            HitKind::ScrollHorizontal
        } else {
            HitKind::ScrollVertical
        };
        self.regions
            .iter()
            .rev()
            .find(|r| r.kind == want && r.contains(point))
            .copied()
    }

    /// Finds the registered window-space rectangle for `id`, if visible this frame.
    pub fn rect_of(&self, id: WidgetId) -> Option<Rect> {
        self.regions.iter().rev().find(|r| r.id == id).map(|r| r.rect)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.regions.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.regions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::geometry::Edges;
    use crate::scene::FontWeight;

    #[test]
    fn taffy_flexbox_and_grid_compute_expected_geometry_with_text_measure() {
        let mut tree = LayoutTree::new();
        let measurer = FallbackTextMeasurer;

        let sidebar = tree.new_leaf(LayoutStyle::column().width(244.0).fill_height());
        let left_col = tree.new_leaf(LayoutStyle::column().height(304.0));
        let right_col = tree.new_leaf(LayoutStyle::column().height(304.0));
        let split = tree.new_with_children(
            LayoutStyle::grid_weighted_columns(&[58.0, 42.0]).gap(24.0).fill_width(),
            &[left_col, right_col],
        );
        let heading = tree.new_text_leaf(
            LayoutStyle::default(),
            "Good evening, Alex",
            TextStyle::new("Google Sans", 28.0, FontWeight::Bold, Color::WHITE),
            1,
        );
        let main = tree.new_with_children(
            LayoutStyle::column()
                .flex_grow(1.0)
                .fill_height()
                .padding(Edges::all(24.0))
                .gap(16.0),
            &[heading, split],
        );
        let root = tree.new_with_children(
            LayoutStyle::row().size(1280.0, 800.0),
            &[sidebar, main],
        );

        tree.compute(root, Size::new(1280.0, 800.0), &measurer);
        let rects = tree.resolve_absolute_rects(root, Point::ZERO);

        assert_eq!(rects[&sidebar], Rect::new(0.0, 0.0, 244.0, 800.0));
        assert_eq!(rects[&main], Rect::new(244.0, 0.0, 1036.0, 800.0));
        assert!(rects[&heading].width > 120.0);
        assert!(rects[&heading].height >= 34.0);
        // 58% / 42% split inside (1036 - 48 - 24 = 964px)
        assert!((rects[&left_col].width - 964.0 * 0.58).abs() < 2.0);
        assert!((rects[&right_col].width - 964.0 * 0.42).abs() < 2.0);
    }

    #[test]
    fn hit_tester_respects_z_order_and_clip_rects() {
        let mut hits = HitTester::default();
        let bg = WidgetId::from_label("bg");
        let clipped_btn = WidgetId::from_label("clipped");

        hits.register(bg, Rect::new(0.0, 0.0, 400.0, 400.0), HitKind::Interactive, PointerCursor::Default);
        hits.push_clip(Rect::new(0.0, 0.0, 100.0, 100.0));
        hits.register(
            clipped_btn,
            Rect::new(50.0, 50.0, 120.0, 120.0),
            HitKind::Interactive,
            PointerCursor::Pointer,
        );
        hits.pop_clip();

        assert_eq!(hits.hit_test(Point::new(75.0, 75.0)).unwrap().id, clipped_btn);
        assert_eq!(hits.hit_test(Point::new(120.0, 120.0)).unwrap().id, bg);
    }

    #[test]
    fn scroll_registry_clamps_offsets_and_ignores_overflow() {
        let mut reg = ScrollRegistry::default();
        let id = WidgetId::from_label("main_scroll");
        reg.set_bounds(id, Size::new(800.0, 600.0), Size::new(800.0, 1400.0));
        assert!(reg.scroll_by(id, 0.0, 200.0));
        assert_eq!(reg.get(id).y, 200.0);
        assert!(reg.scroll_by(id, 0.0, 5000.0));
        assert_eq!(reg.get(id).y, 800.0);
        assert!(!reg.scroll_by(id, 0.0, 100.0));
        assert!(!reg.scroll_by(id, f32::NAN, f32::INFINITY));
        assert_eq!(reg.get(id).y, 800.0);
    }

    #[test]
    fn scroll_registry_inertial_glide_converges_and_settles_to_zero_cpu() {
        let mut reg = ScrollRegistry::default();
        let id = WidgetId::from_label("inertia_scroll");
        reg.set_bounds(id, Size::new(800.0, 600.0), Size::new(800.0, 1800.0));
        assert!(reg.scroll_by_smooth(id, 0.0, 300.0));
        assert!(reg.has_active_inertia());
        for _ in 0..80 {
            let (_, active) = reg.step_inertia(1.0 / 60.0);
            if !active {
                break;
            }
        }
        assert!(!reg.has_active_inertia());
        assert!((reg.get(id).y - 300.0).abs() < 0.01);
    }
}
