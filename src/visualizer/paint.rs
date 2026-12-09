//! Painters for each [`VisualizerKind`]. All colours come from the theme's
//! `viz_low` → `viz_mid` → `viz_high` gradient.

use std::f32::consts::{PI, TAU};

use egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use super::{Analyzer, analyzer::METER_FLOOR_DB};
use crate::{
    config::{VisualizerConfig, VisualizerKind},
    theme::Theme,
};

pub fn paint(painter: &Painter, rect: Rect, a: &Analyzer, theme: &Theme, cfg: &VisualizerConfig) {
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    match cfg.kind {
        VisualizerKind::Bars => bars(&painter, rect, a, theme, cfg.peaks),
        VisualizerKind::Mirror => mirror(&painter, rect, a, theme),
        VisualizerKind::Wave => wave(&painter, rect, a, theme),
        VisualizerKind::Radial => radial(&painter, rect, a, theme),
        VisualizerKind::Levels => levels(&painter, rect, a, theme),
    }
}

fn gradient_quad(mesh: &mut Mesh, rect: Rect, bottom: Color32, top: Color32) {
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_top(), top);
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

/// Bar geometry shared by the spectrum painters: `(x, width)` per band.
fn bar_slots(rect: Rect, n: usize) -> impl Iterator<Item = (f32, f32)> {
    let n = n.max(1) as f32;
    let gap = (rect.width() / n * 0.25).clamp(1.0, 6.0);
    let w = ((rect.width() - gap * (n - 1.0)) / n).max(1.0);
    (0..n as usize).map(move |i| (rect.left() + i as f32 * (w + gap), w))
}

fn bars(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme, show_peaks: bool) {
    let c = &theme.colors;
    let mut mesh = Mesh::default();
    let baseline = 2.0;
    for ((x, w), (&v, &peak)) in bar_slots(rect, a.bands.len()).zip(a.bands.iter().zip(&a.peaks)) {
        let h = baseline + v * (rect.height() - baseline - 3.0);
        let bar = Rect::from_min_max(pos2(x, rect.bottom() - h), pos2(x + w, rect.bottom()));
        gradient_quad(&mut mesh, bar, c.viz_low.0, theme.viz_gradient(v));
        if show_peaks && peak > 0.01 {
            let y = rect.bottom() - baseline - peak * (rect.height() - baseline - 3.0);
            let cap = Rect::from_min_max(pos2(x, y - 2.0), pos2(x + w, y));
            gradient_quad(&mut mesh, cap, c.viz_high.0, c.viz_high.0);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn mirror(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme) {
    let c = &theme.colors;
    let mid = rect.center().y;
    let half = rect.height() * 0.5 - 2.0;
    let mut mesh = Mesh::default();
    for ((x, w), &v) in bar_slots(rect, a.bands.len()).zip(&a.bands) {
        let h = 1.0 + v * half;
        let top = theme.viz_gradient(v);
        let up = Rect::from_min_max(pos2(x, mid - h), pos2(x + w, mid));
        gradient_quad(&mut mesh, up, c.viz_low.0, top);
        // The lower half is a dimmer "reflection".
        let down = Rect::from_min_max(pos2(x, mid), pos2(x + w, mid + h * 0.8));
        gradient_quad(
            &mut mesh,
            down,
            top.gamma_multiply(0.05),
            c.viz_low.0.gamma_multiply(0.55),
        );
    }
    p.add(Shape::mesh(mesh));
}

fn wave(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme) {
    let c = &theme.colors;
    let mid = rect.center().y;
    p.line_segment(
        [pos2(rect.left(), mid), pos2(rect.right(), mid)],
        Stroke::new(1.0, c.border.0),
    );
    let n = a.wave.len().max(2);
    let amp = rect.height() * 0.45;
    let points: Vec<Pos2> = a
        .wave
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            pos2(
                rect.left() + rect.width() * i as f32 / (n - 1) as f32,
                mid - s * amp,
            )
        })
        .collect();
    let color = theme.viz_gradient(0.55 + a.bass * 0.45);
    p.add(Shape::line(
        points.clone(),
        Stroke::new(6.0, color.gamma_multiply(0.12)),
    ));
    p.add(Shape::line(points, Stroke::new(1.8, color)));
}

fn radial(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme) {
    let c = &theme.colors;
    let center = rect.center();
    let size = rect.width().min(rect.height());
    let r0 = size * 0.2 * (1.0 + a.bass * 0.18);
    let max_len = (size * 0.5 - r0 - 4.0).max(4.0);
    let n = a.bands.len();
    if n == 0 {
        return;
    }
    // Mirror the spectrum left/right so the figure is symmetric.
    let total = n * 2;
    let stroke_w = (TAU * r0 / total as f32 * 0.55).clamp(1.2, 7.0);
    for i in 0..total {
        let band = if i < n { i } else { total - 1 - i };
        let v = a.bands[band];
        let angle = -PI / 2.0 + (i as f32 + 0.5) / total as f32 * TAU;
        let dir = vec2(angle.cos(), angle.sin());
        let inner = center + dir * (r0 + 3.0);
        let outer = center + dir * (r0 + 3.0 + 1.5 + v * max_len);
        p.line_segment([inner, outer], Stroke::new(stroke_w, theme.viz_gradient(v)));
    }
    p.circle_filled(center, r0, c.accent.0.gamma_multiply(0.08 + a.bass * 0.25));
    p.circle_stroke(
        center,
        r0,
        Stroke::new(1.5, c.accent.0.gamma_multiply(0.6 + a.bass * 0.4)),
    );
}

fn levels(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme) {
    let c = &theme.colors;
    let label_w = 18.0;
    let scale_h = 16.0;
    let gap = 8.0;
    let meter_h = ((rect.height() - scale_h - gap) / 2.0).clamp(6.0, 28.0);
    let total_h = meter_h * 2.0 + gap + scale_h;
    let top = rect.center().y - total_h / 2.0;
    let track_x = rect.left() + label_w;
    let track_w = (rect.width() - label_w - 4.0).max(10.0);
    let font = FontId::monospace(10.0);

    for (ch, label) in ["L", "R"].into_iter().enumerate() {
        let y = top + ch as f32 * (meter_h + gap);
        let track = Rect::from_min_size(pos2(track_x, y), vec2(track_w, meter_h));
        p.rect_filled(track, 3.0, c.raised.0);
        p.text(
            pos2(rect.left(), track.center().y),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            c.text_muted.0,
        );

        // Horizontal gradient fill, built from a handful of segments.
        let level = a.level[ch];
        let segments = 24;
        let mut mesh = Mesh::default();
        for s in 0..segments {
            let t0 = s as f32 / segments as f32;
            let t1 = (s + 1) as f32 / segments as f32;
            if t0 >= level {
                break;
            }
            let x0 = track.left() + t0 * track_w;
            let x1 = track.left() + t1.min(level) * track_w;
            let i = mesh.vertices.len() as u32;
            let (c0, c1) = (theme.viz_gradient(t0), theme.viz_gradient(t1.min(level)));
            mesh.colored_vertex(pos2(x0, track.top()), c0);
            mesh.colored_vertex(pos2(x1, track.top()), c1);
            mesh.colored_vertex(pos2(x1, track.bottom()), c1);
            mesh.colored_vertex(pos2(x0, track.bottom()), c0);
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
        }
        p.add(Shape::mesh(mesh));

        let px = track.left() + a.level_peak[ch] * track_w;
        if a.level_peak[ch] > 0.01 {
            p.line_segment(
                [pos2(px, track.top()), pos2(px, track.bottom())],
                Stroke::new(2.0, c.viz_high.0),
            );
        }
    }

    // dB scale.
    // Walk from 0 dB downwards so the labels that matter most win when the
    // meter is narrow; a label is skipped if it would crowd its neighbour.
    let y = top + 2.0 * meter_h + gap + 3.0;
    let mut last_x = f32::INFINITY;
    for db in [0.0f32, -3.0, -6.0, -12.0, -24.0, -36.0, -48.0] {
        let t = (db - METER_FLOOR_DB) / -METER_FLOOR_DB;
        let x = track_x + t * track_w;
        p.line_segment(
            [pos2(x, y - 2.0), pos2(x, y + 1.0)],
            Stroke::new(1.0, c.border.0),
        );
        if last_x - x < 26.0 {
            continue;
        }
        last_x = x;
        let align = if db == 0.0 {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        p.text(
            pos2(x, y + 1.0),
            align,
            format!("{db:.0}"),
            font.clone(),
            c.text_muted.0,
        );
    }
}
