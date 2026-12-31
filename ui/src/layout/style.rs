//! Ergonomic Flexbox and CSS Grid layout style builder backed by `taffy 0.17`.

use taffy::prelude as tf;

use crate::geometry::Edges;

/// Re-exported Taffy alignment and display enums for clean consumer ergonomics.
pub use taffy::{AlignContent, AlignItems, Display, FlexDirection, FlexWrap, JustifyContent};

/// Convenience builder around [`taffy::Style`] for Flexbox and CSS Grid nodes.
#[derive(Debug, Clone, Default)]
pub struct LayoutStyle {
    pub inner: tf::Style,
}

impl LayoutStyle {
    pub fn column() -> Self {
        Self {
            inner: tf::Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Column,
                ..tf::Style::default()
            },
        }
    }

    pub fn row() -> Self {
        Self {
            inner: tf::Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                ..tf::Style::default()
            },
        }
    }

    /// Creates a CSS Grid container with `columns` equal fractional tracks (`1fr` each).
    pub fn grid_equal_columns(columns: usize) -> Self {
        let count = columns.max(1);
        let tracks = vec![tf::fr(1.0); count];
        Self {
            inner: tf::Style {
                display: Display::Grid,
                grid_template_columns: tracks,
                ..tf::Style::default()
            },
        }
    }

    /// Creates a CSS Grid container with explicit fractional column weights (e.g. `&[58.0, 42.0]`).
    pub fn grid_weighted_columns(weights: &[f32]) -> Self {
        let tracks = weights
            .iter()
            .map(|&w| tf::fr(w.max(0.01)))
            .collect::<Vec<_>>();
        Self {
            inner: tf::Style {
                display: Display::Grid,
                grid_template_columns: tracks,
                ..tf::Style::default()
            },
        }
    }

    pub fn grid_fixed_and_flex_columns(tracks: Vec<tf::GridTemplateComponent<String>>) -> Self {
        Self {
            inner: tf::Style {
                display: Display::Grid,
                grid_template_columns: tracks,
                ..tf::Style::default()
            },
        }
    }

    pub fn width(mut self, px: f32) -> Self {
        self.inner.size.width = tf::length(px);
        self
    }

    pub fn height(mut self, px: f32) -> Self {
        self.inner.size.height = tf::length(px);
        self
    }

    pub fn size(mut self, w: f32, h: f32) -> Self {
        self.inner.size = tf::Size {
            width: tf::length(w),
            height: tf::length(h),
        };
        self
    }

    pub fn fill_width(mut self) -> Self {
        self.inner.size.width = tf::percent(1.0);
        self
    }

    pub fn fill_height(mut self) -> Self {
        self.inner.size.height = tf::percent(1.0);
        self
    }

    pub fn fill(mut self) -> Self {
        self.inner.size = tf::Size {
            width: tf::percent(1.0),
            height: tf::percent(1.0),
        };
        self
    }

    pub fn min_width(mut self, px: f32) -> Self {
        self.inner.min_size.width = tf::length(px);
        self
    }

    pub fn min_height(mut self, px: f32) -> Self {
        self.inner.min_size.height = tf::length(px);
        self
    }

    pub fn max_width(mut self, px: f32) -> Self {
        self.inner.max_size.width = tf::length(px);
        self
    }

    pub fn max_height(mut self, px: f32) -> Self {
        self.inner.max_size.height = tf::length(px);
        self
    }

    pub fn flex_grow(mut self, grow: f32) -> Self {
        self.inner.flex_grow = grow;
        self
    }

    pub fn flex_shrink(mut self, shrink: f32) -> Self {
        self.inner.flex_shrink = shrink;
        self
    }

    pub fn wrap(mut self) -> Self {
        self.inner.flex_wrap = FlexWrap::Wrap;
        self
    }

    pub fn gap(mut self, px: f32) -> Self {
        self.inner.gap = tf::Size {
            width: tf::length(px),
            height: tf::length(px),
        };
        self
    }

    pub fn gap_xy(mut self, col_gap: f32, row_gap: f32) -> Self {
        self.inner.gap = tf::Size {
            width: tf::length(col_gap),
            height: tf::length(row_gap),
        };
        self
    }

    pub fn padding(mut self, edges: Edges) -> Self {
        self.inner.padding = tf::Rect {
            left: tf::length(edges.left),
            right: tf::length(edges.right),
            top: tf::length(edges.top),
            bottom: tf::length(edges.bottom),
        };
        self
    }

    pub fn margin(mut self, edges: Edges) -> Self {
        self.inner.margin = tf::Rect {
            left: tf::length(edges.left),
            right: tf::length(edges.right),
            top: tf::length(edges.top),
            bottom: tf::length(edges.bottom),
        };
        self
    }

    pub fn align_items(mut self, align: AlignItems) -> Self {
        self.inner.align_items = align;
        self
    }

    pub fn justify_content(mut self, justify: JustifyContent) -> Self {
        self.inner.justify_content = justify;
        self
    }

    pub fn into_taffy(self) -> tf::Style {
        self.inner
    }
}

impl From<LayoutStyle> for tf::Style {
    fn from(s: LayoutStyle) -> Self {
        s.inner
    }
}
