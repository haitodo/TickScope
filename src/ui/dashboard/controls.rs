//! Shared terminal controls. Geometry is in egui points so glyphs scale with the display.
use crate::ui::{fonts, style};
use egui::{vec2, Atom, Button, Color32, Painter, Pos2, Rect, Response, Stroke, Ui};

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
    Play,
}

impl Icon {
    pub(super) fn atom(self, color: Color32) -> Atom<'static> {
        Atom::paint(vec2(14.0, 14.0), move |ui, args| {
            self.paint(ui.painter(), args.rect.center(), color);
        })
    }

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
            Self::Play => {
                p.add(egui::Shape::convex_polygon(
                    vec![pt(-3.5, -4.5), pt(5.0, 0.0), pt(-3.5, 4.5)],
                    color,
                    Stroke::NONE,
                ));
            }
        }
    }
}

pub(super) fn status_dot(color: Color32) -> Atom<'static> {
    Atom::paint(vec2(8.0, 8.0), move |ui, args| {
        ui.painter().circle_filled(args.rect.center(), 4.0, color);
    })
}

// Use a fixed cell for the disclosure mark, independent of Unicode coverage.
pub(super) fn disclosure(open: bool) -> Atom<'static> {
    Atom::paint(vec2(8.0, 8.0), move |ui, args| {
        let c = args.rect.center();
        let dy = if open { -2.0 } else { 2.0 };
        ui.painter().add(egui::Shape::convex_polygon(
            vec![c + vec2(-4.0, -dy), c + vec2(4.0, -dy), c + vec2(0.0, dy)],
            style::MUTED,
            Stroke::NONE,
        ));
    })
}

fn highlight(button: Button<'static>, active: bool) -> Button<'static> {
    if active {
        button.fill(style::TEXT).stroke(Stroke::NONE)
    } else {
        button
    }
}

pub(super) fn primary_button(text: &str, active: bool) -> Button<'static> {
    let color = if active { style::CANVAS } else { style::TEXT };
    highlight(
        Button::new(fonts::button(text, active).color(color)),
        active,
    )
}

pub(super) fn icon_button(ui: &mut Ui, icon: Icon, title: &str, active: bool) -> Response {
    let color = if active { style::CANVAS } else { style::TEXT };
    let icon = icon.atom(if active { style::CANVAS } else { style::MUTED });
    let label = fonts::button(title, active).color(color);
    ui.add(highlight(Button::new((icon, label)), active))
}

pub(super) fn segments(ui: &mut Ui, controls: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(style::LOW)
        .stroke(Stroke::new(1.0, style::DIVIDER))
        .corner_radius(6)
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            controls(ui);
        });
}

pub(super) fn segment(ui: &mut Ui, title: &str, active: bool, primary: bool) -> Response {
    if active && primary {
        return ui.add(primary_button(title, true));
    }
    let color = if active { style::TEXT } else { style::MUTED };
    segment_button(
        ui,
        Button::new(fonts::button(title, active).color(color)),
        active,
    )
}

pub(super) fn chart_tab(ui: &mut Ui, title: &str, active: bool, icon: Icon) -> Response {
    let color = if active { style::TEXT } else { style::MUTED };
    let label = fonts::button(title, active).color(color);
    segment_button(ui, Button::new((icon.atom(color), label)), active)
}

fn segment_button(ui: &mut Ui, button: Button<'_>, active: bool) -> Response {
    ui.add(if active {
        button.fill(style::HIGH).stroke(Stroke::NONE)
    } else {
        button.frame_when_inactive(false)
    })
}
