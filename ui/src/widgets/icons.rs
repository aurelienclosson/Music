//! Pure 2D vector icons on a normalized `24x24` grid, plus circular waveform emblem and playing bars.
//!
//! Emits OS-agnostic [`VectorPath`] draw commands so UI chrome never relies on missing symbol glyphs.

use std::f32::consts::{FRAC_PI_4, PI};

use crate::color::Color;
use crate::geometry::{Corners, Point, Rect};
use crate::scene::{BorderStroke, LineCap, LineJoin, PathBuilder, PathStroke, SceneBuilder};
use crate::theme::ThemeTokens;

/// Reusable vector icon catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Minimize,
    Maximize,
    Restore,
    Close,
    ChevronLeft,
    ChevronRight,
    Settings,
    Home,
    Explore,
    Library,
    HeartOutline,
    HeartFilled,
    Download,
    Check,
    SparkFlow,
    SidebarToggle,
    ListenTogether,
    MiniPlayer,
    Play,
    Pause,
    SkipPrev,
    SkipNext,
    Shuffle,
    Repeat,
    RepeatOne,
    VolumeHigh,
    VolumeMuted,
    Expand,
    Collapse,
    Lyrics,
    Queue,
    MoreVert,
    PlaylistAdd,
    PlaylistDone,
    PlayNext,
    Album,
    Pin,
    Edit,
    Trash,
    Refresh,
    SignOut,
    User,
    Plus,
    Camera,
    Sun,
    Moon,
}

struct Grid {
    ox: f32,
    oy: f32,
    s: f32,
}

impl Grid {
    fn in_rect(rect: Rect) -> Self {
        let side = rect.width.min(rect.height).max(1.0);
        Self {
            ox: rect.x + (rect.width - side) * 0.5,
            oy: rect.y + (rect.height - side) * 0.5,
            s: side / 24.0,
        }
    }

    #[inline]
    fn pt(&self, x: f32, y: f32) -> Point {
        Point::new(self.ox + x * self.s, self.oy + y * self.s)
    }

    #[inline]
    fn stroke(&self, color: Color, weight: f32) -> PathStroke {
        PathStroke {
            color,
            width: (weight * self.s).clamp(1.25, 2.8),
            cap: LineCap::Round,
            join: LineJoin::Round,
        }
    }

    fn stroke_poly(&self, scene: &mut SceneBuilder, pts: &[(f32, f32)], close: bool, st: PathStroke) {
        let mut b = PathBuilder::new();
        let mapped: Vec<Point> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        b.add_polyline(&mapped, close);
        scene.path(b.build(), None, Some(st));
    }

    fn fill_poly(&self, scene: &mut SceneBuilder, pts: &[(f32, f32)], color: Color) {
        let mut b = PathBuilder::new();
        let mapped: Vec<Point> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        b.add_polyline(&mapped, true);
        scene.path(b.build(), Some(color.into()), None);
    }

    fn line(&self, scene: &mut SceneBuilder, x1: f32, y1: f32, x2: f32, y2: f32, st: PathStroke) {
        let mut b = PathBuilder::new();
        b.move_to(self.pt(x1, y1)).line_to(self.pt(x2, y2));
        scene.path(b.build(), None, Some(st));
    }

    fn circle_stroke(&self, scene: &mut SceneBuilder, cx: f32, cy: f32, r: f32, st: PathStroke) {
        let mut b = PathBuilder::new();
        b.add_circle(self.pt(cx, cy), r * self.s);
        scene.path(b.build(), None, Some(st));
    }

    fn circle_fill(&self, scene: &mut SceneBuilder, cx: f32, cy: f32, r: f32, color: Color) {
        let mut b = PathBuilder::new();
        b.add_circle(self.pt(cx, cy), r * self.s);
        scene.path(b.build(), Some(color.into()), None);
    }

    fn arc(&self, scene: &mut SceneBuilder, c: (f32, f32), r: f32, a0: f32, a1: f32, st: PathStroke) {
        let mut b = PathBuilder::new();
        b.add_arc(self.pt(c.0, c.1), r * self.s, a0, a1, 20);
        scene.path(b.build(), None, Some(st));
    }

    fn rect_stroke(&self, scene: &mut SceneBuilder, x: f32, y: f32, w: f32, h: f32, st: PathStroke) {
        let mut b = PathBuilder::new();
        b.add_rect(Rect::new(
            self.ox + x * self.s,
            self.oy + y * self.s,
            w * self.s,
            h * self.s,
        ));
        scene.path(b.build(), None, Some(st));
    }

    fn heart_path(&self) -> crate::scene::VectorPath {
        // Wide, airy Apple/Lucide-proportioned heart (x: 2.0..22.0, y: 3.6..20.5).
        let mut b = PathBuilder::new();
        b.move_to(self.pt(12.0, 20.5))
            .cubic_to(self.pt(5.2, 16.0), self.pt(2.0, 12.2), self.pt(2.0, 8.4))
            .cubic_to(self.pt(2.0, 5.4), self.pt(4.4, 3.6), self.pt(7.2, 3.6))
            .cubic_to(self.pt(9.3, 3.6), self.pt(11.0, 4.8), self.pt(12.0, 6.5))
            .cubic_to(self.pt(13.0, 4.8), self.pt(14.7, 3.6), self.pt(16.8, 3.6))
            .cubic_to(self.pt(19.6, 3.6), self.pt(22.0, 5.4), self.pt(22.0, 8.4))
            .cubic_to(self.pt(22.0, 12.2), self.pt(18.8, 16.0), self.pt(12.0, 20.5))
            .close();
        b.build()
    }
}

/// Draws a crisp anti-aliased vector icon centered inside `rect`.
pub fn draw_icon(scene: &mut SceneBuilder, kind: IconKind, rect: Rect, color: Color) {
    let g = Grid::in_rect(rect);
    let st = g.stroke(color, 1.85);
    let st_thin = g.stroke(color, 1.65);

    match kind {
        IconKind::Minimize => g.line(scene, 5.0, 12.0, 19.0, 12.0, st),
        IconKind::Maximize => g.rect_stroke(scene, 5.0, 5.0, 14.0, 14.0, st_thin),
        IconKind::Restore => {
            g.rect_stroke(scene, 5.0, 8.5, 10.5, 10.5, st_thin);
            g.stroke_poly(
                scene,
                &[(8.5, 8.5), (8.5, 5.0), (19.0, 5.0), (19.0, 15.5), (15.5, 15.5)],
                false,
                st_thin,
            );
        }
        IconKind::Close => {
            g.line(scene, 6.0, 6.0, 18.0, 18.0, st);
            g.line(scene, 18.0, 6.0, 6.0, 18.0, st);
        }
        IconKind::ChevronLeft => {
            g.stroke_poly(scene, &[(15.0, 6.0), (9.0, 12.0), (15.0, 18.0)], false, st);
        }
        IconKind::ChevronRight => {
            g.stroke_poly(scene, &[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)], false, st);
        }
        IconKind::Settings => {
            g.circle_stroke(scene, 12.0, 12.0, 6.2, st_thin);
            g.circle_stroke(scene, 12.0, 12.0, 2.7, st_thin);
            let tooth = g.stroke(color, 2.1);
            for k in 0..8 {
                let a = (k as f32) * FRAC_PI_4;
                g.line(
                    scene,
                    12.0 + 6.4 * a.cos(),
                    12.0 + 6.4 * a.sin(),
                    12.0 + 9.6 * a.cos(),
                    12.0 + 9.6 * a.sin(),
                    tooth,
                );
            }
        }
        IconKind::Home => {
            g.stroke_poly(scene, &[(3.2, 10.6), (12.0, 3.6), (20.8, 10.6)], false, st);
            g.stroke_poly(
                scene,
                &[(5.2, 9.5), (5.2, 20.0), (18.8, 20.0), (18.8, 9.5)],
                false,
                st,
            );
            g.stroke_poly(
                scene,
                &[(9.6, 20.0), (9.6, 14.0), (14.4, 14.0), (14.4, 20.0)],
                false,
                st_thin,
            );
        }
        IconKind::Explore => {
            g.circle_stroke(scene, 12.0, 12.0, 9.0, st);
            g.stroke_poly(
                scene,
                &[(16.0, 8.0), (13.8, 13.8), (8.0, 16.0), (10.2, 10.2)],
                true,
                st_thin,
            );
        }
        IconKind::Library => {
            g.line(scene, 4.5, 5.0, 4.5, 19.0, st);
            g.line(scene, 9.5, 5.0, 9.5, 19.0, st);
            g.line(scene, 14.5, 5.0, 14.5, 19.0, st);
            g.line(scene, 18.0, 6.2, 20.8, 19.0, st);
        }
        IconKind::HeartOutline => scene.path(g.heart_path(), None, Some(st_thin)),
        IconKind::HeartFilled => scene.path(g.heart_path(), Some(color.into()), None),
        IconKind::Download => {
            g.line(scene, 12.0, 4.0, 12.0, 14.8, st);
            g.stroke_poly(scene, &[(7.5, 10.6), (12.0, 15.2), (16.5, 10.6)], false, st);
            g.stroke_poly(
                scene,
                &[(4.5, 16.5), (4.5, 19.5), (19.5, 19.5), (19.5, 16.5)],
                false,
                st,
            );
        }
        IconKind::Check => {
            g.stroke_poly(
                scene,
                &[(5.0, 12.5), (9.8, 17.5), (19.5, 6.8)],
                false,
                g.stroke(color, 2.2),
            );
        }
        IconKind::SparkFlow => {
            g.stroke_poly(
                scene,
                &[
                    (12.0, 3.0),
                    (14.2, 9.8),
                    (21.0, 12.0),
                    (14.2, 14.2),
                    (12.0, 21.0),
                    (9.8, 14.2),
                    (3.0, 12.0),
                    (9.8, 9.8),
                ],
                true,
                st_thin,
            );
            g.circle_fill(scene, 18.5, 5.5, 1.4, color);
        }
        IconKind::SidebarToggle => {
            g.rect_stroke(scene, 3.5, 4.5, 17.0, 15.0, st_thin);
            g.line(scene, 9.2, 4.5, 9.2, 19.5, st_thin);
        }
        IconKind::ListenTogether => {
            g.circle_fill(scene, 12.0, 12.0, 2.0, color);
            for r in [5.2_f32, 8.8] {
                g.arc(scene, (12.0, 12.0), r, -0.78, 0.78, st_thin);
                g.arc(scene, (12.0, 12.0), r, PI - 0.78, PI + 0.78, st_thin);
            }
        }
        IconKind::MiniPlayer => {
            g.rect_stroke(scene, 3.0, 4.5, 18.0, 15.0, st_thin);
            let pip = Rect::new(
                g.ox + 11.8 * g.s,
                g.oy + 11.5 * g.s,
                7.2 * g.s,
                5.8 * g.s,
            );
            scene.rounded_rect(pip, Corners::all(1.5), Some(color.into()), None);
        }
        IconKind::Play => {
            // Optically centered Material 3 play triangle.
            g.fill_poly(scene, &[(7.8, 4.8), (19.6, 12.0), (7.8, 19.2)], color);
        }
        IconKind::Pause => {
            let bar = g.stroke(color, 3.2);
            g.line(scene, 8.2, 5.8, 8.2, 18.2, bar);
            g.line(scene, 15.8, 5.8, 15.8, 18.2, bar);
        }
        IconKind::SkipPrev => {
            g.line(scene, 6.0, 5.8, 6.0, 18.2, g.stroke(color, 2.2));
            g.fill_poly(scene, &[(18.2, 5.8), (9.0, 12.0), (18.2, 18.2)], color);
        }
        IconKind::SkipNext => {
            g.fill_poly(scene, &[(5.8, 5.8), (15.0, 12.0), (5.8, 18.2)], color);
            g.line(scene, 18.0, 5.8, 18.0, 18.2, g.stroke(color, 2.2));
        }
        IconKind::Shuffle => {
            g.stroke_poly(scene, &[(3.5, 17.0), (8.5, 17.0), (15.5, 7.0), (20.2, 7.0)], false, st_thin);
            g.stroke_poly(scene, &[(17.4, 4.4), (20.4, 7.0), (17.4, 9.6)], false, st_thin);
            g.stroke_poly(scene, &[(3.5, 7.0), (8.5, 7.0), (15.5, 17.0), (20.2, 17.0)], false, st_thin);
            g.stroke_poly(scene, &[(17.4, 14.4), (20.4, 17.0), (17.4, 19.6)], false, st_thin);
        }
        IconKind::Repeat | IconKind::RepeatOne => {
            g.stroke_poly(scene, &[(4.5, 11.0), (4.5, 7.5), (19.5, 7.5)], false, st_thin);
            g.stroke_poly(scene, &[(16.8, 4.8), (19.8, 7.5), (16.8, 10.2)], false, st_thin);
            g.stroke_poly(scene, &[(19.5, 13.0), (19.5, 16.5), (4.5, 16.5)], false, st_thin);
            g.stroke_poly(scene, &[(7.2, 13.8), (4.2, 16.5), (7.2, 19.2)], false, st_thin);
            if matches!(kind, IconKind::RepeatOne) {
                g.stroke_poly(scene, &[(11.0, 10.5), (12.4, 9.3), (12.4, 14.7)], false, st_thin);
            }
        }
        IconKind::VolumeHigh => {
            g.stroke_poly(
                scene,
                &[(3.5, 9.5), (8.0, 9.5), (12.8, 5.5), (12.8, 18.5), (8.0, 14.5), (3.5, 14.5)],
                true,
                st_thin,
            );
            g.arc(scene, (13.2, 12.0), 3.6, -0.78, 0.78, st_thin);
            g.arc(scene, (13.2, 12.0), 6.8, -0.82, 0.82, st_thin);
        }
        IconKind::VolumeMuted => {
            g.stroke_poly(
                scene,
                &[(3.5, 9.5), (8.0, 9.5), (12.8, 5.5), (12.8, 18.5), (8.0, 14.5), (3.5, 14.5)],
                true,
                st_thin,
            );
            g.line(scene, 16.0, 9.2, 21.0, 14.8, st_thin);
            g.line(scene, 21.0, 9.2, 16.0, 14.8, st_thin);
        }
        IconKind::Expand => {
            g.stroke_poly(scene, &[(14.0, 5.0), (19.0, 5.0), (19.0, 10.0)], false, st);
            g.line(scene, 19.0, 5.0, 13.5, 10.5, st);
            g.stroke_poly(scene, &[(10.0, 19.0), (5.0, 19.0), (5.0, 14.0)], false, st);
            g.line(scene, 5.0, 19.0, 10.5, 13.5, st);
        }
        IconKind::Collapse => {
            g.stroke_poly(scene, &[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)], false, st);
        }
        IconKind::Lyrics => {
            // Iconic rounded quote speech bubble (Apple Music style — distinct from Queue lines).
            let mut b = PathBuilder::new();
            b.move_to(g.pt(7.0, 4.2))
                .line_to(g.pt(17.0, 4.2))
                .cubic_to(g.pt(19.6, 4.2), g.pt(20.8, 5.4), g.pt(20.8, 8.0))
                .line_to(g.pt(20.8, 13.8))
                .cubic_to(g.pt(20.8, 16.4), g.pt(19.6, 17.6), g.pt(17.0, 17.6))
                .line_to(g.pt(10.6, 17.6))
                .line_to(g.pt(6.2, 20.6))
                .line_to(g.pt(6.8, 17.6))
                .cubic_to(g.pt(4.4, 17.4), g.pt(3.2, 16.1), g.pt(3.2, 13.8))
                .line_to(g.pt(3.2, 8.0))
                .cubic_to(g.pt(3.2, 5.4), g.pt(4.4, 4.2), g.pt(7.0, 4.2))
                .close();
            scene.path(b.build(), None, Some(st_thin));
            // Crisp double-quote marks inside bubble.
            for qx in [9.4_f32, 14.4_f32] {
                g.circle_fill(scene, qx, 10.0, 1.35, color);
                g.stroke_poly(
                    scene,
                    &[(qx + 1.0, 10.4), (qx + 0.4, 12.6), (qx - 0.6, 13.4)],
                    false,
                    g.stroke(color, 1.5),
                );
            }
        }
        IconKind::Queue => {
            // Standard Play-next + upcoming queue stack (`▶—` over two full lines).
            g.fill_poly(scene, &[(3.8, 4.8), (9.2, 7.8), (3.8, 10.8)], color);
            g.line(scene, 11.8, 7.8, 20.2, 7.8, st);
            g.line(scene, 3.8, 14.0, 20.2, 14.0, st);
            g.line(scene, 3.8, 18.8, 20.2, 18.8, st);
        }
        IconKind::MoreVert => {
            for y in [5.5_f32, 12.0, 18.5] {
                g.circle_fill(scene, 12.0, y, 1.6, color);
            }
        }
        IconKind::PlaylistAdd => {
            g.line(scene, 3.5, 6.5, 15.5, 6.5, st_thin);
            g.line(scene, 3.5, 12.0, 15.5, 12.0, st_thin);
            g.line(scene, 3.5, 17.5, 11.0, 17.5, st_thin);
            g.line(scene, 17.8, 14.2, 17.8, 20.8, st);
            g.line(scene, 14.5, 17.5, 21.1, 17.5, st);
        }
        IconKind::PlaylistDone => {
            g.line(scene, 3.5, 6.5, 15.5, 6.5, st_thin);
            g.line(scene, 3.5, 12.0, 13.0, 12.0, st_thin);
            g.line(scene, 3.5, 17.5, 10.5, 17.5, st_thin);
            g.stroke_poly(scene, &[(14.0, 17.2), (16.8, 20.0), (21.2, 14.4)], false, st);
        }
        IconKind::PlayNext => {
            g.fill_poly(scene, &[(4.5, 6.5), (12.5, 11.5), (4.5, 16.5)], color);
            g.line(scene, 15.0, 7.0, 20.0, 7.0, st_thin);
            g.line(scene, 15.0, 12.0, 20.0, 12.0, st_thin);
            g.line(scene, 15.0, 17.0, 20.0, 17.0, st_thin);
        }
        IconKind::Album => {
            g.circle_stroke(scene, 12.0, 12.0, 8.8, st_thin);
            g.circle_stroke(scene, 12.0, 12.0, 2.8, st_thin);
        }
        IconKind::Pin => {
            g.line(scene, 12.0, 14.0, 12.0, 20.5, st);
            g.stroke_poly(
                scene,
                &[(8.0, 4.5), (16.0, 4.5), (15.0, 9.5), (17.5, 13.5), (6.5, 13.5), (9.0, 9.5)],
                true,
                st_thin,
            );
        }
        IconKind::Edit => {
            g.stroke_poly(
                scene,
                &[(4.5, 19.5), (5.5, 15.0), (15.5, 5.0), (19.0, 8.5), (9.0, 18.5)],
                true,
                st_thin,
            );
        }
        IconKind::Trash => {
            g.line(scene, 4.5, 6.5, 19.5, 6.5, st_thin);
            g.stroke_poly(scene, &[(9.0, 6.5), (9.0, 4.2), (15.0, 4.2), (15.0, 6.5)], false, st_thin);
            g.stroke_poly(scene, &[(6.5, 6.5), (7.5, 19.5), (16.5, 19.5), (17.5, 6.5)], false, st_thin);
            g.line(scene, 10.2, 10.0, 10.5, 16.5, st_thin);
            g.line(scene, 13.8, 10.0, 13.5, 16.5, st_thin);
        }
        IconKind::Refresh => {
            g.arc(scene, (12.0, 12.0), 7.5, 0.35, 2.0 * PI - 0.55, st_thin);
            g.stroke_poly(scene, &[(16.0, 4.8), (19.6, 7.6), (15.8, 9.8)], false, st_thin);
        }
        IconKind::SignOut => {
            g.stroke_poly(scene, &[(10.5, 4.5), (5.0, 4.5), (5.0, 19.5), (10.5, 19.5)], false, st_thin);
            g.line(scene, 10.0, 12.0, 19.5, 12.0, st_thin);
            g.stroke_poly(scene, &[(16.0, 8.2), (19.8, 12.0), (16.0, 15.8)], false, st_thin);
        }
        IconKind::User => {
            g.circle_stroke(scene, 12.0, 8.2, 3.7, st);
            g.arc(scene, (12.0, 21.0), 6.8, PI + 0.32, 2.0 * PI - 0.32, st);
        }
        IconKind::Plus => {
            g.line(scene, 12.0, 5.2, 12.0, 18.8, st);
            g.line(scene, 5.2, 12.0, 18.8, 12.0, st);
        }
        IconKind::Camera => {
            g.stroke_poly(
                scene,
                &[
                    (3.2, 8.0),
                    (7.2, 8.0),
                    (9.0, 5.2),
                    (15.0, 5.2),
                    (16.8, 8.0),
                    (20.8, 8.0),
                    (20.8, 19.0),
                    (3.2, 19.0),
                ],
                true,
                st_thin,
            );
            g.circle_stroke(scene, 12.0, 13.4, 3.4, st_thin);
        }
        IconKind::Sun => {
            g.circle_stroke(scene, 12.0, 12.0, 4.2, st_thin);
            for k in 0..8 {
                let a = (k as f32) * FRAC_PI_4;
                g.line(
                    scene,
                    12.0 + 6.6 * a.cos(),
                    12.0 + 6.6 * a.sin(),
                    12.0 + 9.2 * a.cos(),
                    12.0 + 9.2 * a.sin(),
                    st_thin,
                );
            }
        }
        IconKind::Moon => {
            // Closed crescent moon constructed from two smoothly joined cubic curves.
            let mut b = PathBuilder::new();
            b.move_to(g.pt(14.5, 4.2))
                .cubic_to(g.pt(8.6, 4.4), g.pt(4.5, 9.2), g.pt(5.2, 14.8))
                .cubic_to(g.pt(6.0, 19.6), g.pt(11.0, 21.8), g.pt(16.0, 19.8))
                .cubic_to(g.pt(17.7, 19.1), g.pt(19.0, 17.9), g.pt(19.8, 16.4))
                .cubic_to(g.pt(16.6, 17.1), g.pt(13.2, 15.7), g.pt(11.8, 12.6))
                .cubic_to(g.pt(10.5, 9.8), g.pt(11.7, 6.2), g.pt(14.5, 4.2))
                .close();
            scene.path(b.build(), None, Some(st_thin));
        }
    }
}

/// Draws the pictogram-only circular 5-bar waveform emblem (zero brand text).
pub fn draw_waveform_emblem(scene: &mut SceneBuilder, rect: Rect, tokens: &ThemeTokens) {
    let side = rect.width.min(rect.height);
    let box_rect = Rect::new(
        rect.x + (rect.width - side) * 0.5,
        rect.y + (rect.height - side) * 0.5,
        side,
        side,
    );
    scene.rounded_rect(
        box_rect,
        Corners::FULL,
        Some(tokens.surface_container_high.into()),
        Some(BorderStroke::new(tokens.outline_variant.with_alpha(0.72), 1.0)),
    );

    let inner = side * 0.62;
    let ratios = [0.34_f32, 0.64, 0.90, 0.64, 0.34];
    let bar_w = (inner * 0.13).max(2.0);
    let gap = (inner * 0.095).max(1.5);
    let total_w = bar_w * 5.0 + gap * 4.0;
    let start_x = box_rect.x + (side - total_w) * 0.5;
    let cy = box_rect.y + side * 0.5;

    for (i, &r) in ratios.iter().enumerate() {
        let h = (inner * r).max(bar_w);
        let x = start_x + i as f32 * (bar_w + gap);
        let color = if i == 2 {
            tokens.primary
        } else {
            tokens.on_surface
        };
        scene.rounded_rect(
            Rect::new(x, cy - h * 0.5, bar_w, h),
            Corners::FULL,
            Some(color.into()),
            None,
        );
    }
}

/// Draws a compact animated 3-bar audio activity indicator inside `rect`.
pub fn draw_playing_bars(
    scene: &mut SceneBuilder,
    rect: Rect,
    phase: f32,
    playing: bool,
    color: Color,
) {
    let side = rect.width.min(rect.height).max(8.0);
    let ox = rect.x + (rect.width - side) * 0.5;
    let oy = rect.y + (rect.height - side) * 0.5;
    let bar_w = (side * 0.20).clamp(2.0, 3.2);
    let gap = side * 0.14;
    let total_w = bar_w * 3.0 + gap * 2.0;
    let start_x = ox + (side - total_w) * 0.5;
    let bottom = oy + side * 0.88;
    let max_h = side * 0.72;

    let heights = if playing {
        [
            0.35 + 0.65 * ((phase * 2.1).sin() * 0.5 + 0.5),
            0.35 + 0.65 * ((phase * 2.7 + 1.7).sin() * 0.5 + 0.5),
            0.35 + 0.65 * ((phase * 1.8 + 3.4).sin() * 0.5 + 0.5),
        ]
    } else {
        [0.36, 0.58, 0.30]
    };

    for (idx, &frac) in heights.iter().enumerate() {
        let h = (max_h * frac).max(bar_w);
        let x = start_x + idx as f32 * (bar_w + gap);
        scene.rounded_rect(
            Rect::new(x, bottom - h, bar_w, h),
            Corners::FULL,
            Some(color.into()),
            None,
        );
    }
}
