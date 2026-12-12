use super::controls::{disclosure, icon_button, Icon};
use super::DashboardApp;
use crate::core::models::UiSnapshot;
use crate::core::types::{ConnectionState, FreshnessState};
use crate::ui::{chart, fonts, style};
use egui::{vec2, Rect, RichText, Stroke};

const HEADER_HEIGHT: f32 = 32.0;

pub fn render_top_header(app: &mut DashboardApp, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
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
                            let label = fonts::button("決済履歴", app.show_trade_history);
                            ui.toggle_value(&mut app.show_trade_history, label);
                        });
                        let label = fonts::button("取引表示", app.show_trade_overlay);
                        ui.toggle_value(&mut app.show_trade_overlay, label)
                            .on_hover_text("ローソク足に取引を表示  [V]");
                    }
                    if !app.is_replay {
                        ui.menu_button(("MT5", disclosure(false)), |ui| mt5_actions(app, ui));
                    }
                    ui.cursor().right()
                })
                .inner;
            #[cfg(windows)]
            if app.integrated_title_bar {
                crate::ui::title_bar::paint(ui.ctx(), bar, broker, actions_left);
            }
            #[cfg(not(windows))]
            let _ = (broker, actions_left);
        });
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
    let dot = egui::Atom::paint(vec2(8.0, 8.0), move |ui, args| {
        ui.painter().circle_filled(args.rect.center(), 4.0, color);
    });
    let label = fonts::button(format!("{visible}/{total}  ブローカー{status}"), open);
    let pill = ui.add(
        egui::Button::new((dot, label, disclosure(open)))
            .corner_radius(11)
            .selected(open),
    );
    let rect = pill.rect;
    if pill
        .on_hover_ui(|ui| {
            ui.label(format!("チャートに表示  {visible} / {total}社"));
            ui.label(format!("最新の価格を受信中  {live} / {total}社"));
            ui.label("一覧で表示・並び順・強調する業者を変更 [B]");
        })
        .clicked()
    {
        app.show_broker_overview = !app.show_broker_overview;
    }
    rect
}

fn mt5_actions(app: &mut DashboardApp, ui: &mut egui::Ui) {
    ui.set_min_width(185.0);
    ui.weak(format!(
        "一括操作の対象   {} 台",
        app.mt5_launch_targets.len()
    ));
    if ui.button("ブローカー一覧で変更").clicked() {
        app.show_broker_overview = true;
        ui.close();
    }
    ui.separator();
    let running_count = app
        .mt5_launch_targets
        .iter()
        .filter(|&&id| app.terminal_manager.get_status(id).is_running())
        .count();
    let stopped_count = app.mt5_launch_targets.len().saturating_sub(running_count);

    let launch_btn = ui.add_enabled(
        stopped_count > 0,
        egui::Button::new(
            RichText::new(format!("未起動の端末を起動  ({stopped_count})"))
                .color(if stopped_count > 0 {
                    crate::ui::style::INFO
                } else {
                    crate::ui::style::TEXT_DISABLED
                })
                .font(fonts::emphasis()),
        ),
    );
    let mt5_minimized = app.mt5_minimized;
    let normal_broker_name = app.mt5_non_minimized_broker.and_then(|id| {
        app.broker_configs
            .iter()
            .find(|b| b.id == id)
            .map(|b| b.name.as_str())
    });
    let launch_clicked = launch_btn
        .on_hover_ui(|ui| {
            let hover_text = match normal_broker_name {
                Some(name) => format!(
                    "選択中の未起動MT5（{}台）を一括起動します（「{}」は最大表示、他は最小化: {}）",
                    stopped_count,
                    name,
                    if mt5_minimized { "オン" } else { "オフ" }
                ),
                None => format!(
                    "選択中の未起動MT5（{}台）を一括起動します（最小化: {}）",
                    stopped_count,
                    if mt5_minimized { "オン" } else { "オフ" }
                ),
            };
            ui.label(hover_text);
        })
        .clicked();

    if launch_clicked {
        ui.close();
        let stopped_targets: Vec<crate::core::types::BrokerId> = app
            .mt5_launch_targets
            .iter()
            .copied()
            .filter(|&id| !app.terminal_manager.get_status(id).is_running())
            .collect();
        let minimized = app.mt5_minimized;
        let normal_id = app.mt5_non_minimized_broker;
        app.terminal_manager.launch_multiple_with_normal_on_monitor(
            &stopped_targets,
            normal_id,
            minimized,
            &app.mt5_display_monitor,
        );
        app.terminal_manager
            .request_async_refresh(&app.broker_configs, &app.discovered_terminals);
    }

    let stop_btn = ui.add_enabled(
        running_count > 0,
        egui::Button::new(
            RichText::new(format!("起動中の端末を終了  ({running_count})"))
                .color(if running_count > 0 {
                    crate::ui::style::STATUS_ALERT_SOFT
                } else {
                    crate::ui::style::TEXT_DISABLED
                })
                .font(fonts::emphasis()),
        ),
    );
    if stop_btn
        .on_hover_ui(|ui| {
            ui.label(format!(
                "選択中の起動中MT5（{running_count}台）をクリーン終了（WM_CLOSE）します"
            ));
        })
        .clicked()
    {
        app.show_mt5_stop_confirm_modal = true;
        ui.close();
    }
}
