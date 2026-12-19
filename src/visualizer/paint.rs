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
        VisualizerKind::Ribbon => ribbon(&painter, rect, a, theme),
        VisualizerKind::Halo => halo(&painter, rect, a, theme),
        VisualizerKind::Leds => leds(&painter, rect, a, theme, cfg.peaks),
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

/// Join the bands into a continuous, two-sided spectrum with a luminous spine.
fn ribbon(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme) {
    let n = a.bands.len();
    if n < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    let mid = rect.center().y;
    for (i, &v) in a.bands.iter().enumerate() {
        let x = rect.left() + rect.width() * i as f32 / (n - 1) as f32;
        let h = 1.0 + v * rect.height() * 0.46;
        let color = theme.viz_gradient(v);
        let edge = color.gamma_multiply(0.18);
        mesh.colored_vertex(pos2(x, mid - h), edge);
        mesh.colored_vertex(pos2(x, mid), color);
        mesh.colored_vertex(pos2(x, mid + h), edge);
        if i > 0 {
            for j in [3 * i as u32 - 3, 3 * i as u32 - 2] {
                mesh.add_triangle(j, j + 1, j + 3);
                mesh.add_triangle(j + 1, j + 4, j + 3);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Wrap the oscilloscope around a pulsing ring. Fade displacement at the
/// seam so the last sample joins the first without a radial jump.
fn halo(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme) {
    let size = rect.width().min(rect.height());
    let radius = size * (0.27 + 0.05 * a.bass);
    let count = a.wave.len().min(512);
    if count < 3 {
        return;
    }
    let mut points = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f32 / count as f32;
        let angle = TAU * t - PI * 0.5;
        let taper = (t.min(1.0 - t) * 16.0).min(1.0);
        let sample = a.wave[i * a.wave.len() / count];
        let r = radius + size * 0.16 * sample * taper;
        points.push(rect.center() + vec2(angle.cos(), angle.sin()) * r);
    }
    let color = theme.viz_gradient(0.3 + 0.7 * a.bass);
    p.add(Shape::closed_line(
        points.clone(),
        Stroke::new(7.0, color.gamma_multiply(0.15)),
    ));
    p.add(Shape::closed_line(points, Stroke::new(2.0, color)));
}

/// A segmented equalizer with a discrete, falling peak per column.
fn leds(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme, show_peaks: bool) {
    let rows = (rect.height() / 8.0).clamp(6.0, 32.0) as usize;
    let step = rect.height() / rows as f32;
    let width = rect.width() / a.bands.len().max(1) as f32;
    let mut mesh = Mesh::default();
    let cells = rows * a.bands.len();
    mesh.reserve_vertices(4 * cells);
    mesh.reserve_triangles(2 * cells);
    let palette: Vec<_> = (0..rows)
        .map(|row| {
            let color = theme.viz_gradient(row as f32 / (rows - 1) as f32);
            (color, color.gamma_multiply(0.08))
        })
        .collect();
    for (i, (&value, &peak)) in a.bands.iter().zip(&a.peaks).enumerate() {
        let lit = (value * rows as f32).round() as usize;
        let marker = (peak * rows as f32).round() as usize;
        let x = rect.left() + (i as f32 + 0.5) * width;
        for (row, &(on, off)) in palette.iter().enumerate() {
            let y = rect.bottom() - (row as f32 + 0.5) * step;
            let cell = Rect::from_center_size(pos2(x, y), vec2(width * 0.8, step * 0.74));
            let fill = if show_peaks && row + 1 == marker {
                theme.colors.viz_high.0
            } else if row < lit {
                on
            } else {
                off
            };
            mesh.add_colored_rect(cell, fill);
        }
    }
    p.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_styles_draw_in_both_panel_sizes() {
        let ctx = egui::Context::default();
        let theme = &crate::theme::builtin_themes()[0];
        let mut analyzer = Analyzer::new();
        analyzer.bands = (0..128).map(|i| i as f32 / 127.0).collect();
        analyzer.peaks = vec![1.0; 128];
        for (i, sample) in analyzer.wave.iter_mut().enumerate() {
            *sample = (i as f32 * 0.1).sin();
        }
        for kind in [
            VisualizerKind::Ribbon,
            VisualizerKind::Halo,
            VisualizerKind::Leds,
        ] {
            let cfg = VisualizerConfig {
                kind,
                ..Default::default()
            };
            for size in [vec2(200.0, 130.0), vec2(900.0, 500.0)] {
                let rect = Rect::from_min_size(pos2(10.0, 10.0), size);
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    paint(ui.painter(), rect, &analyzer, theme, &cfg);
                });
                // Headless rendering has no texture backend.
                output.textures_delta.clear();
                let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
                assert!(!primitives.is_empty(), "{kind:?}");
                for primitive in primitives {
                    if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                        assert!(mesh.is_valid());
                        assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                    }
                }
            }
        }
    }
}
