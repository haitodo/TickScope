//! View-specific controls shared by the upper and lower chart panes.
use super::controls::{primary_button, segment, segments, Icon};
use super::DashboardApp;
use crate::core::models::UiSnapshot;
use crate::ui::chart::{BottomMetric, ChartXAxisMode};
use crate::ui::settings::{
    CandleFollowCriteria, CandlePriceMode, CandlePriceScaleMode, VALID_CANDLE_BAR_WIDTHS,
    VALID_CANDLE_FIXED_PIPS, VALID_TICK_CANDLE_BAR_WIDTHS,
};
use crate::ui::shared::broker_name;
use crate::ui::style;
use egui::{vec2, Align, ComboBox, Layout, RichText, Ui};

pub fn top(app: &mut DashboardApp, ui: &mut Ui, snapshot: &UiSnapshot) {
    let compact = ui.available_width() < 910.0;
    let narrow = ui.available_width() < 735.0;
    segments(ui, |ui| {
        if chart_tab(ui, "ローソク足", app.show_candle_context, Icon::Candles).clicked() {
            app.show_candle_context = true;
        }
        if chart_tab(ui, "Quote Path", !app.show_candle_context, Icon::Path).clicked() {
            app.show_candle_context = false;
        }
    });

    if !app.show_candle_context {
        axis_controls(ui, &mut app.top_x_axis_mode);
        return;
    }

    if narrow {
        ui.menu_button(
            format!(
                "{}秒  {}",
                app.selected_timeframe_ms / 1000,
                app.candle_price_mode.label()
            ),
            |ui| {
                candle_modes(app, ui);
            },
        );
    } else {
        candle_modes(app, ui);
    }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let on = app.candle_show_current_price;
        if price_toggle(ui, on) {
            app.set_candle_show_current_price(!on);
        }
        let source = app
            .candle_price_line_broker
            .unwrap_or(app.selected_broker_a);
        let name = broker_name(&snapshot.broker_overviews, source, "業者");
        ComboBox::from_id_salt("line_source")
            .width(if compact { 72.0 } else { 98.0 })
            .truncate()
            .selected_text(RichText::new(name).color(if on { style::TEXT } else { style::MUTED }))
            .show_ui(ui, |ui| {
                ui.weak("現在値ラインの参照先");
                for broker in &snapshot.broker_overviews {
                    if ui
                        .selectable_label(source == broker.broker_id, &broker.name)
                        .clicked()
                    {
                        app.set_candle_price_line_broker(Some(broker.broker_id));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(format!("現在値ラインの参照先  {name}"));
        scale_control(ui, app);
        if !compact {
            ui.label(RichText::new("値幅").size(12.0).color(style::MUTED));
        }
        if let Some(width) = bar_width(ui, app.candle_bar_width, &VALID_CANDLE_BAR_WIDTHS) {
            app.set_candle_bar_width(width);
        }
        if !compact {
            ui.label(RichText::new("足幅").size(12.0).color(style::MUTED));
        }
    });
}

pub fn bottom(app: &mut DashboardApp, ui: &mut Ui) {
    segments(ui, |ui| {
        for (metric, name, shortcut) in [
            (BottomMetric::QuotePath, "Quote Path", "気配値の推移  [1]"),
            (
                BottomMetric::TickCandle,
                "Tick Candle",
                "0.2 pip 単位のティック足  [2]",
            ),
        ] {
            if chart_tab(
                ui,
                name,
                app.bottom_metric == metric,
                if metric == BottomMetric::TickCandle {
                    Icon::Bars
                } else {
                    Icon::Path
                },
            )
            .on_hover_text(shortcut)
            .clicked()
            {
                app.set_bottom_metric(metric);
            }
        }
    });
    match app.bottom_metric {
        BottomMetric::QuotePath => axis_controls(ui, &mut app.bottom_x_axis_mode),
        BottomMetric::TickCandle => {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if price_toggle(ui, app.tick_candle_show_current_price) {
                    app.set_tick_candle_show_current_price(!app.tick_candle_show_current_price);
                }
                if let Some(width) =
                    bar_width(ui, app.tick_candle_bar_width, &VALID_TICK_CANDLE_BAR_WIDTHS)
                {
                    app.set_tick_candle_bar_width(width);
                }
                ui.label(RichText::new("足幅").size(12.0).color(style::MUTED));
            });
        }
    }
}

fn candle_modes(app: &mut DashboardApp, ui: &mut Ui) {
    segments(ui, |ui| {
        for (ms, label) in [
            (1000, "1秒"),
            (5000, "5秒"),
            (10000, "10秒"),
            (60000, "1分"),
        ] {
            if segment(ui, label, app.selected_timeframe_ms == ms, true).clicked() {
                app.selected_timeframe_ms = ms;
            }
        }
    });
    segments(ui, |ui| {
        for mode in [CandlePriceMode::Bid, CandlePriceMode::Mid] {
            if segment(ui, mode.label(), app.candle_price_mode == mode, false)
                .on_hover_text(if mode == CandlePriceMode::Bid {
                    "売値"
                } else {
                    "仲値（Bid と Ask の平均）"
                })
                .clicked()
            {
                app.set_candle_price_mode(mode);
            }
        }
    });
}

fn chart_tab(ui: &mut Ui, title: &str, active: bool, icon: Icon) -> egui::Response {
    let response = segment(ui, &format!("       {title}  "), active, false);
    icon.paint(
        ui.painter(),
        response.rect.left_center() + vec2(ui.spacing().button_padding.x + 7.0, 0.0),
        if active { style::TEXT } else { style::MUTED },
    );
    response
}

fn price_toggle(ui: &mut Ui, on: bool) -> bool {
    ui.add(primary_button("現在値線", on).min_size(vec2(62.0, 22.0)))
        .on_hover_text("現在値ラインと価格ラベルを切り替え")
        .clicked()
}

fn axis_controls(ui: &mut Ui, mode: &mut ChartXAxisMode) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        segments(ui, |ui| {
            for (value, label) in [
                (ChartXAxisMode::TickCount, "ティック数"),
                (ChartXAxisMode::ReceiveTime, "受信時間"),
            ] {
                if segment(ui, label, *mode == value, true).clicked() {
                    *mode = value;
                }
            }
        });
        ui.weak("横軸");
    });
}

fn bar_width(ui: &mut Ui, current: f32, widths: &[f32]) -> Option<f32> {
    let mut result = None;
    ComboBox::from_id_salt("bar_width")
        .width(72.0)
        .selected_text(format!("{current} px"))
        .show_ui(ui, |ui| {
            for &width in widths {
                if ui
                    .selectable_label((current - width).abs() < 1e-4, format!("{width} px"))
                    .clicked()
                {
                    result = Some(width);
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text("ローソク足の幅");
    result
}

fn scale_control(ui: &mut Ui, app: &mut DashboardApp) {
    let label = match app.candle_price_scale {
        CandlePriceScaleMode::Auto => "自動".to_owned(),
        CandlePriceScaleMode::Fixed(pips) => format!("{pips} p"),
    };
    ComboBox::from_id_salt("price_scale")
        .width(72.0)
        .selected_text(label)
        .show_ui(ui, |ui| {
            ui.weak("値幅");
            if ui
                .selectable_label(app.candle_price_scale == CandlePriceScaleMode::Auto, "自動")
                .clicked()
            {
                app.set_candle_price_scale(CandlePriceScaleMode::Auto);
                ui.close();
            }
            for pips in VALID_CANDLE_FIXED_PIPS {
                let mode = CandlePriceScaleMode::Fixed(pips);
                if ui
                    .selectable_label(app.candle_price_scale == mode, mode.label())
                    .clicked()
                {
                    app.set_candle_price_scale(mode);
                    ui.close();
                }
            }
            if matches!(app.candle_price_scale, CandlePriceScaleMode::Fixed(_)) {
                ui.separator();
                ui.weak("固定時の追従基準");
                for (mode, label) in [
                    (CandleFollowCriteria::Median, "中央値"),
                    (CandleFollowCriteria::MarginEdge, "余白の端"),
                ] {
                    if ui
                        .selectable_label(app.candle_follow_criteria == mode, label)
                        .clicked()
                    {
                        app.set_candle_follow_criteria(mode);
                        ui.close();
                    }
                }
            }
        })
        .response
        .on_hover_text("縦軸の値幅と追従基準");
}
