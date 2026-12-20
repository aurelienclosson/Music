//! Pure-Rust GPU vector Canvas icons (`src/ui/icons.rs`) matching Lucide / Penpot geometry.
//!
//! Eliminates all missing Unicode symbol glyphs ("tofu bars") from bundled `Google Sans` static
//! TTF fonts by drawing every UI icon on a normalized `24x24` grid with anti-aliased rounded
//! strokes. Enforces a strict unit-test invariant parsing `google_sans_regular.ttf` `cmap`
//! (formats 4 and 12) to guarantee zero missing Unicode literals or `\u{...}` escapes exist
//! anywhere in `src/ui/`.

use std::f32::consts::{FRAC_PI_4, PI};

use iced::mouse;
use iced::widget::canvas::{Canvas, Frame, Geometry, LineCap, LineJoin, Path, Program, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Size, Theme};

use crate::state::Message;
use crate::theme::{rgb_to_iced, Rgb};

/// Complete vector icon catalog for Desktop Native chrome, transport, navigation, and modals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Minimize, Maximize, Restore, Close,
    ChevronLeft, ChevronRight,
    Settings, Home, Explore, Library,
    HeartOutline, HeartFilled, Download, Check,
    SparkFlow, Devices, SidebarToggle, ListenTogether, MiniPlayer,
    Play, Pause, SkipPrev, SkipNext, Shuffle, Repeat, RepeatOne,
    VolumeHigh, VolumeMuted, Expand, Collapse, Lyrics, Queue,
    MoreVert, PlaylistAdd, PlaylistDone, Search, User,
    Refresh, Plus, Podcasts, Album, PlayNext, Pin,
}

#[derive(Debug, Clone, Copy)]
struct IconCanvas {
    kind: Icon,
    color: Color,
}

/// Renders a crisp anti-aliased vector icon of `size x size` logical pixels in `color`.
pub fn icon<'a>(kind: Icon, size: f32, color: Color) -> Element<'a, Message> {
    Canvas::new(IconCanvas { kind, color })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

/// Renders a crisp anti-aliased vector icon using an opaque design-token `Rgb` triplet.
pub fn icon_rgb<'a>(kind: Icon, size: f32, rgb: Rgb) -> Element<'a, Message> {
    icon(kind, size, rgb_to_iced(rgb, 1.0))
}

#[derive(Debug, Clone, Copy)]
struct PlayingBarsCanvas {
    phase: f32,
    playing: bool,
    color: Color,
}

impl Program<Message> for PlayingBarsCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let side = bounds.width.min(bounds.height);
        let ox = (bounds.width - side) * 0.5;
        let oy = (bounds.height - side) * 0.5;
        let bar_w = (side * 0.20).clamp(2.0, 3.4);
        let gap = side * 0.14;
        let total_w = bar_w * 3.0 + gap * 2.0;
        let start_x = ox + (side - total_w) * 0.5 + bar_w * 0.5;
        let bottom = oy + side * 0.86;
        let max_h = side * 0.70;
        let stroke = Stroke::default()
            .with_width(bar_w)
            .with_color(self.color)
            .with_line_cap(LineCap::Round);

        let heights = if self.playing {
            [
                0.35 + 0.65 * ((self.phase * 1.9).sin() * 0.5 + 0.5),
                0.35 + 0.65 * ((self.phase * 2.4 + 1.7).sin() * 0.5 + 0.5),
                0.35 + 0.65 * ((self.phase * 1.6 + 3.4).sin() * 0.5 + 0.5),
            ]
        } else {
            [0.34, 0.56, 0.28]
        };

        for (idx, frac) in heights.iter().enumerate() {
            let x = start_x + idx as f32 * (bar_w + gap);
            let h = (max_h * frac).max(bar_w);
            let line = Path::line(Point::new(x, bottom), Point::new(x, bottom - h));
            frame.stroke(&line, stroke);
        }
        vec![frame.into_geometry()]
    }
}

/// Animated 3-bar playing indicator rendered for the currently playing track row.
pub fn playing_bars_icon<'a>(phase: f32, playing: bool, size: f32, rgb: Rgb) -> Element<'a, Message> {
    Canvas::new(PlayingBarsCanvas {
        phase,
        playing,
        color: rgb_to_iced(rgb, 1.0),
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}

struct Grid {
    ox: f32,
    oy: f32,
    s: f32,
}

impl Grid {
    fn from_bounds(bounds: Rectangle) -> Self {
        let side = bounds.width.min(bounds.height);
        Self {
            ox: (bounds.width - side) * 0.5,
            oy: (bounds.height - side) * 0.5,
            s: side / 24.0,
        }
    }

    fn pt(&self, x: f32, y: f32) -> Point {
        Point::new(self.ox + x * self.s, self.oy + y * self.s)
    }

    fn stroke(&self, color: Color, weight: f32) -> Stroke<'static> {
        Stroke::default()
            .with_width((weight * self.s).clamp(1.35, 2.6))
            .with_color(color)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round)
    }

    fn poly(&self, frame: &mut Frame, pts: &[(f32, f32)], close: bool, st: Stroke<'static>) {
        if pts.is_empty() {
            return;
        }
        let path = Path::new(|b| {
            b.move_to(self.pt(pts[0].0, pts[0].1));
            for &(x, y) in &pts[1..] {
                b.line_to(self.pt(x, y));
            }
            if close {
                b.close();
            }
        });
        frame.stroke(&path, st);
    }

    fn fill_poly(&self, frame: &mut Frame, pts: &[(f32, f32)], color: Color) {
        if pts.is_empty() {
            return;
        }
        let path = Path::new(|b| {
            b.move_to(self.pt(pts[0].0, pts[0].1));
            for &(x, y) in &pts[1..] {
                b.line_to(self.pt(x, y));
            }
            b.close();
        });
        frame.fill(&path, color);
    }

    fn line(&self, frame: &mut Frame, x1: f32, y1: f32, x2: f32, y2: f32, st: Stroke<'static>) {
        frame.stroke(&Path::line(self.pt(x1, y1), self.pt(x2, y2)), st);
    }

    fn arc(&self, frame: &mut Frame, center: (f32, f32), r: f32, angles: (f32, f32), st: Stroke<'static>) {
        let steps = 28usize;
        let path = Path::new(|b| {
            for i in 0..=steps {
                let a = angles.0 + (angles.1 - angles.0) * (i as f32) / (steps as f32);
                let p = self.pt(center.0 + r * a.cos(), center.1 + r * a.sin());
                if i == 0 { b.move_to(p); } else { b.line_to(p); }
            }
        });
        frame.stroke(&path, st);
    }

    fn rect(&self, frame: &mut Frame, x: f32, y: f32, w: f32, h: f32, st: Stroke<'static>) {
        frame.stroke(&Path::rectangle(self.pt(x, y), Size::new(w * self.s, h * self.s)), st);
    }

    fn heart_path(&self) -> Path {
        Path::new(|b| {
            b.move_to(self.pt(12.0, 20.4));
            b.bezier_curve_to(self.pt(4.0, 15.2), self.pt(2.6, 8.8), self.pt(6.2, 5.4));
            b.bezier_curve_to(self.pt(8.8, 3.0), self.pt(11.1, 4.8), self.pt(12.0, 6.9));
            b.bezier_curve_to(self.pt(12.9, 4.8), self.pt(15.2, 3.0), self.pt(17.8, 5.4));
            b.bezier_curve_to(self.pt(21.4, 8.8), self.pt(20.0, 15.2), self.pt(12.0, 20.4));
            b.close();
        })
    }
}

impl Program<Message> for IconCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let g = Grid::from_bounds(bounds);
        let c = self.color;
        let st = g.stroke(c, 1.85);
        let st_thin = g.stroke(c, 1.65);

        match self.kind {
            Icon::Minimize => g.line(&mut frame, 5.0, 12.0, 19.0, 12.0, st),
            Icon::Maximize => g.rect(&mut frame, 5.0, 5.0, 14.0, 14.0, st_thin),
            Icon::Restore => {
                g.rect(&mut frame, 5.0, 8.5, 10.5, 10.5, st_thin);
                g.poly(&mut frame, &[(8.5, 8.5), (8.5, 5.0), (19.0, 5.0), (19.0, 15.5), (15.5, 15.5)], false, st_thin);
            }
            Icon::Close => {
                g.line(&mut frame, 6.0, 6.0, 18.0, 18.0, st);
                g.line(&mut frame, 18.0, 6.0, 6.0, 18.0, st);
            }
            Icon::ChevronLeft => g.poly(&mut frame, &[(15.0, 6.0), (9.0, 12.0), (15.0, 18.0)], false, st),
            Icon::ChevronRight => g.poly(&mut frame, &[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)], false, st),
            Icon::Settings => {
                frame.stroke(&Path::circle(g.pt(12.0, 12.0), 6.2 * g.s), st_thin);
                frame.stroke(&Path::circle(g.pt(12.0, 12.0), 2.7 * g.s), st_thin);
                let tooth = g.stroke(c, 2.2);
                for k in 0..8 {
                    let a = (k as f32) * FRAC_PI_4;
                    g.line(&mut frame, 12.0 + 6.4 * a.cos(), 12.0 + 6.4 * a.sin(), 12.0 + 9.6 * a.cos(), 12.0 + 9.6 * a.sin(), tooth);
                }
            }
            Icon::Home => {
                g.poly(&mut frame, &[(3.2, 10.6), (12.0, 3.6), (20.8, 10.6)], false, st);
                g.poly(&mut frame, &[(5.2, 9.5), (5.2, 20.0), (18.8, 20.0), (18.8, 9.5)], false, st);
                g.poly(&mut frame, &[(9.6, 20.0), (9.6, 14.0), (14.4, 14.0), (14.4, 20.0)], false, st_thin);
            }
            Icon::Explore => {
                frame.stroke(&Path::circle(g.pt(12.0, 12.0), 9.0 * g.s), st);
                g.poly(&mut frame, &[(16.0, 8.0), (13.8, 13.8), (8.0, 16.0), (10.2, 10.2)], true, st_thin);
            }
            Icon::Library => {
                g.line(&mut frame, 4.5, 5.0, 4.5, 19.0, st);
                g.line(&mut frame, 9.5, 5.0, 9.5, 19.0, st);
                g.line(&mut frame, 14.5, 5.0, 14.5, 19.0, st);
                g.line(&mut frame, 18.0, 6.2, 20.8, 19.0, st);
            }
            Icon::HeartOutline => frame.stroke(&g.heart_path(), st),
            Icon::HeartFilled => frame.fill(&g.heart_path(), c),
            Icon::Download => {
                g.line(&mut frame, 12.0, 4.0, 12.0, 14.8, st);
                g.poly(&mut frame, &[(7.5, 10.6), (12.0, 15.2), (16.5, 10.6)], false, st);
                g.poly(&mut frame, &[(4.5, 16.5), (4.5, 19.5), (19.5, 19.5), (19.5, 16.5)], false, st);
            }
            Icon::Check => g.poly(&mut frame, &[(5.0, 12.5), (9.8, 17.5), (19.5, 6.8)], false, g.stroke(c, 2.2)),
            Icon::SparkFlow => {
                g.poly(
                    &mut frame,
                    &[(12.0, 3.0), (14.2, 9.8), (21.0, 12.0), (14.2, 14.2), (12.0, 21.0), (9.8, 14.2), (3.0, 12.0), (9.8, 9.8)],
                    true,
                    st_thin,
                );
                frame.fill(&Path::circle(g.pt(18.5, 5.5), 1.4 * g.s), c);
            }
            Icon::Devices => {
                g.rect(&mut frame, 3.0, 5.0, 13.0, 9.5, st_thin);
                g.line(&mut frame, 6.0, 17.5, 12.0, 17.5, st_thin);
                g.rect(&mut frame, 15.0, 9.5, 6.0, 10.0, st_thin);
            }
            Icon::SidebarToggle => {
                g.rect(&mut frame, 3.5, 4.5, 17.0, 15.0, st_thin);
                g.line(&mut frame, 9.2, 4.5, 9.2, 19.5, st_thin);
            }
            Icon::ListenTogether => {
                frame.fill(&Path::circle(g.pt(12.0, 12.0), 2.0 * g.s), c);
                for r in [5.2_f32, 8.8] {
                    g.arc(&mut frame, (12.0, 12.0), r, (-0.78, 0.78), st_thin);
                    g.arc(&mut frame, (12.0, 12.0), r, (PI - 0.78, PI + 0.78), st_thin);
                }
            }
            Icon::MiniPlayer => {
                g.rect(&mut frame, 3.0, 4.5, 18.0, 15.0, st_thin);
                frame.fill(&Path::rectangle(g.pt(11.8, 11.5), Size::new(7.2 * g.s, 5.8 * g.s)), c);
            }
            Icon::Play => g.fill_poly(&mut frame, &[(7.2, 4.8), (19.6, 12.0), (7.2, 19.2)], c),
            Icon::Pause => {
                let bar = g.stroke(c, 3.3);
                g.line(&mut frame, 8.2, 5.8, 8.2, 18.2, bar);
                g.line(&mut frame, 15.8, 5.8, 15.8, 18.2, bar);
            }
            Icon::SkipPrev => {
                g.line(&mut frame, 6.0, 5.8, 6.0, 18.2, g.stroke(c, 2.2));
                g.fill_poly(&mut frame, &[(18.2, 5.8), (9.0, 12.0), (18.2, 18.2)], c);
            }
            Icon::SkipNext => {
                g.fill_poly(&mut frame, &[(5.8, 5.8), (15.0, 12.0), (5.8, 18.2)], c);
                g.line(&mut frame, 18.0, 5.8, 18.0, 18.2, g.stroke(c, 2.2));
            }
            Icon::Shuffle => {
                g.poly(&mut frame, &[(3.5, 17.0), (8.5, 17.0), (15.5, 7.0), (20.2, 7.0)], false, st_thin);
                g.poly(&mut frame, &[(17.4, 4.4), (20.4, 7.0), (17.4, 9.6)], false, st_thin);
                g.poly(&mut frame, &[(3.5, 7.0), (8.5, 7.0), (15.5, 17.0), (20.2, 17.0)], false, st_thin);
                g.poly(&mut frame, &[(17.4, 14.4), (20.4, 17.0), (17.4, 19.6)], false, st_thin);
            }
            Icon::Repeat | Icon::RepeatOne => {
                g.poly(&mut frame, &[(4.5, 11.0), (4.5, 7.5), (19.5, 7.5)], false, st_thin);
                g.poly(&mut frame, &[(16.8, 4.8), (19.8, 7.5), (16.8, 10.2)], false, st_thin);
                g.poly(&mut frame, &[(19.5, 13.0), (19.5, 16.5), (4.5, 16.5)], false, st_thin);
                g.poly(&mut frame, &[(7.2, 13.8), (4.2, 16.5), (7.2, 19.2)], false, st_thin);
                if matches!(self.kind, Icon::RepeatOne) {
                    g.poly(&mut frame, &[(11.0, 10.5), (12.4, 9.3), (12.4, 14.7)], false, st_thin);
                }
            }
            Icon::VolumeHigh => {
                g.poly(&mut frame, &[(3.5, 9.5), (8.0, 9.5), (12.8, 5.5), (12.8, 18.5), (8.0, 14.5), (3.5, 14.5)], true, st_thin);
                g.arc(&mut frame, (13.2, 12.0), 3.6, (-0.78, 0.78), st_thin);
                g.arc(&mut frame, (13.2, 12.0), 6.8, (-0.82, 0.82), st_thin);
            }
            Icon::VolumeMuted => {
                g.poly(&mut frame, &[(3.5, 9.5), (8.0, 9.5), (12.8, 5.5), (12.8, 18.5), (8.0, 14.5), (3.5, 14.5)], true, st_thin);
                g.line(&mut frame, 16.0, 9.2, 21.0, 14.8, st_thin);
                g.line(&mut frame, 21.0, 9.2, 16.0, 14.8, st_thin);
            }
            Icon::Expand => {
                g.poly(&mut frame, &[(14.0, 5.0), (19.0, 5.0), (19.0, 10.0)], false, st);
                g.line(&mut frame, 19.0, 5.0, 13.5, 10.5, st);
                g.poly(&mut frame, &[(10.0, 19.0), (5.0, 19.0), (5.0, 14.0)], false, st);
                g.line(&mut frame, 5.0, 19.0, 10.5, 13.5, st);
            }
            Icon::Collapse => {
                g.poly(&mut frame, &[(14.0, 5.5), (14.0, 10.0), (18.5, 10.0)], false, st);
                g.line(&mut frame, 19.2, 4.8, 14.0, 10.0, st);
                g.poly(&mut frame, &[(10.0, 18.5), (10.0, 14.0), (5.5, 14.0)], false, st);
                g.line(&mut frame, 4.8, 19.2, 10.0, 14.0, st);
            }
            Icon::Lyrics => {
                g.line(&mut frame, 4.0, 6.5, 19.5, 6.5, st);
                g.line(&mut frame, 4.0, 12.0, 16.0, 12.0, st);
                g.line(&mut frame, 4.0, 17.5, 12.0, 17.5, st);
            }
            Icon::Queue => {
                g.line(&mut frame, 4.0, 6.5, 20.0, 6.5, st);
                g.line(&mut frame, 4.0, 12.0, 20.0, 12.0, st);
                g.line(&mut frame, 4.0, 17.5, 12.5, 17.5, st);
                g.fill_poly(&mut frame, &[(16.0, 15.0), (20.6, 17.5), (16.0, 20.0)], c);
            }
            Icon::MoreVert => {
                for y in [5.5_f32, 12.0, 18.5] {
                    frame.fill(&Path::circle(g.pt(12.0, y), 1.65 * g.s), c);
                }
            }
            Icon::PlaylistAdd => {
                g.line(&mut frame, 3.5, 6.5, 15.5, 6.5, st_thin);
                g.line(&mut frame, 3.5, 12.0, 15.5, 12.0, st_thin);
                g.line(&mut frame, 3.5, 17.5, 11.0, 17.5, st_thin);
                g.line(&mut frame, 17.8, 14.2, 17.8, 20.8, st);
                g.line(&mut frame, 14.5, 17.5, 21.1, 17.5, st);
            }
            Icon::PlaylistDone => {
                g.line(&mut frame, 3.5, 6.5, 15.5, 6.5, st_thin);
                g.line(&mut frame, 3.5, 12.0, 13.0, 12.0, st_thin);
                g.line(&mut frame, 3.5, 17.5, 10.5, 17.5, st_thin);
                g.poly(&mut frame, &[(14.0, 17.2), (16.8, 20.0), (21.2, 14.4)], false, st);
            }
            Icon::Search => {
                frame.stroke(&Path::circle(g.pt(10.6, 10.6), 6.4 * g.s), st);
                g.line(&mut frame, 15.4, 15.4, 20.4, 20.4, st);
            }
            Icon::User => {
                frame.stroke(&Path::circle(g.pt(12.0, 8.2), 3.7 * g.s), st);
                g.arc(&mut frame, (12.0, 21.0), 6.8, (PI + 0.32, 2.0 * PI - 0.32), st);
            }
            Icon::Refresh => {
                g.arc(&mut frame, (12.0, 12.0), 7.6, (0.35, 2.0 * PI - 0.55), st);
                g.poly(&mut frame, &[(18.5, 4.8), (18.8, 9.2), (14.4, 8.8)], false, st);
            }
            Icon::Plus => {
                g.line(&mut frame, 12.0, 5.2, 12.0, 18.8, st);
                g.line(&mut frame, 5.2, 12.0, 18.8, 12.0, st);
            }
            Icon::Podcasts => {
                frame.fill(&Path::circle(g.pt(12.0, 11.2), 2.1 * g.s), c);
                g.line(&mut frame, 12.0, 13.6, 12.0, 20.0, st);
                g.arc(&mut frame, (12.0, 11.2), 5.2, (-2.55, -0.59), st_thin);
                g.arc(&mut frame, (12.0, 11.2), 8.4, (-2.45, -0.69), st_thin);
            }
            Icon::Album => {
                frame.stroke(&Path::circle(g.pt(12.0, 12.0), 8.6 * g.s), st);
                frame.stroke(&Path::circle(g.pt(12.0, 12.0), 2.5 * g.s), st_thin);
            }
            Icon::PlayNext => {
                g.poly(&mut frame, &[(5.2, 5.5), (5.2, 13.5), (18.8, 13.5)], false, st);
                g.poly(&mut frame, &[(14.4, 9.2), (18.8, 13.5), (14.4, 17.8)], false, st);
            }
            Icon::Pin => {
                frame.stroke(&Path::circle(g.pt(12.0, 9.2), 4.2 * g.s), st_thin);
                frame.fill(&Path::circle(g.pt(12.0, 9.2), 1.5 * g.s), c);
                g.line(&mut frame, 12.0, 13.4, 12.0, 20.2, st);
            }
        }

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::Path;

    const GOOGLE_SANS_REGULAR_TTF: &[u8] =
        include_bytes!("../../assets/fonts/google_sans_regular.ttf");

    fn read_u16(d: &[u8], o: usize) -> u16 {
        u16::from_be_bytes([d[o], d[o + 1]])
    }

    fn read_u32(d: &[u8], o: usize) -> u32 {
        u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
    }

    /// Parses TrueType `cmap` subtables (Format 4 BMP and Format 12 UCS-4) returning all non-zero
    /// mapped Unicode codepoints.
    fn parse_ttf_cmap(ttf: &[u8]) -> HashSet<u32> {
        let mut cps = HashSet::new();
        let num_tables = usize::from(read_u16(ttf, 4));
        let cmap_off = (0..num_tables)
            .find_map(|i| {
                let rec = 12 + i * 16;
                (&ttf[rec..rec + 4] == b"cmap").then(|| read_u32(ttf, rec + 8) as usize)
            })
            .expect("TTF must contain cmap table");
        let num_sub = usize::from(read_u16(ttf, cmap_off + 2));

        for i in 0..num_sub {
            let sub_off = cmap_off + (read_u32(ttf, cmap_off + 8 + i * 8) as usize);
            match read_u16(ttf, sub_off) {
                4 => {
                    let segs = usize::from(read_u16(ttf, sub_off + 6)) / 2;
                    let end_b = sub_off + 14;
                    let start_b = end_b + segs * 2 + 2;
                    let delta_b = start_b + segs * 2;
                    let range_b = delta_b + segs * 2;
                    for s in 0..segs {
                        let start = u32::from(read_u16(ttf, start_b + s * 2));
                        let end = u32::from(read_u16(ttf, end_b + s * 2));
                        if start == 0xFFFF && end == 0xFFFF {
                            continue;
                        }
                        let delta = read_u16(ttf, delta_b + s * 2) as i16;
                        let roff = usize::from(read_u16(ttf, range_b + s * 2));
                        for cp in start..=end {
                            let gid = if roff == 0 {
                                ((cp as i32) + i32::from(delta)) as u16
                            } else {
                                let raw = read_u16(ttf, range_b + s * 2 + roff + ((cp - start) as usize) * 2);
                                if raw == 0 { 0 } else { raw.wrapping_add(delta as u16) }
                            };
                            if gid != 0 {
                                cps.insert(cp);
                            }
                        }
                    }
                }
                12 => {
                    let groups = read_u32(ttf, sub_off + 12) as usize;
                    for g in 0..groups {
                        let rec = sub_off + 16 + g * 12;
                        let (start, end, gid0) = (read_u32(ttf, rec), read_u32(ttf, rec + 4), read_u32(ttf, rec + 8));
                        for cp in start..=end {
                            if gid0 + (cp - start) != 0 {
                                cps.insert(cp);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        cps
    }

    #[test]
    fn google_sans_ttf_cmap_parser_validates_known_french_and_missing_symbol_codepoints() {
        let cmap = parse_ttf_cmap(GOOGLE_SANS_REGULAR_TTF);
        assert!(cmap.len() > 1000, "Google Sans cmap should contain >1000 glyphs");
        for ch in ['é', 'è', 'ê', 'à', 'ç', 'œ', 'É', 'À', '…', '•', '×', '«', '»', '—'] {
            assert!(cmap.contains(&(ch as u32)), "Google Sans must support U+{:04X}", ch as u32);
        }
        for missing in [0x2699_u32, 0x2750, 0x29C9, 0x2922, 0x23EE, 0x23F8, 0x1F50A, 0x2263, 0x22EE] {
            assert!(
                !cmap.contains(&missing),
                "U+{missing:04X} must be absent from google_sans_regular.ttf"
            );
        }
    }

    #[test]
    fn zero_ui_source_files_reference_glyphs_missing_from_google_sans_regular_ttf() {
        let cmap = parse_ttf_cmap(GOOGLE_SANS_REGULAR_TTF);
        let ui_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("ui");
        let mut violations = Vec::new();

        for entry in fs::read_dir(&ui_dir).expect("src/ui directory must exist") {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let content = fs::read_to_string(&path).expect("read ui .rs file");
            let file_name = path.file_name().unwrap().to_string_lossy().to_string();

            for (line_idx, line) in content.lines().enumerate() {
                let line_no = line_idx + 1;
                for ch in line.chars() {
                    let cp = ch as u32;
                    if cp > 127 && !cmap.contains(&cp) {
                        violations.push(format!("{file_name}:{line_no}: literal U+{cp:04X}"));
                    }
                }
                let bytes = line.as_bytes();
                let mut i = 0;
                while i + 4 < bytes.len() {
                    if bytes[i] == b'\\' && bytes[i + 1] == b'u' && bytes[i + 2] == b'{' {
                        if let Some(rel_end) = line[i + 3..].find('}') {
                            let hex = &line[i + 3..i + 3 + rel_end];
                            if !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                                if let Ok(cp) = u32::from_str_radix(hex, 16) {
                                    if !cmap.contains(&cp) {
                                        violations.push(format!("{file_name}:{line_no}: escape \\u{{{hex}}} (U+{cp:04X})"));
                                    }
                                }
                            }
                            i += 4 + rel_end;
                            continue;
                        }
                    }
                    i += 1;
                }
            }
        }

        assert!(
            violations.is_empty(),
            "Found Unicode glyphs missing from google_sans_regular.ttf (use icons::icon instead!):\n{}",
            violations.join("\n")
        );
    }
}
