//! Vector icons painted with egui shapes, so they stay crisp at any scale and
//! pick up theme colours. Coordinates are in a unit square (0..1).

use std::f32::consts::{PI, TAU};

use egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2,
    vec2,
};

use crate::theme::{Theme, lerp_color};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Previous,
    Shuffle,
    Repeat,
    RepeatOne,
    /// Speaker with 0–2 waves.
    Volume(u8),
    Mute,
    Settings,
    Sun,
    Moon,
    Search,
    Songs,
    Album,
    Artist,
    Queue,
    Visualizer,
    Folder,
    Plus,
    Close,
    Refresh,
    Code,
    Keyboard,
    PanelRight,
}

struct Pen<'a> {
    p: &'a Painter,
    rect: Rect,
    color: Color32,
    width: f32,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        pos2(
            self.rect.left() + x * self.rect.width(),
            self.rect.top() + y * self.rect.height(),
        )
    }

    fn s(&self, v: f32) -> f32 {
        v * self.rect.width()
    }

    fn line(&self, pts: &[(f32, f32)]) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p
            .add(Shape::line(pts, Stroke::new(self.width, self.color)));
    }

    fn closed(&self, pts: &[(f32, f32)]) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p
            .add(Shape::closed_line(pts, Stroke::new(self.width, self.color)));
    }

    fn fill(&self, pts: &[(f32, f32)]) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.at(x, y)).collect();
        self.p
            .add(Shape::convex_polygon(pts, self.color, Stroke::NONE));
    }

    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) {
        let rect = Rect::from_min_max(self.at(x0, y0), self.at(x1, y1));
        self.p.rect_filled(rect, self.s(r), self.color);
    }

    fn circle(&self, x: f32, y: f32, r: f32) {
        self.p.circle_stroke(
            self.at(x, y),
            self.s(r),
            Stroke::new(self.width, self.color),
        );
    }

    fn dot(&self, x: f32, y: f32, r: f32) {
        self.p.circle_filled(self.at(x, y), self.s(r), self.color);
    }

    /// Arc around `(cx, cy)` from angle `a0` to `a1` (radians, clockwise from +x).
    fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<(f32, f32)> {
        let steps = 18;
        (0..=steps)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    }

    fn chevron(&self, tip: (f32, f32), dir: f32, size: f32) {
        let back = |da: f32| {
            let a = dir + PI + da;
            (tip.0 + size * a.cos(), tip.1 + size * a.sin())
        };
        self.line(&[back(-0.75), tip, back(0.75)]);
    }
}

pub fn paint_icon(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let width = (rect.width() * 0.085).clamp(1.3, 2.6);
    let pen = Pen {
        p,
        rect,
        color,
        width,
    };
    match icon {
        Icon::Play => pen.fill(&[(0.3, 0.18), (0.82, 0.5), (0.3, 0.82)]),
        Icon::Pause => {
            pen.rect(0.26, 0.2, 0.42, 0.8, 0.04);
            pen.rect(0.58, 0.2, 0.74, 0.8, 0.04);
        }
        Icon::Next => {
            pen.fill(&[(0.2, 0.22), (0.64, 0.5), (0.2, 0.78)]);
            pen.rect(0.68, 0.22, 0.8, 0.78, 0.03);
        }
        Icon::Previous => {
            pen.fill(&[(0.8, 0.22), (0.8, 0.78), (0.36, 0.5)]);
            pen.rect(0.2, 0.22, 0.32, 0.78, 0.03);
        }
        Icon::Shuffle => {
            pen.line(&[(0.12, 0.3), (0.34, 0.3), (0.62, 0.7), (0.86, 0.7)]);
            pen.line(&[(0.12, 0.7), (0.34, 0.7), (0.62, 0.3), (0.86, 0.3)]);
            pen.chevron((0.88, 0.3), 0.0, 0.13);
            pen.chevron((0.88, 0.7), 0.0, 0.13);
        }
        Icon::Repeat | Icon::RepeatOne => {
            pen.line(&[(0.18, 0.58), (0.18, 0.32), (0.8, 0.32)]);
            pen.chevron((0.82, 0.32), 0.0, 0.12);
            pen.line(&[(0.82, 0.42), (0.82, 0.68), (0.2, 0.68)]);
            pen.chevron((0.18, 0.68), PI, 0.12);
            if icon == Icon::RepeatOne {
                p.text(
                    pen.at(0.5, 0.5),
                    egui::Align2::CENTER_CENTER,
                    "1",
                    egui::FontId::proportional(rect.height() * 0.34),
                    color,
                );
            }
        }
        Icon::Volume(level) => {
            speaker(&pen);
            if level >= 1 {
                pen.line(&pen.arc(0.5, 0.5, 0.14, -PI / 4.0, PI / 4.0));
            }
            if level >= 2 {
                pen.line(&pen.arc(0.5, 0.5, 0.28, -PI / 3.5, PI / 3.5));
            }
        }
        Icon::Mute => {
            speaker(&pen);
            pen.line(&[(0.64, 0.38), (0.86, 0.62)]);
            pen.line(&[(0.86, 0.38), (0.64, 0.62)]);
        }
        Icon::Settings => {
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let (c, s) = (a.cos(), a.sin());
                let tooth = Stroke::new(width * 2.0, color);
                p.line_segment(
                    [
                        pen.at(0.5 + 0.27 * c, 0.5 + 0.27 * s),
                        pen.at(0.5 + 0.38 * c, 0.5 + 0.38 * s),
                    ],
                    tooth,
                );
            }
            pen.circle(0.5, 0.5, 0.25);
            pen.circle(0.5, 0.5, 0.09);
        }
        Icon::Sun => {
            pen.circle(0.5, 0.5, 0.16);
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let (c, s) = (a.cos(), a.sin());
                pen.line(&[
                    (0.5 + 0.27 * c, 0.5 + 0.27 * s),
                    (0.5 + 0.38 * c, 0.5 + 0.38 * s),
                ]);
            }
        }
        Icon::Moon => {
            // Crescent = outer circle minus an offset circle, drawn as an outline.
            let (c1, r1) = ((0.48f32, 0.52f32), 0.32f32);
            let (c2, r2) = ((0.66f32, 0.36f32), 0.27f32);
            let (dx, dy) = (c2.0 - c1.0, c2.1 - c1.1);
            let d = (dx * dx + dy * dy).sqrt();
            let phi = dy.atan2(dx);
            let delta = ((r1 * r1 + d * d - r2 * r2) / (2.0 * r1 * d)).acos();
            let eps = ((r2 * r2 + d * d - r1 * r1) / (2.0 * r2 * d)).acos();
            let mut pts = pen.arc(c1.0, c1.1, r1, phi + delta, phi + TAU - delta);
            pts.extend(pen.arc(c2.0, c2.1, r2, phi + PI + eps, phi + PI - eps));
            pen.closed(&pts);
        }
        Icon::Search => {
            pen.circle(0.44, 0.44, 0.22);
            pen.line(&[(0.6, 0.6), (0.8, 0.8)]);
        }
        Icon::Songs => {
            pen.dot(0.34, 0.72, 0.12);
            pen.line(&[(0.45, 0.72), (0.45, 0.18), (0.76, 0.28)]);
        }
        Icon::Album => {
            pen.circle(0.5, 0.5, 0.34);
            pen.dot(0.5, 0.5, 0.07);
            pen.line(&pen.arc(0.5, 0.5, 0.2, -PI * 0.9, -PI * 0.6));
        }
        Icon::Artist => {
            pen.circle(0.5, 0.34, 0.15);
            pen.line(&pen.arc(0.5, 0.88, 0.3, PI * 1.05, PI * 1.95));
        }
        Icon::Queue => {
            for y in [0.28, 0.5, 0.72] {
                pen.line(&[(0.32, y), (0.82, y)]);
                pen.dot(0.2, y, 0.035);
            }
        }
        Icon::Visualizer => {
            for (i, h) in [0.35, 0.6, 0.45, 0.25].into_iter().enumerate() {
                let x = 0.18 + i as f32 * 0.17;
                pen.rect(x, 0.82 - h, x + 0.11, 0.82, 0.03);
            }
        }
        Icon::Folder => pen.closed(&[
            (0.14, 0.26),
            (0.4, 0.26),
            (0.48, 0.36),
            (0.86, 0.36),
            (0.86, 0.76),
            (0.14, 0.76),
        ]),
        Icon::Plus => {
            pen.line(&[(0.5, 0.2), (0.5, 0.8)]);
            pen.line(&[(0.2, 0.5), (0.8, 0.5)]);
        }
        Icon::Close => {
            pen.line(&[(0.26, 0.26), (0.74, 0.74)]);
            pen.line(&[(0.74, 0.26), (0.26, 0.74)]);
        }
        Icon::Refresh => {
            pen.line(&pen.arc(0.5, 0.5, 0.3, -PI * 0.35, PI * 1.45));
            let tip = (
                0.5 + 0.3 * (-PI * 0.35f32).cos(),
                0.5 + 0.3 * (-PI * 0.35f32).sin(),
            );
            pen.chevron(tip, -PI * 0.35 + PI / 2.0 + PI, 0.12);
        }
        Icon::Code => {
            pen.line(&[(0.34, 0.28), (0.14, 0.5), (0.34, 0.72)]);
            pen.line(&[(0.66, 0.28), (0.86, 0.5), (0.66, 0.72)]);
            pen.line(&[(0.56, 0.22), (0.44, 0.78)]);
        }
        Icon::Keyboard => {
            pen.closed(&[(0.1, 0.28), (0.9, 0.28), (0.9, 0.72), (0.1, 0.72)]);
            for x in [0.25, 0.42, 0.58, 0.75] {
                pen.dot(x, 0.42, 0.03);
            }
            pen.line(&[(0.3, 0.58), (0.7, 0.58)]);
        }
        Icon::PanelRight => {
            pen.closed(&[(0.12, 0.2), (0.88, 0.2), (0.88, 0.8), (0.12, 0.8)]);
            pen.line(&[(0.6, 0.2), (0.6, 0.8)]);
        }
    }
}

fn speaker(pen: &Pen<'_>) {
    pen.fill(&[
        (0.14, 0.38),
        (0.3, 0.38),
        (0.48, 0.22),
        (0.48, 0.78),
        (0.3, 0.62),
        (0.14, 0.62),
    ]);
}

/// The Fader logo: a rounded tile with three mixer faders. Mirrors
/// `assets/icons/fader.svg`, which is used for the desktop icon.
pub fn paint_logo(p: &Painter, rect: Rect, theme: &Theme) {
    let c = &theme.colors;
    let w = rect.width();
    let radius = CornerRadius::same((w * 0.24).round().clamp(0.0, 255.0) as u8);
    p.rect_filled(rect, radius, lerp_color(c.accent.0, Color32::BLACK, 0.12));
    // Soft top highlight, inset so it never pokes past the rounded corners.
    let hi = Rect::from_min_max(rect.min, pos2(rect.right(), rect.center().y))
        .shrink2(vec2(w * 0.02, 0.0));
    p.rect_filled(
        hi,
        CornerRadius {
            nw: radius.nw,
            ne: radius.ne,
            sw: 0,
            se: 0,
        },
        lerp_color(c.accent.0, Color32::WHITE, 0.06),
    );

    let slot = Color32::from_black_alpha(70);
    let knob = Color32::from_rgb(0xff, 0xf4, 0xea);
    for (k, y) in [0.62f32, 0.34, 0.5].into_iter().enumerate() {
        let x = rect.left() + w * (0.28 + 0.22 * k as f32);
        let track = Rect::from_center_size(pos2(x, rect.center().y), vec2(w * 0.06, w * 0.62));
        p.rect_filled(track, w * 0.03, slot);
        let knob_rect =
            Rect::from_center_size(pos2(x, rect.top() + w * y), vec2(w * 0.17, w * 0.11));
        p.rect_filled(knob_rect, w * 0.035, knob);
    }
}

/// A square, borderless icon button. `active` tints the icon with the accent colour.
pub fn icon_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    size: f32,
    tooltip: &str,
    active: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let c = &theme.colors;
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered() || response.has_focus();
        if hovered {
            ui.painter().rect_filled(rect, size * 0.25, c.raised.0);
        }
        let color = if active {
            c.accent.0
        } else if hovered {
            c.text.0
        } else {
            c.text_muted.0
        };
        paint_icon(ui.painter(), rect.shrink(size * 0.2), icon, color);
    }
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// The big round play/pause button.
pub fn primary_button(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    size: f32,
    tooltip: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let c = &theme.colors;
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() {
            lerp_color(c.accent.0, Color32::BLACK, 0.12)
        } else if response.hovered() {
            lerp_color(c.accent.0, Color32::WHITE, 0.1)
        } else {
            c.accent.0
        };
        ui.painter().circle_filled(rect.center(), size / 2.0, fill);
        let inner = rect.shrink(size * 0.29);
        // Optical centring: a play triangle looks better nudged right.
        let inner = if icon == Icon::Play {
            inner.translate(vec2(size * 0.03, 0.0))
        } else {
            inner
        };
        paint_icon(ui.painter(), inner, icon, c.accent_text.0);
    }
    response.on_hover_text(tooltip)
}
