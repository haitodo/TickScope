use super::controls::{disclosure, icon_button, status_dot, Icon};
use super::DashboardApp;
use crate::core::models::UiSnapshot;
use crate::core::types::{ConnectionState, FreshnessState};
use crate::ui::{chart, fonts, style};
use egui::{vec2, CornerRadius, Rect, RichText, Stroke};

const HEADER_HEIGHT: f32 = 32.0;

/// Return the broker toggle's bounds so the list can follow it as the header changes.
pub fn render_top_header(app: &mut DashboardApp, ui: &mut egui::Ui, snapshot: &UiSnapshot) -> Rect {
    egui::Panel::top("top_panel")
        .exact_size(HEADER_HEIGHT)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(style::SURFACE))
        .show(ui, |ui| {
            let bar = ui.max_rect();
            let mut content = bar.shrink2(vec2(9.0, 0.0));
            #[cfg(windows)]
            if app.integrated_title_bar {
                content.max.x -= crate::ui::title_bar::BUTTONS_WIDTH;
            }
            let mut row = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(content)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            style::compact_controls(&mut row, 7.0);
            row.spacing_mut().item_spacing.x = 6.0;
            let compact = row.available_width() < 540.0;
            let (mark, _) = row.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
            for (x, h, color) in [
                (-3.5, 6.5, chart::COLOR_DUKASCOPY),
                (3.5, 5.5, chart::COLOR_OANDA),
            ] {
                let c = mark.center() + vec2(x, 0.0);
                row.painter().line_segment(
                    [c - vec2(0.0, h), c + vec2(0.0, h)],
                    Stroke::new(1.5, color),
                );
                row.painter()
                    .rect_filled(Rect::from_center_size(c, vec2(3.5, 6.0)), 0.5, color);
            }
            if !compact {
                row.label(RichText::new("TickScope").font(fonts::heading()));
                row.add_space(4.0);
            }
            if app.is_replay {
                row.label(RichText::new("REPLAY").small().color(style::WARNING));
            }
            let broker = broker_pill(app, &mut row, snapshot, compact);
            let actions_left = row
                .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icon_button(ui, Icon::Tune, "設定", false)
                        .on_hover_text("設定  [S]")
                        .clicked()
                    {
                        app.show_quick_settings = true;
                    }
                    if icon_button(ui, Icon::Pin, "最前面", app.always_on_top)
                        .on_hover_text("常に手前に表示  [T]")
                        .clicked()
                    {
                        app.toggle_always_on_top(ui.ctx());
                    }
                    if app.trade_store.is_some() {
                        ui.add_enabled_ui(app.show_trade_overlay, |ui| {
                            ui.toggle_value(&mut app.show_trade_history, "決済履歴");
                        });
                        ui.toggle_value(&mut app.show_trade_overlay, "取引表示")
                            .on_hover_text("ローソク足に取引を表示  [V]");
                    }
                    if !app.is_replay {
                        mt5_control(app, ui, compact);
                    }
                    ui.cursor().right()
                })
                .inner;
            #[cfg(windows)]
            if app.integrated_title_bar {
                crate::ui::title_bar::paint(ui.ctx(), bar, broker, actions_left);
            }
            #[cfg(not(windows))]
            let _ = actions_left;
            broker
        })
        .inner
}

fn broker_pill(
    app: &mut DashboardApp,
    ui: &mut egui::Ui,
    snapshot: &UiSnapshot,
    compact: bool,
) -> Rect {
    let total = snapshot.broker_overviews.len();
    let live = snapshot
        .broker_overviews
        .iter()
        .filter(|b| {
            b.health.connection == ConnectionState::Connected
                && b.health.data_freshness == FreshnessState::Live
        })
        .count();
    let visible = snapshot
        .broker_overviews
        .iter()
        .filter(|b| app.is_broker_visible(b.broker_id))
        .count();
    let color = if live == 0 {
        style::ERROR
    } else if live == total {
        style::LIVE
    } else {
        style::WARNING
    };
    let open = app.show_broker_overview;
    let status = if live != total && !compact {
        format!("  受信 {live}/{total}")
    } else {
        String::new()
    };
    let dot = status_dot(color);
    let label = format!("{visible}/{total}  ブローカー{status}");
    let pill = ui.add(
        egui::Button::new((dot, label, disclosure(open)))
            .corner_radius(11)
            .selected(open),
    );
    let rect = pill.rect;
    if pill.clicked() {
        app.set_show_broker_overview(!open);
    } else if !open {
        pill.on_hover_ui(|ui| {
            ui.label(format!("チャートに表示  {visible} / {total}社"));
            ui.label(format!("最新の価格を受信中  {live} / {total}社"));
            ui.label("一覧で表示・並び順・強調する業者を変更 [B]");
        });
    }
    rect
}

fn mt5_control(app: &mut DashboardApp, ui: &mut egui::Ui, compact: bool) {
    let summary = app.mt5_target_summary();
    let launching = app.is_mt5_launching();

    if launching || summary.stopped > 0 {
        let left_radius = CornerRadius {
            nw: 6,
            ne: 0,
            sw: 6,
            se: 0,
        };
        let right_radius = CornerRadius {
            nw: 0,
            ne: 6,
            sw: 0,
            se: 6,
        };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;

            let menu_btn = egui::Button::new(disclosure(false))
                .corner_radius(right_radius)
                .min_size(vec2(22.0, style::CONTROL_HEIGHT));
            let (menu_response, menu_inner) =
                egui::containers::menu::MenuButton::from_button(menu_btn)
                    .ui(ui, |ui| mt5_actions(app, ui));
            if menu_inner.is_none() {
                menu_response.on_hover_text("MT5の一括操作メニュー");
            }

            if launching {
                let label = if compact { "MT5…" } else { "MT5起動中…" };
                ui.add_enabled(
                    false,
                    egui::Button::new((
                        Icon::Play.atom(style::TEXT_DISABLED),
                        RichText::new(label).color(style::MUTED),
                    ))
                    .corner_radius(left_radius),
                )
                .on_disabled_hover_text("選択中の未起動MT5を起動しています…");
            } else {
                let label = if compact {
                    format!("MT5 ({})", summary.stopped)
                } else {
                    format!("MT5起動 ({})", summary.stopped)
                };
                let hover_text = app.mt5_launch_hover_text(summary.stopped);
                if ui
                    .add(
                        egui::Button::new((Icon::Play.atom(style::INFO), label))
                            .corner_radius(left_radius),
                    )
                    .on_hover_text(hover_text)
                    .clicked()
                {
                    app.launch_stopped_mt5_targets();
                }
            }
        });
        return;
    }

    if summary.running > 0 {
        let menu = ui.menu_button((status_dot(style::LIVE), "MT5", disclosure(false)), |ui| {
            mt5_actions(app, ui);
        });
        if menu.inner.is_none() {
            menu.response.on_hover_text(format!(
                "対象のMT5はすべて起動中（{}台）\nクリックして一括操作メニューを開く",
                summary.running
            ));
        }
    } else {
        ui.menu_button(("MT5", disclosure(false)), |ui| mt5_actions(app, ui));
    }
}

fn mt5_actions(app: &mut DashboardApp, ui: &mut egui::Ui) {
    ui.set_min_width(185.0);
    let summary = app.mt5_target_summary();
    let launching = app.is_mt5_launching();
    if summary.not_found > 0 {
        ui.weak(format!(
            "一括操作の対象   {} 台（未設定 {}）",
            summary.total, summary.not_found
        ));
    } else {
        ui.weak(format!("一括操作の対象   {} 台", summary.total));
    }
    if ui.button("ブローカー一覧で変更").clicked() {
        app.show_broker_overview = true;
        ui.close();
    }
    ui.separator();

    let can_launch = summary.stopped > 0 && !launching;
    let launch_label = if launching {
        "未起動の端末を起動中…".to_owned()
    } else {
        format!("未起動の端末を起動  ({})", summary.stopped)
    };
    let launch_btn = ui.add_enabled(
        can_launch,
        egui::Button::new(RichText::new(launch_label).color(if can_launch {
            style::INFO
        } else {
            style::TEXT_DISABLED
        })),
    );
    let hover_text = if launching {
        "選択中の未起動MT5を起動しています…".to_owned()
    } else {
        app.mt5_launch_hover_text(summary.stopped)
    };
    if launch_btn
        .on_hover_text(&hover_text)
        .on_disabled_hover_text(hover_text)
        .clicked()
    {
        ui.close();
        app.launch_stopped_mt5_targets();
    }

    let stop_btn = ui.add_enabled(
        summary.running > 0,
        egui::Button::new(
            RichText::new(format!("起動中の端末を終了  ({})", summary.running)).color(
                if summary.running > 0 {
                    style::STATUS_ALERT_SOFT
                } else {
                    style::TEXT_DISABLED
                },
            ),
        ),
    );
    if stop_btn
        .on_hover_ui(|ui| {
            ui.label(format!(
                "選択中の起動中MT5（{}台）をクリーン終了（WM_CLOSE）します",
                summary.running
            ));
        })
        .clicked()
    {
        app.show_mt5_stop_confirm_modal = true;
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::TerminalProcessStatus;
    use crate::ui::test_support::{headless_app, run_headless};
    use std::time::{Duration, Instant};

    fn render_header(
        app: &mut DashboardApp,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let snapshot = UiSnapshot::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1100.0, 750.0))),
            events,
            ..Default::default()
        };
        run_headless(ctx, input, |ui| {
            crate::ui::fonts::setup_fonts(ui.ctx());
            style::configure(ui.ctx());
            render_top_header(app, ui, &snapshot);
        })
    }

    fn header_texts(out: &egui::FullOutput) -> Vec<String> {
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.pos.y < HEADER_HEIGHT => {
                    Some(t.galley.job.text.trim().to_owned())
                }
                _ => None,
            })
            .collect()
    }

    fn all_texts(out: &egui::FullOutput) -> Vec<String> {
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.job.text.trim().to_owned()),
                _ => None,
            })
            .collect()
    }

    fn click(app: &mut DashboardApp, ctx: &egui::Context, pos: egui::Pos2) -> egui::FullOutput {
        for pressed in [true, false] {
            let _ = render_header(
                app,
                ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        render_header(app, ctx, vec![])
    }

    #[test]
    fn mt5_control_adapts_to_target_states() {
        let ctx = egui::Context::default();
        let mut app = headless_app();

        // 1. No targets -> single "MT5" menu button
        let _ = render_header(&mut app, &ctx, vec![]);
        let out = render_header(&mut app, &ctx, vec![]);
        let texts = header_texts(&out);
        assert!(texts.iter().any(|t| t == "MT5"), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("MT5起動")), "{texts:?}");

        // 2. Only NotFound targets -> does not show stale launch button
        app.mt5_launch_targets = vec![1, 2];
        app.terminal_manager
            .set_status_for_test(1, TerminalProcessStatus::NotFound);
        app.terminal_manager
            .set_status_for_test(2, TerminalProcessStatus::NotFound);
        let out = render_header(&mut app, &ctx, vec![]);
        let texts = header_texts(&out);
        assert!(texts.iter().any(|t| t == "MT5"), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("MT5起動")), "{texts:?}");

        // 3. Mix of Stopped (2), Running (1), NotFound (1) -> split button with stopped count (2)
        app.mt5_launch_targets = vec![1, 2, 3, 4];
        app.terminal_manager
            .set_status_for_test(1, TerminalProcessStatus::Stopped);
        app.terminal_manager
            .set_status_for_test(2, TerminalProcessStatus::Stopped);
        app.terminal_manager
            .set_status_for_test(3, TerminalProcessStatus::Running { pid: 100 });
        app.terminal_manager
            .set_status_for_test(4, TerminalProcessStatus::NotFound);
        let _ = render_header(&mut app, &ctx, vec![]);
        let out = render_header(&mut app, &ctx, vec![]);
        let texts = header_texts(&out);
        assert!(texts.iter().any(|t| t == "MT5起動 (2)"), "{texts:?}");

        // Click the right-side disclosure button of the split control to open menu
        let launch_rect = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text.trim() == "MT5起動 (2)" => {
                    Some(Rect::from_min_size(t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("launch button text");
        let disclosure_pos = egui::pos2(launch_rect.right() + 18.0, launch_rect.center().y);
        let menu_out = click(&mut app, &ctx, disclosure_pos);
        let menu_texts = all_texts(&menu_out);
        assert!(
            menu_texts
                .iter()
                .any(|t| t == "一括操作の対象   4 台（未設定 1）"),
            "{menu_texts:?}"
        );
        assert!(
            menu_texts.iter().any(|t| t == "未起動の端末を起動  (2)"),
            "{menu_texts:?}"
        );
        assert!(
            menu_texts.iter().any(|t| t == "起動中の端末を終了  (1)"),
            "{menu_texts:?}"
        );

        // Close menu by clicking elsewhere
        let _ = click(&mut app, &ctx, egui::pos2(10.0, 200.0));

        // 4. Launching cooldown -> shows disabled "MT5起動中…" while keeping split dropdown
        app.mt5_launch_cooldown_until = Some(Instant::now() + Duration::from_secs(5));
        assert!(app.is_mt5_launching());
        assert_eq!(app.launch_stopped_mt5_targets(), 0);
        let out = render_header(&mut app, &ctx, vec![]);
        let texts = header_texts(&out);
        assert!(texts.iter().any(|t| t == "MT5起動中…"), "{texts:?}");

        // 5. All launchable targets running after cooldown expires -> single "MT5" with LIVE dot
        app.mt5_launch_cooldown_until = None;
        app.terminal_manager
            .set_status_for_test(1, TerminalProcessStatus::Running { pid: 101 });
        app.terminal_manager
            .set_status_for_test(2, TerminalProcessStatus::Running { pid: 102 });
        let _ = render_header(&mut app, &ctx, vec![]);
        let out = render_header(&mut app, &ctx, vec![]);
        let texts = header_texts(&out);
        assert!(texts.iter().any(|t| t == "MT5"), "{texts:?}");
        assert!(!texts.iter().any(|t| t.contains("MT5起動")), "{texts:?}");
        let mt5_rect = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t)
                    if t.pos.y < HEADER_HEIGHT && t.galley.job.text.trim() == "MT5" =>
                {
                    Some(Rect::from_min_size(t.pos, t.galley.size()))
                }
                _ => None,
            })
            .expect("MT5 menu label");
        let has_live_dot = out.shapes.iter().any(|s| match &s.shape {
            egui::Shape::Circle(c) => {
                c.fill == style::LIVE
                    && c.center.y < HEADER_HEIGHT
                    && c.center.x < mt5_rect.left()
                    && mt5_rect.left() - c.center.x < 24.0
            }
            _ => false,
        });
        assert!(has_live_dot, "expected LIVE status dot next to MT5 label");
    }
}
