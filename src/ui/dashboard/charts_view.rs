//! Two independently controlled charts with a resizable split.

use super::{quick_settings, toolbar, DashboardApp};
use crate::core::models::UiSnapshot;
use crate::ui::chart::{
    chart_hover_pos, chart_plot_rect, draw_chart_clock_badge,
    draw_realtime_quote_path_chart_with_visibility, draw_tick_candle_view, paint_candlesticks,
    resolve_chart_offset_ms, BottomMetric, CHART_HEADER_HEIGHT,
};
use crate::ui::settings::{default_chart_split, CandlePriceMode};
use crate::ui::shared::broker_name;
use crate::ui::style;
use egui::{vec2, Rect, Ui};

const TOOLBAR_HEIGHT: f32 = 34.0;
const SPLIT_GAP: f32 = 6.0;

fn split_charts(ui: &mut Ui, app: &mut DashboardApp) -> (Rect, Rect) {
    let bounds = ui.available_rect_before_wrap();
    let height = (bounds.height() - SPLIT_GAP - 2.0 * TOOLBAR_HEIGHT).max(1.0);
    let id = ui.make_persistent_id("chart_split");
    let mut split = app.chart_split;
    let min_chart = (height * 0.5).min(112.0);
    let divider = |ratio: f32| {
        let y =
            bounds.top() + TOOLBAR_HEIGHT + (height * ratio).clamp(min_chart, height - min_chart);
        Rect::from_min_size(
            egui::pos2(bounds.left(), y.round()),
            vec2(bounds.width(), SPLIT_GAP),
        )
    };
    let handle = ui
        .interact(
            divider(split).expand2(vec2(0.0, 2.0)),
            id,
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::ResizeVertical)
        .on_hover_text("ドラッグで上下の高さを調整・ダブルクリックで元に戻す");
    if handle.double_clicked() {
        split = default_chart_split();
    } else if let Some(pos) = handle.interact_pointer_pos().filter(|_| handle.dragged()) {
        split = ((pos.y - bounds.top() - TOOLBAR_HEIGHT - SPLIT_GAP * 0.5) / height)
            .clamp(min_chart / height, 1.0 - min_chart / height);
    }
    if (app.chart_split - split).abs() > f32::EPSILON {
        app.chart_split = split;
        app.state_dirty = true;
    }
    let gap = divider(split);
    let color = if handle.hovered() || handle.dragged() {
        style::ACCENT
    } else {
        style::BORDER
    };
    ui.painter().rect_filled(
        Rect::from_center_size(gap.center(), vec2(40.0, 3.0)),
        2.0,
        color,
    );
    (
        Rect::from_min_max(bounds.min, gap.right_top()),
        Rect::from_min_max(gap.left_bottom(), bounds.max),
    )
}

fn chart_pane(ui: &mut Ui, id: &str, pane: Rect, controls: impl FnOnce(&mut Ui)) -> Rect {
    let mut bar = pane;
    bar.set_height(TOOLBAR_HEIGHT);
    let plot = Rect::from_min_max(
        bar.left_bottom() + vec2(4.0, 0.0),
        pane.max - vec2(4.0, 4.0),
    );
    // Paint only the surrounding toolbar and 4pt border strips instead of filling the entire
    // pane behind `plot` (which immediately paints its own opaque chart background). This
    // eliminates a full-screen alpha-blended overdraw pass on 4K/high-DPI displays.
    let inner_top = (bar.bottom() + 4.0).min(pane.bottom());
    let inner_bottom = (plot.bottom() - 4.0).max(inner_top);
    let painter = ui.painter();
    painter.rect_filled(
        Rect::from_min_max(pane.min, egui::pos2(pane.right(), inner_top)),
        egui::CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        style::SURFACE,
    );
    if inner_bottom < pane.bottom() {
        painter.rect_filled(
            Rect::from_min_max(egui::pos2(pane.left(), inner_bottom), pane.max),
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: 8,
                se: 8,
            },
            style::SURFACE,
        );
    }
    if inner_bottom > inner_top {
        let left_w = (plot.left() + 4.0).min(pane.right());
        if left_w > pane.left() {
            painter.rect_filled(
                Rect::from_min_max(
                    egui::pos2(pane.left(), inner_top),
                    egui::pos2(left_w, inner_bottom),
                ),
                0.0,
                style::SURFACE,
            );
        }
        let right_x = (plot.right() - 4.0).max(pane.left());
        if pane.right() > right_x {
            painter.rect_filled(
                Rect::from_min_max(
                    egui::pos2(right_x, inner_top),
                    egui::pos2(pane.right(), inner_bottom),
                ),
                0.0,
                style::SURFACE,
            );
        }
    }
    painter.rect_stroke(
        pane,
        8.0,
        egui::Stroke::new(1.0, style::DIVIDER),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        plot,
        6.0,
        egui::Stroke::new(1.0, style::DIVIDER),
        egui::StrokeKind::Outside,
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(bar.shrink2(vec2(6.0, 3.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let compact = bar.width() < 880.0;
    row.spacing_mut().item_spacing.x = if compact { 4.0 } else { 7.0 };
    style::compact_controls(&mut row, if compact { 4.0 } else { 6.0 });
    controls(&mut row);
    plot
}

pub fn render_charts_view(app: &mut DashboardApp, ui: &mut Ui, snapshot: &UiSnapshot) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(egui::Color32::TRANSPARENT)
                .inner_margin(3),
        )
        .show(ui, |ui| {
            let (upper, lower) = split_charts(ui, app);
            let candle_rect = chart_pane(ui, "upper", upper, |ui| toolbar::top(app, ui, snapshot));
            let bottom_rect = chart_pane(ui, "lower", lower, |ui| toolbar::bottom(app, ui));
            let refreshed = app.refresh_snapshot_if_demand_changed();
            let snapshot: &UiSnapshot = refreshed.as_deref().unwrap_or(snapshot);
            let visible_broker_ids = app.visible_broker_ids(&snapshot.broker_overviews);
            let painter = ui.painter_at(candle_rect);

            if app.show_candle_context {
                let candle_view = match app.candle_price_mode {
                    CandlePriceMode::Bid => snapshot
                        .candle_views
                        .get(&app.selected_timeframe_ms)
                        .or(snapshot.active_candles.as_ref()),
                    CandlePriceMode::Mid => {
                        snapshot.mid_candle_views.get(&app.selected_timeframe_ms)
                    }
                };
                let fallback_price = snapshot
                    .consensus
                    .as_ref()
                    .and_then(|c| c.consensus_mid)
                    .or_else(|| {
                        snapshot
                            .broker_overviews
                            .iter()
                            .find_map(|b| b.latest_quote.as_ref().map(|q| q.mid))
                    });
                let show_trade_overlay = app.show_trade_overlay;
                let show_trade_history = app.show_trade_history;
                let trade_guard = if show_trade_overlay {
                    app.trade_store.as_ref().map(|s| s.read())
                } else {
                    None
                };
                let trade_slices = trade_guard.as_ref().map(|g| {
                    let history_slice: &[crate::core::models::ReplayTrade] = if show_trade_history {
                        g.history.as_slice()
                    } else {
                        &[]
                    };
                    (
                        g.open_positions.as_slice(),
                        history_slice,
                        g.time_stop_seconds,
                    )
                });

                let price_line_broker = app
                    .candle_price_line_broker
                    .unwrap_or(app.selected_broker_a);
                let clicked = paint_candlesticks(
                    Some(&mut *ui),
                    &painter,
                    candle_rect,
                    candle_view,
                    &visible_broker_ids,
                    &app.broker_order,
                    &snapshot.broker_overviews,
                    app.candle_bar_width,
                    app.candle_price_scale,
                    app.candle_follow_criteria,
                    app.pip_size,
                    &mut app.candle_chart_anchor,
                    &mut app.candle_margin_edge_latch,
                    fallback_price,
                    app.chart_max_quote_age_ms,
                    snapshot.built_mono_ns,
                    app.candle_price_mode.price_mode(),
                    &app.theme,
                    trade_slices,
                    Some(price_line_broker),
                    app.candle_show_current_price,
                    snapshot.display_now_utc,
                    app.is_replay,
                    &mut app.chart_timezone,
                );
                drop(trade_guard);
                if let Some(id) = clicked {
                    app.set_broker_visible(
                        id,
                        !app.is_broker_visible(id),
                        &snapshot.broker_overviews,
                    );
                }
            } else {
                draw_realtime_quote_path_chart_with_visibility(
                    &painter,
                    candle_rect,
                    &snapshot.realtime_quote_points,
                    &snapshot.broker_overviews,
                    Some(&visible_broker_ids),
                    app.selected_pair(),
                    app.top_x_axis_mode,
                    snapshot.built_mono_ns,
                    app.visible_seconds,
                    app.visible_ticks,
                    app.pip_size,
                    5.0,
                    0.4,
                    &mut app.chart_anchor,
                    &app.theme,
                );
                draw_chart_clock_badge(
                    Some(&mut *ui),
                    &painter,
                    chart_plot_rect(candle_rect, CHART_HEADER_HEIGHT),
                    candle_rect,
                    snapshot.display_now_utc,
                    app.is_replay,
                    &mut app.chart_timezone,
                    app.selected_broker_a,
                    &snapshot.broker_overviews,
                );
            }

            let bottom_painter = ui.painter_at(bottom_rect);
            match app.bottom_metric {
                BottomMetric::QuotePath => {
                    draw_realtime_quote_path_chart_with_visibility(
                        &bottom_painter,
                        bottom_rect,
                        &snapshot.realtime_quote_points,
                        &snapshot.broker_overviews,
                        Some(&visible_broker_ids),
                        app.selected_pair(),
                        app.bottom_x_axis_mode,
                        snapshot.built_mono_ns,
                        app.visible_seconds,
                        app.visible_ticks,
                        app.pip_size,
                        5.0,
                        0.4,
                        &mut app.bottom_chart_anchor,
                        &app.theme,
                    );
                }
                BottomMetric::TickCandle => {
                    let source = app.selected_broker_a;
                    let name = broker_name(&snapshot.broker_overviews, source, "A");
                    let candles = snapshot
                        .tick_candles
                        .get(&source)
                        .map(Vec::as_slice)
                        .unwrap_or_default();
                    let pointer_pos = chart_hover_pos(ui, bottom_rect);
                    let (offset_ms, _) = resolve_chart_offset_ms(
                        app.chart_timezone,
                        app.is_replay,
                        source,
                        &snapshot.broker_overviews,
                    );
                    draw_tick_candle_view(
                        &bottom_painter,
                        bottom_rect,
                        candles,
                        name,
                        offset_ms / 1000,
                        app.pip_size,
                        app.tick_candle_bar_width,
                        app.tick_candle_show_current_price,
                        &app.theme,
                        pointer_pos,
                    );
                }
            }

            // Quick Settings Popover
            quick_settings::render_quick_settings(app, ui.ctx(), snapshot);

            // Debug Overlay
            if app.show_debug_overlay {
                egui::Window::new("診断情報")
                    .open(&mut app.show_debug_overlay)
                    .default_size([400.0, 250.0])
                    .show(ui.ctx(), |ui| {
                        ui.label(format!("Snapshot Rev: {}", snapshot.snapshot_revision));
                        ui.label(format!("Projection Rev: {}", snapshot.projection_revision));
                        ui.label(format!(
                            "Watermark ns: {}",
                            snapshot.processed_watermark_ns.0
                        ));
                        ui.label(format!("Display UTC: {}", snapshot.display_now_utc.0));
                        ui.separator();
                        if app.diagnostics.is_some() {
                            ui.label(
                                "Detailed one-second summaries are saved under data/diagnostics.",
                            );
                        }
                        ui.label("Recent Diagnostics:");
                        for d in snapshot.diagnostics.iter().rev().take(10) {
                            ui.label(format!("[{}] {}: {}", d.severity as u8, d.code, d.message));
                        }
                    });
            }
        });
}
