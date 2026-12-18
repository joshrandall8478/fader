//! Small custom widgets shared by the views.

use std::sync::Arc;

use egui::{
    Align2, Color32, FontId, Galley, Id, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, text::LayoutJob, vec2,
};

use crate::theme::{Theme, lerp_color};

/// Lays out single-line text, eliding with `…` if wider than `max_width`.
pub fn truncated(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(1.0));
    ui.painter().layout_job(job)
}

/// Upper-case, letter-spaced section heading ("LIBRARY").
pub fn section_label(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.5)
            .strong()
            .extra_letter_spacing(1.2)
            .color(theme.colors.text_muted.0),
    );
    ui.add_space(2.0);
}

/// Outcome of interacting with a [`track_slider`].
#[derive(Default)]
pub struct SliderOutcome {
    /// Where the pointer is hovering, as a fraction.
    pub hover: Option<f32>,
    /// Current drag position while dragging.
    pub dragging: Option<f32>,
    /// Set on click or when a drag is released.
    pub committed: Option<f32>,
    pub response: Option<Response>,
}

/// A slim, rounded progress-style slider used for seeking and volume.
pub fn track_slider(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    value: f32,
    width: f32,
    enabled: bool,
) -> SliderOutcome {
    let height = 18.0;
    let (rect, response) = ui.allocate_exact_size(
        vec2(width.max(20.0), height),
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let c = &theme.colors;
    let frac_at = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    let mut out = SliderOutcome::default();

    if let Some(p) = response.hover_pos() {
        out.hover = Some(frac_at(p.x));
    }
    let drag_key = id.with("drag");
    if enabled
        && (response.dragged() || response.is_pointer_button_down_on())
        && let Some(p) = response.interact_pointer_pos()
    {
        let f = frac_at(p.x);
        out.dragging = Some(f);
        ui.data_mut(|d| d.insert_temp(drag_key, f));
    }
    if enabled && (response.drag_stopped() || response.clicked()) {
        out.committed = response
            .interact_pointer_pos()
            .map(|p| frac_at(p.x))
            .or_else(|| ui.data(|d| d.get_temp::<f32>(drag_key)));
        ui.data_mut(|d| d.remove::<f32>(drag_key));
    }

    if ui.is_rect_visible(rect) {
        let active = enabled && (response.hovered() || out.dragging.is_some());
        let bar_h = if active { 6.0 } else { 4.0 };
        let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), bar_h));
        let shown = out.dragging.unwrap_or(value).clamp(0.0, 1.0);
        let p = ui.painter();
        p.rect_filled(bar, bar_h / 2.0, c.raised.0);
        let filled = Rect::from_min_max(
            bar.min,
            pos2(bar.left() + bar.width() * shown, bar.bottom()),
        );
        let fill = if enabled {
            c.accent.0
        } else {
            c.text_muted.0.gamma_multiply(0.5)
        };
        p.rect_filled(filled, bar_h / 2.0, fill);
        if active {
            let knob = pos2(filled.right(), bar.center().y);
            p.circle_filled(knob, 7.0, c.accent.0);
            p.circle_stroke(knob, 7.0, Stroke::new(2.0, c.surface.0));
        }
    }
    out.response = Some(response);
    out
}

/// A row of mutually exclusive pill buttons. Returns `true` if the selection changed.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    theme: &Theme,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    let c = &theme.colors;
    let font = FontId::proportional(13.0);
    let pad = vec2(12.0, 5.0);
    let galleys: Vec<_> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), c.text.0)
        })
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + pad.x * 2.0).collect();
    let height = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max) + pad.y * 2.0;
    let total = widths.iter().sum::<f32>() + 6.0;
    // Longer lists (notably visualizer styles) can outgrow the panel.
    if total > ui.available_width() {
        let previous = *current;
        let selected = options.iter().find(|(value, _)| *value == previous);
        egui::ComboBox::from_id_salt(("segmented", options.first().map(|o| o.1)))
            .selected_text(selected.map_or("", |o| o.1))
            .show_ui(ui, |ui| {
                for &(value, label) in options {
                    ui.selectable_value(current, value, label);
                }
            });
        return previous != *current;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(total, height + 6.0), Sense::hover());
    let mut changed = false;
    if !ui.is_rect_visible(rect) {
        return false;
    }
    ui.painter()
        .rect_filled(rect, height / 2.0 + 3.0, c.raised.0);
    let mut x = rect.left() + 3.0;
    for (i, ((value, label), w)) in options.iter().zip(&widths).enumerate() {
        let cell = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(*w, height));
        let resp = ui.interact(
            cell,
            ui.scope_id().with(("segmented", i, *label)),
            Sense::click(),
        );
        let selected = *current == *value;
        if selected {
            ui.painter().rect_filled(cell, height / 2.0, c.accent.0);
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(cell, height / 2.0, lerp_color(c.raised.0, c.accent.0, 0.15));
        }
        let color = if selected { c.accent_text.0 } else { c.text.0 };
        ui.painter().text(
            cell.center(),
            Align2::CENTER_CENTER,
            *label,
            font.clone(),
            color,
        );
        if resp.clicked() && !selected {
            *current = *value;
            changed = true;
        }
        x += w;
    }
    changed
}

/// A filled, rounded button in the accent colour.
pub fn accent_button(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    let c = &theme.colors;
    ui.add(
        egui::Button::new(RichText::new(text).color(c.accent_text.0).strong())
            .fill(c.accent.0)
            .stroke(Stroke::NONE)
            .corner_radius(theme.corner_radius.saturating_add(8)),
    )
}

/// A quiet outlined button.
pub fn ghost_button(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    let c = &theme.colors;
    ui.add(
        egui::Button::new(RichText::new(text).color(c.text.0))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, c.border.0))
            .corner_radius(theme.corner_radius.saturating_add(8)),
    )
}

/// Renders a keyboard shortcut as little key caps: `Ctrl` `F`.
pub fn key_caps(ui: &mut Ui, theme: &Theme, keys: &str) {
    let c = &theme.colors;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for key in keys.split(" + ") {
            let galley =
                ui.painter()
                    .layout_no_wrap(key.to_owned(), FontId::monospace(11.5), c.text.0);
            let size = galley.size() + vec2(10.0, 6.0);
            let (rect, _) = ui.allocate_exact_size(vec2(size.x.max(22.0), size.y), Sense::hover());
            ui.painter().rect_filled(rect, 4.0, c.raised.0);
            ui.painter()
                .rect_stroke(rect, 4.0, Stroke::new(1.0, c.border.0), StrokeKind::Inside);
            ui.painter()
                .galley(rect.center() - galley.size() / 2.0, galley, c.text.0);
        }
    });
}

/// A themed card container.
pub fn card(theme: &Theme) -> egui::Frame {
    egui::Frame::new()
        .fill(theme.colors.background.0)
        .stroke(Stroke::new(1.0, theme.colors.border.0))
        .corner_radius(theme.corner_radius.saturating_add(2))
        .inner_margin(egui::Margin::same(12))
}
