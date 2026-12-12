//! Shared terminal controls. Geometry is in egui points so glyphs scale with the display.
use crate::ui::style;
use egui::{vec2, Button, Color32, Painter, Pos2, Rect, Response, RichText, Stroke, Ui};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Candles,
    Path,
    Bars,
    Pin,
    Tune,
    Eye,
    Hub,
    Keyboard,
    Search,
    Close,
}

impl Icon {
    pub(super) fn paint(self, p: &Painter, center: Pos2, color: Color32) {
        let stroke = Stroke::new(1.35, color);
        let pt = |x, y| center + vec2(x, y);
        let line = |a, b| {
            p.line_segment([a, b], stroke);
        };
        match self {
            Self::Candles => {
                for (x, y) in [(-3.0, -1.0), (3.0, 1.0)] {
                    line(pt(x, y - 5.5), pt(x, y + 5.5));
                    p.rect_filled(Rect::from_center_size(pt(x, y), vec2(3.5, 6.0)), 0.5, color);
                }
            }
            Self::Path => {
                p.line(
                    vec![pt(-6.0, 4.0), pt(-2.0, -1.0), pt(1.0, 2.0), pt(6.0, -5.0)],
                    stroke,
                );
            }
            Self::Bars => {
                for (x, h) in [(-4.0, 6.0), (0.0, 11.0), (4.0, 8.0)] {
                    p.rect_filled(
                        Rect::from_min_size(pt(x - 1.0, 5.5 - h), vec2(2.0, h)),
                        0.5,
                        color,
                    );
                }
            }
            Self::Pin => {
                line(pt(-3.5, -5.0), pt(3.5, -5.0));
                p.line(
                    vec![
                        pt(-2.5, -5.0),
                        pt(-2.5, -1.0),
                        pt(-4.0, 1.5),
                        pt(4.0, 1.5),
                        pt(2.5, -1.0),
                        pt(2.5, -5.0),
                    ],
                    stroke,
                );
                line(pt(0.0, 1.5), pt(0.0, 6.0));
            }
            Self::Tune => {
                for (x, y) in [(-2.0, -4.0), (2.0, 0.0), (-2.0, 4.0)] {
                    line(pt(-6.0, y), pt(6.0, y));
                    line(pt(x, y - 1.7), pt(x, y + 1.7));
                }
            }
            Self::Eye => {
                p.line(
                    vec![
                        pt(-7.0, 0.0),
                        pt(-4.0, -3.2),
                        pt(0.0, -4.2),
                        pt(4.0, -3.2),
                        pt(7.0, 0.0),
                        pt(4.0, 3.2),
                        pt(0.0, 4.2),
                        pt(-4.0, 3.2),
                        pt(-7.0, 0.0),
                    ],
                    stroke,
                );
                p.circle_stroke(center, 2.0, stroke);
            }
            Self::Hub => {
                for (x, y) in [(0.0, -5.0), (-5.0, 4.0), (5.0, 4.0)] {
                    line(center, pt(x, y));
                    p.circle_filled(pt(x, y), 2.0, color);
                }
                p.circle_filled(center, 2.0, color);
            }
            Self::Keyboard => {
                p.rect_stroke(
                    Rect::from_center_size(center, vec2(15.0, 11.0)),
                    2.0,
                    stroke,
                    egui::StrokeKind::Inside,
                );
                for x in [-4.5, -1.5, 1.5, 4.5] {
                    for y in [-2.0, 0.0] {
                        p.circle_filled(pt(x, y), 0.7, color);
                    }
                }
                line(pt(-3.0, 2.5), pt(3.0, 2.5));
            }
            Self::Search => {
                p.circle_stroke(pt(-1.5, -1.5), 4.0, stroke);
                line(pt(1.5, 1.5), pt(5.0, 5.0));
            }
            Self::Close => {
                line(pt(-5.0, -5.0), pt(5.0, 5.0));
                line(pt(-5.0, 5.0), pt(5.0, -5.0));
            }
        }
    }
}

pub(super) fn primary_button(text: &str, active: bool) -> Button<'static> {
    let label = RichText::new(text).color(if active { style::CANVAS } else { style::TEXT });
    if active {
        Button::new(label).fill(style::TEXT).stroke(Stroke::NONE)
    } else {
        Button::new(label)
    }
}

pub(super) fn icon_button(ui: &mut Ui, icon: Icon, title: &str, active: bool) -> Response {
    let response = ui.add(primary_button(&format!("      {title}"), active));
    icon.paint(
        ui.painter(),
        response.rect.left_center() + vec2(12.0, 0.0),
        if active { style::CANVAS } else { style::MUTED },
    );
    response
}

pub(super) fn segments(ui: &mut Ui, controls: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(style::LOW)
        .stroke(Stroke::new(1.0, style::DIVIDER))
        .corner_radius(6)
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().interact_size.y = 21.0;
            controls(ui);
        });
}

pub(super) fn segment(ui: &mut Ui, title: &str, active: bool, primary: bool) -> Response {
    let button = if active && primary {
        primary_button(title, true)
    } else {
        let color = if active { style::TEXT } else { style::MUTED };
        let button = Button::new(RichText::new(title).color(color));
        if active {
            button.fill(style::HIGH).stroke(Stroke::NONE)
        } else {
            button.frame_when_inactive(false)
        }
    };
    ui.add(button)
}
