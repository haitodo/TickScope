use super::common::{
    caption_left, chart_plot_rect, draw_chart_clock_badge, footer_y, legend_text, minute_width,
    price_decimals_for_pip, price_label_y, resolve_chart_offset_ms, PRICE_AXIS_WIDTH, STRIP_HEIGHT,
};
use super::scale::{
    append_clip_marker_to_mesh, extract_valid_quote_candidates_for_mode,
    resolve_candle_follow_scale, FollowStatusInfo, MarginEdgeLatchSide,
};
use super::theme::{broker_color_for_name, dim_candle_color, ChartTheme};
use crate::core::models::{BrokerOverview, CandleView, Ohlc, PriceMode, ReplayTrade, SlotState};
use crate::core::types::{BrokerId, MonoNs, UtcMs};
use crate::ui::fonts;
use crate::ui::settings::{CandleFollowCriteria, CandlePriceScaleMode, ChartTimeZone};
use crate::ui::shared::broker_name;
use egui::{Color32, Pos2, Rect, Stroke};
use std::cell::RefCell;
use std::sync::Arc;

const STATIC_CANDLE_CACHE_SLOTS: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
struct StaticCandleCacheKey {
    plot_min_bits: [u32; 2],
    plot_max_bits: [u32; 2],
    ppp_bits: u32,
    chart_min_bits: u64,
    chart_max_bits: u64,
    bar_width_bits: u32,
    period_ms: i64,
    chart_offset_ms: i64,
    time_width_bits: u32,
    start_idx: usize,
    static_end_idx: usize,
    total_slots: usize,
    broker_count: usize,
    content_hash: u64,
}

#[derive(Clone)]
struct StaticCandleCacheEntry {
    key: StaticCandleCacheKey,
    plot_mesh: Arc<egui::Mesh>,
    clip_mesh: Option<Arc<egui::Mesh>>,
    time_captions: Arc<Vec<(f32, u8, u8)>>,
}

thread_local! {
    static STATIC_CANDLE_CACHE: RefCell<Vec<StaticCandleCacheEntry>> =
        RefCell::new(Vec::with_capacity(STATIC_CANDLE_CACHE_SLOTS));
}

#[inline]
fn fnv_mix(mut hash: u64, val: u64) -> u64 {
    hash ^= val;
    hash.wrapping_mul(0x0000_0100_0000_01B3)
}

#[inline]
fn snap_1pt_band(center: f32, ppp: f32) -> (f32, f32) {
    let px = 1.0 / ppp;
    let start = ((center - 0.5) * ppp).round() / ppp;
    let span = ((1.0 * ppp).round() / ppp).max(px);
    (start, start + span)
}

/// Multiple broker Candlestick Chart (RFC §84, §85, §86, §87)
/// Distinguishes brokers by identity colors and distinguish up/down bars
/// by brightness so colors do not imply buy or sell semantics.
pub fn draw_candlestick_chart_multi(
    painter: &egui::Painter,
    rect: Rect,
    candle_view: Option<&CandleView>,
    broker_overviews: &[BrokerOverview],
    bar_width: f32,
    scale_mode: CandlePriceScaleMode,
    follow_criteria: CandleFollowCriteria,
    pip_size: f64,
    chart_anchor: &mut Option<f64>,
    margin_edge_latch: &mut Option<MarginEdgeLatchSide>,
    fallback_price: Option<f64>,
    chart_max_quote_age_ms: u64,
    now_mono: MonoNs,
    theme: &ChartTheme,
) {
    draw_candlestick_chart_multi_with_mode(
        painter,
        rect,
        candle_view,
        broker_overviews,
        bar_width,
        scale_mode,
        follow_criteria,
        pip_size,
        chart_anchor,
        margin_edge_latch,
        fallback_price,
        chart_max_quote_age_ms,
        now_mono,
        PriceMode::Bid,
        theme,
    );
}

pub fn draw_candlestick_chart_multi_with_mode(
    painter: &egui::Painter,
    rect: Rect,
    candle_view: Option<&CandleView>,
    broker_overviews: &[BrokerOverview],
    bar_width: f32,
    scale_mode: CandlePriceScaleMode,
    follow_criteria: CandleFollowCriteria,
    pip_size: f64,
    chart_anchor: &mut Option<f64>,
    margin_edge_latch: &mut Option<MarginEdgeLatchSide>,
    fallback_price: Option<f64>,
    chart_max_quote_age_ms: u64,
    now_mono: MonoNs,
    price_mode: PriceMode,
    theme: &ChartTheme,
) {
    let mut broker_ids: Vec<BrokerId> = broker_overviews.iter().map(|b| b.broker_id).collect();
    if broker_ids.is_empty() {
        if let Some(view) = candle_view {
            broker_ids = view.slots_by_broker.keys().copied().collect();
            broker_ids.sort_unstable();
        }
    }
    draw_candlestick_chart_for_brokers(
        painter,
        rect,
        candle_view,
        &broker_ids,
        broker_overviews,
        bar_width,
        scale_mode,
        follow_criteria,
        pip_size,
        chart_anchor,
        margin_edge_latch,
        fallback_price,
        chart_max_quote_age_ms,
        now_mono,
        price_mode,
        theme,
    );
}

pub fn draw_candlestick_chart_for_brokers(
    painter: &egui::Painter,
    rect: Rect,
    candle_view: Option<&CandleView>,
    broker_ids: &[BrokerId],
    broker_overviews: &[BrokerOverview],
    bar_width: f32,
    scale_mode: CandlePriceScaleMode,
    follow_criteria: CandleFollowCriteria,
    pip_size: f64,
    chart_anchor: &mut Option<f64>,
    margin_edge_latch: &mut Option<MarginEdgeLatchSide>,
    fallback_price: Option<f64>,
    chart_max_quote_age_ms: u64,
    now_mono: MonoNs,
    price_mode: PriceMode,
    theme: &ChartTheme,
) {
    draw_candlestick_chart_for_brokers_with_trades(
        painter,
        rect,
        candle_view,
        broker_ids,
        broker_overviews,
        bar_width,
        scale_mode,
        follow_criteria,
        pip_size,
        chart_anchor,
        margin_edge_latch,
        fallback_price,
        chart_max_quote_age_ms,
        now_mono,
        price_mode,
        theme,
        None,
    );
}

pub fn draw_candlestick_chart_for_brokers_with_trades(
    painter: &egui::Painter,
    rect: Rect,
    candle_view: Option<&CandleView>,
    broker_ids: &[BrokerId],
    broker_overviews: &[BrokerOverview],
    bar_width: f32,
    scale_mode: CandlePriceScaleMode,
    follow_criteria: CandleFollowCriteria,
    pip_size: f64,
    chart_anchor: &mut Option<f64>,
    margin_edge_latch: &mut Option<MarginEdgeLatchSide>,
    fallback_price: Option<f64>,
    chart_max_quote_age_ms: u64,
    now_mono: MonoNs,
    price_mode: PriceMode,
    theme: &ChartTheme,
    trade_items: Option<(&[ReplayTrade], &[ReplayTrade], u32)>,
) {
    paint_candlesticks(
        None,
        painter,
        rect,
        candle_view,
        broker_ids,
        broker_ids,
        broker_overviews,
        bar_width,
        scale_mode,
        follow_criteria,
        pip_size,
        chart_anchor,
        margin_edge_latch,
        fallback_price,
        chart_max_quote_age_ms,
        now_mono,
        price_mode,
        theme,
        trade_items,
        None,
        false,
        UtcMs::ZERO,
        false,
        &mut ChartTimeZone::default(),
    );
}

pub fn draw_candlestick_chart_for_brokers_with_trades_interactive(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    candle_view: Option<&CandleView>,
    broker_ids: &[BrokerId],
    broker_overviews: &[BrokerOverview],
    bar_width: f32,
    scale_mode: CandlePriceScaleMode,
    follow_criteria: CandleFollowCriteria,
    pip_size: f64,
    chart_anchor: &mut Option<f64>,
    margin_edge_latch: &mut Option<MarginEdgeLatchSide>,
    fallback_price: Option<f64>,
    chart_max_quote_age_ms: u64,
    now_mono: MonoNs,
    price_mode: PriceMode,
    theme: &ChartTheme,
    trade_items: Option<(&[ReplayTrade], &[ReplayTrade], u32)>,
    selected_broker: Option<BrokerId>,
    show_current_price: bool,
    display_now_utc: UtcMs,
    is_replay: bool,
    chart_timezone: &mut ChartTimeZone,
) {
    paint_candlesticks(
        Some(ui),
        painter,
        rect,
        candle_view,
        broker_ids,
        broker_ids,
        broker_overviews,
        bar_width,
        scale_mode,
        follow_criteria,
        pip_size,
        chart_anchor,
        margin_edge_latch,
        fallback_price,
        chart_max_quote_age_ms,
        now_mono,
        price_mode,
        theme,
        trade_items,
        selected_broker,
        show_current_price,
        display_now_utc,
        is_replay,
        chart_timezone,
    );
}

/// Keep legend entries in their configured slots even when some plots are hidden.
pub(crate) fn paint_candlesticks(
    mut ui: Option<&mut egui::Ui>,
    painter: &egui::Painter,
    rect: Rect,
    candle_view: Option<&CandleView>,
    broker_ids: &[BrokerId],
    legend_ids: &[BrokerId],
    broker_overviews: &[BrokerOverview],
    bar_width: f32,
    scale_mode: CandlePriceScaleMode,
    follow_criteria: CandleFollowCriteria,
    pip_size: f64,
    chart_anchor: &mut Option<f64>,
    margin_edge_latch: &mut Option<MarginEdgeLatchSide>,
    fallback_price: Option<f64>,
    chart_max_quote_age_ms: u64,
    now_mono: MonoNs,
    price_mode: PriceMode,
    theme: &ChartTheme,
    trade_items: Option<(&[ReplayTrade], &[ReplayTrade], u32)>,
    selected_broker: Option<BrokerId>,
    show_current_price: bool,
    display_now_utc: UtcMs,
    is_replay: bool,
    chart_timezone: &mut ChartTimeZone,
) -> Option<BrokerId> {
    painter.rect_filled(rect, 4.0, theme.bg_color);
    super::common::info_strip(painter, rect);
    let mut legend = rect;
    if matches!(scale_mode, CandlePriceScaleMode::Fixed(_)) {
        legend.max.x -= 260.0;
    }
    let entries = legend_ids.iter().copied().enumerate().map(|(index, id)| {
        let name = crate::ui::shared::broker_name(broker_overviews, id, "Broker");
        let color = broker_color_for_name(
            theme,
            Some(name),
            crate::ui::shared::broker_index(broker_overviews, id, index),
        );
        let opacity = if broker_ids.contains(&id) { 1.0 } else { 0.4 };
        (
            id,
            color.gamma_multiply(opacity),
            legend_text(
                format!("{name} [{id}]"),
                "",
                "",
                crate::ui::style::TEXT.gamma_multiply(opacity),
            ),
        )
    });
    let (clicked, header_height) =
        super::common::draw_legend(painter, legend, entries, ui.as_deref());
    let plot_rect = chart_plot_rect(rect, header_height);
    let pointer_pos = ui
        .as_deref()
        .and_then(|ui| super::common::chart_hover_pos(ui, plot_rect));
    let target_broker_id = selected_broker
        .or_else(|| broker_ids.first().copied())
        .unwrap_or(1);

    let view = match candle_view {
        Some(v) if !v.slot_starts.is_empty() => v,
        _ => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "ローソク足のデータ待ち",
                fonts::BODY,
                Color32::GRAY,
            );
            draw_chart_clock_badge(
                ui,
                painter,
                plot_rect,
                rect,
                display_now_utc,
                is_replay,
                chart_timezone,
                target_broker_id,
                broker_overviews,
            );
            return clicked;
        }
    };

    let mut stack_broker_ids = [0; 16];
    let mut heap_broker_ids: Option<Vec<BrokerId>> = None;
    let broker_ids: &[BrokerId] = if broker_ids
        .iter()
        .all(|id| view.slots_by_broker.contains_key(id))
    {
        broker_ids
    } else if broker_ids.len() <= 16 {
        let mut count = 0;
        for &id in broker_ids {
            if view.slots_by_broker.contains_key(&id) {
                stack_broker_ids[count] = id;
                count += 1;
            }
        }
        &stack_broker_ids[..count]
    } else {
        let vec = heap_broker_ids.get_or_insert_with(|| {
            broker_ids
                .iter()
                .copied()
                .filter(|id| view.slots_by_broker.contains_key(id))
                .collect()
        });
        vec.as_slice()
    };
    if broker_ids.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "ブローカーのデータ待ち",
            fonts::BODY,
            Color32::GRAY,
        );
        draw_chart_clock_badge(
            ui,
            painter,
            plot_rect,
            rect,
            display_now_utc,
            is_replay,
            chart_timezone,
            target_broker_id,
            broker_overviews,
        );
        return clicked;
    }

    let broker_count = broker_ids.len() as f32;
    let candle_gap = 1.0_f32;
    let total_gap = candle_gap * (broker_count - 1.0).max(0.0);
    let candle_group_width = bar_width * broker_count + total_gap;
    let slot_width = (candle_group_width + 4.0).max(12.0);
    let total_slots = view.slot_starts.len();

    // Right-aligned anchor: latest slot (index total_slots - 1) is pinned to the right edge
    let right_slot_center_x = (plot_rect.right() - slot_width * 0.5).round();
    let available_width = (right_slot_center_x + slot_width * 0.5 - plot_rect.left()).max(0.0);
    let max_visible_slots = ((available_width / slot_width).ceil() as usize).max(1);
    let start_idx = total_slots.saturating_sub(max_visible_slots);

    // Precompute per-broker slice & colors once per frame instead of per-candle lookups.
    struct BrokerRenderInfo<'a> {
        slots: &'a [crate::core::models::CandleSlot],
        color: Color32,
        dim_color: Color32,
    }
    let mut broker_infos: Vec<BrokerRenderInfo<'_>> = Vec::with_capacity(broker_ids.len());
    for (broker_index, &broker_id) in broker_ids.iter().enumerate() {
        if let Some(slots) = view.slots_by_broker.get(&broker_id) {
            let color_index =
                crate::ui::shared::broker_index(broker_overviews, broker_id, broker_index);
            let overview_name = broker_overviews
                .iter()
                .find(|b| b.broker_id == broker_id)
                .map(|b| b.name.as_str());
            let color = broker_color_for_name(theme, overview_name, color_index);
            broker_infos.push(BrokerRenderInfo {
                slots: slots.as_slice(),
                color,
                dim_color: dim_candle_color(color),
            });
        }
    }

    // Find min and max prices across visible broker slots only
    let mut min_price = f64::MAX;
    let mut max_price = f64::MIN;

    for info in &broker_infos {
        for (i, s) in info.slots.iter().enumerate().skip(start_idx) {
            let offset_from_latest = (total_slots - 1).saturating_sub(i) as f32;
            let slot_center_x = right_slot_center_x - offset_from_latest * slot_width;
            if slot_center_x + slot_width * 0.5 >= plot_rect.left() {
                if let Some(ohlc) = &s.ohlc {
                    min_price = min_price.min(ohlc.low);
                    max_price = max_price.max(ohlc.high);
                }
            }
        }
    }

    // Fallback if no visible slots have OHLC yet: inspect all available slots
    if min_price > max_price || min_price == f64::MAX {
        for info in &broker_infos {
            for s in info.slots {
                if let Some(ohlc) = &s.ohlc {
                    min_price = min_price.min(ohlc.low);
                    max_price = max_price.max(ohlc.high);
                }
            }
        }
    }

    let has_ohlc = min_price <= max_price && min_price < f64::MAX;

    let mut follow_status: Option<FollowStatusInfo> = None;

    let (chart_min, chart_max) = match scale_mode {
        CandlePriceScaleMode::Auto => {
            *chart_anchor = None;
            *margin_edge_latch = None;
            if has_ohlc {
                if (max_price - min_price).abs() < 1e-5 {
                    // Single price (High == Low): add a reasonable margin (e.g. ±0.025)
                    let margin = (min_price * 0.0005).max(0.025);
                    (min_price - margin, max_price + margin)
                } else {
                    // Add 10% padding
                    let price_padding = (max_price - min_price) * 0.1;
                    (min_price - price_padding, max_price + price_padding)
                }
            } else if let Some(fb) = fallback_price {
                // No candle data yet, but have current quote: center around quote
                let margin = (fb * 0.0005).max(0.025);
                (fb - margin, fb + margin)
            } else {
                // Neither candle data nor quote available
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "ティックの受信待ち",
                    fonts::BODY,
                    Color32::GRAY,
                );
                return clicked;
            }
        }
        CandlePriceScaleMode::Fixed(span_pips) => {
            let candidates = extract_valid_quote_candidates_for_mode(
                broker_ids,
                broker_overviews,
                chart_max_quote_age_ms,
                now_mono,
                price_mode,
            );
            let (bounds, status) = resolve_candle_follow_scale(
                follow_criteria,
                &candidates,
                span_pips,
                pip_size,
                chart_anchor,
                margin_edge_latch,
                fallback_price,
            );
            follow_status = Some(status);
            bounds
        }
    };

    let price_range = (chart_max - chart_min).max(0.0001);
    let price_decimals = price_decimals_for_pip(pip_size);

    let price_to_y = |p: f64| -> f32 {
        let normalized = (chart_max - p) / price_range;
        plot_rect.top() + (normalized as f32) * plot_rect.height()
    };

    let target_overview = broker_overviews
        .iter()
        .find(|b| b.broker_id == target_broker_id);
    let line_price = if show_current_price {
        target_overview
            .and_then(|b| b.latest_quote.as_ref())
            .map(|q| match price_mode {
                PriceMode::Bid => q.bid,
                PriceMode::Ask => q.ask,
                PriceMode::Mid => q.mid,
            })
            .or_else(|| {
                view.slots_by_broker
                    .get(&target_broker_id)
                    .and_then(|slots| {
                        slots
                            .iter()
                            .rev()
                            .find_map(|s| s.ohlc.as_ref().map(|o| o.close))
                    })
            })
            .or(fallback_price)
    } else {
        None
    };
    // Compare the final label positions, including the bottom margin above the clock.
    let badge_y = |y: f32| price_label_y(plot_rect, y);
    let current_label_y = line_price
        .map(price_to_y)
        .filter(|y| plot_rect.y_range().contains(*y))
        .map(badge_y);
    let ppp = painter.ctx().pixels_per_point().max(1.0);
    let grid_steps = super::common::grid_steps(plot_rect, 4);
    for i in 0..=grid_steps {
        let p = chart_min + (price_range / f64::from(grid_steps)) * f64::from(i);
        let y = price_to_y(p);
        let label_y = price_label_y(plot_rect, y);
        if current_label_y.is_some_and(|cy| (cy - label_y).abs() < 17.0) {
            continue;
        }
        painter.text(
            Pos2::new(rect.right() - 10.0, label_y),
            egui::Align2::RIGHT_CENTER,
            format!("{p:.price_decimals$}"),
            fonts::NUMBER,
            crate::ui::style::TEXT_AXIS,
        );
    }

    if let CandlePriceScaleMode::Fixed(span) = scale_mode {
        let half_span = span / 2.0;
        let detail_str = match &follow_status {
            Some(FollowStatusInfo::Median { valid_brokers, .. }) => {
                if *valid_brokers >= 3 {
                    format!("中央値  {valid_brokers}社")
                } else if *valid_brokers == 2 {
                    "2社平均".to_string()
                } else if *valid_brokers == 1 {
                    "1社".to_string()
                } else {
                    "更新待ち".to_string()
                }
            }
            Some(FollowStatusInfo::MarginEdge {
                edge_broker_name,
                edge_age_ms,
                is_top,
                valid_brokers,
            }) => {
                let side_str = if *is_top { "High" } else { "Low" };
                if *valid_brokers > 0 {
                    format!("{side_str}  {edge_broker_name}  {edge_age_ms}ms")
                } else {
                    "更新待ち".to_string()
                }
            }
            Some(FollowStatusInfo::NoValidQuotes { .. }) => "更新待ち".to_string(),
            None => String::new(),
        };
        let half_span_str = if (half_span.fract()).abs() < 1e-4 {
            format!("{half_span:.0}")
        } else if ((half_span * 10.0).fract()).abs() < 1e-4 {
            format!("{half_span:.1}")
        } else {
            format!("{half_span:.2}")
        };
        painter.text(
            Pos2::new(
                rect.right() - PRICE_AXIS_WIDTH - 6.0,
                rect.top() + STRIP_HEIGHT * 0.5,
            ),
            egui::Align2::RIGHT_CENTER,
            format!("±{half_span_str} pip   {detail_str}"),
            fonts::SMALL,
            crate::ui::style::TEXT_OVERLAY,
        );
    }

    if !has_ohlc {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "表示期間のデータがありません。ブローカーの時差設定を確認してください。",
            fonts::BODY,
            crate::ui::style::TEXT_FAINT,
        );
    }

    // Draw grid, boundaries, and candlesticks via unfeathered single-Mesh batches.
    // Closed historical slots [start_idx..static_end_idx] + grid + boundary lines are cached
    // in `Arc<egui::Mesh>` so steady-state tick updates only build the live rightmost slot(s)
    // and submit a single merged GPU draw call without `clip_rect` ping-ponging.
    let plot_painter = painter.with_clip_rect(plot_rect);
    let (chart_offset_ms, _) = resolve_chart_offset_ms(
        *chart_timezone,
        is_replay,
        target_broker_id,
        broker_overviews,
    );

    let time_width = minute_width(painter);
    let static_end_idx = total_slots.saturating_sub(2).max(start_idx);

    let mut content_hash: u64 = 0xcbf2_9ce4_8422_2325;
    content_hash = fnv_mix(
        content_hash,
        u32::from_le_bytes(theme.grid_color.to_array()) as u64,
    );
    content_hash = fnv_mix(content_hash, grid_steps as u64);
    if let Some(first_utc) = view.slot_starts.get(start_idx) {
        content_hash = fnv_mix(content_hash, first_utc.0 as u64);
    }
    if let Some(last_utc) = view.slot_starts.last() {
        content_hash = fnv_mix(content_hash, last_utc.0 as u64);
    }
    for info in &broker_infos {
        content_hash = fnv_mix(
            content_hash,
            u32::from_le_bytes(info.color.to_array()) as u64,
        );
        content_hash = fnv_mix(
            content_hash,
            u32::from_le_bytes(info.dim_color.to_array()) as u64,
        );
        let end = static_end_idx.min(info.slots.len());
        if start_idx < end {
            for s in &info.slots[start_idx..end] {
                content_hash = fnv_mix(content_hash, (s.state as u64) ^ (s.revision << 8));
                if let Some(o) = &s.ohlc {
                    content_hash = fnv_mix(content_hash, o.open.to_bits());
                    content_hash = fnv_mix(content_hash, o.high.to_bits());
                    content_hash = fnv_mix(content_hash, o.low.to_bits());
                    content_hash = fnv_mix(content_hash, o.close.to_bits());
                }
            }
        }
    }

    let cache_key = StaticCandleCacheKey {
        plot_min_bits: [plot_rect.min.x.to_bits(), plot_rect.min.y.to_bits()],
        plot_max_bits: [plot_rect.max.x.to_bits(), plot_rect.max.y.to_bits()],
        ppp_bits: ppp.to_bits(),
        chart_min_bits: chart_min.to_bits(),
        chart_max_bits: chart_max.to_bits(),
        bar_width_bits: bar_width.to_bits(),
        period_ms: view.period_ms,
        chart_offset_ms,
        time_width_bits: time_width.to_bits(),
        start_idx,
        static_end_idx,
        total_slots,
        broker_count: broker_infos.len(),
        content_hash,
    };

    let cached_static = STATIC_CANDLE_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(pos) = cache.iter().position(|e| e.key == cache_key) {
            let entry = cache.remove(pos);
            cache.push(entry.clone());
            return Some(entry);
        }

        let est_static_candles =
            static_end_idx.saturating_sub(start_idx) * broker_infos.len().max(1);
        let mut static_mesh = egui::Mesh::default();
        static_mesh.vertices.reserve(est_static_candles * 8 + 64);
        static_mesh.indices.reserve(est_static_candles * 12 + 96);
        let mut static_clip_mesh = egui::Mesh::default();
        let mut captions = Vec::new();

        // 1. Horizontal grid lines (crisp unfeathered quads)
        for i in 0..=grid_steps {
            let p = chart_min + (price_range / f64::from(grid_steps)) * f64::from(i);
            let (y0, y1) = snap_1pt_band(price_to_y(p), ppp);
            static_mesh.add_colored_rect(
                Rect::from_min_max(
                    Pos2::new(plot_rect.left(), y0),
                    Pos2::new(plot_rect.right(), y1),
                ),
                theme.grid_color,
            );
        }

        // 2. Vertical minute / 5-minute / hour boundary lines & collected footer captions
        let mut next_caption_x = plot_rect.left() + time_width * 0.5;
        for i in start_idx..total_slots {
            let Some(slot_utc) = view.slot_starts.get(i) else {
                continue;
            };
            let slot_utc_ms = slot_utc.0;
            let is_minute_boundary = if view.period_ms < 60_000 {
                slot_utc_ms % 60_000 == 0
            } else {
                slot_utc_ms % 300_000 == 0
            };
            if !is_minute_boundary {
                continue;
            }

            let offset_from_latest = (total_slots - 1).saturating_sub(i) as f32;
            let slot_center_x = (right_slot_center_x - offset_from_latest * slot_width).round();
            let slot_boundary_x = (slot_center_x - slot_width * 0.5).round();
            if slot_boundary_x < plot_rect.left() || slot_boundary_x > plot_rect.right() {
                continue;
            }

            let is_hour_boundary = slot_utc_ms % 3_600_000 == 0;
            let line_color = if is_hour_boundary {
                Color32::from_rgba_unmultiplied(130, 200, 255, 80)
            } else {
                Color32::from_rgba_unmultiplied(90, 160, 240, 45)
            };
            let (x0, x1) = snap_1pt_band(slot_boundary_x, ppp);
            static_mesh.add_colored_rect(
                Rect::from_min_max(
                    Pos2::new(x0, plot_rect.top()),
                    Pos2::new(x1, plot_rect.bottom()),
                ),
                line_color,
            );

            if slot_boundary_x >= next_caption_x
                && slot_boundary_x <= plot_rect.right() - time_width * 0.5
            {
                next_caption_x = slot_boundary_x + time_width + 6.0;
                let local_ms = slot_utc_ms + chart_offset_ms;
                let day_ms = local_ms.rem_euclid(86_400_000);
                let hrs = (day_ms / 3_600_000) as u8;
                let mins = ((day_ms % 3_600_000) / 60_000) as u8;
                captions.push((slot_boundary_x, hrs, mins));
            }
        }

        // 3. Historical slots [start_idx..static_end_idx]
        for i in start_idx..static_end_idx {
            let offset_from_latest = (total_slots - 1).saturating_sub(i) as f32;
            let slot_center_x = (right_slot_center_x - offset_from_latest * slot_width).round();
            if slot_center_x + slot_width * 0.5 < plot_rect.left() {
                continue;
            }
            let group_left = slot_center_x - candle_group_width * 0.5;
            for (broker_index, info) in broker_infos.iter().enumerate() {
                if let Some(s) = info.slots.get(i) {
                    if s.state != SlotState::Empty {
                        if let Some(ohlc) = &s.ohlc {
                            let cx = (group_left
                                + broker_index as f32 * (bar_width + candle_gap)
                                + bar_width * 0.5)
                                .round();
                            append_candle_to_mesh(
                                &mut static_mesh,
                                ppp,
                                cx,
                                bar_width,
                                ohlc,
                                price_to_y,
                                info.color,
                                info.dim_color,
                            );
                            if ohlc.high > chart_max {
                                append_clip_marker_to_mesh(
                                    &mut static_clip_mesh,
                                    cx,
                                    plot_rect.top() + 3.0,
                                    true,
                                    info.color,
                                );
                            }
                            if ohlc.low < chart_min {
                                append_clip_marker_to_mesh(
                                    &mut static_clip_mesh,
                                    cx,
                                    plot_rect.bottom() - 3.0,
                                    false,
                                    info.color,
                                );
                            }
                        }
                    }
                }
            }
        }

        let entry = StaticCandleCacheEntry {
            key: cache_key,
            plot_mesh: Arc::new(static_mesh),
            clip_mesh: (!static_clip_mesh.is_empty()).then(|| Arc::new(static_clip_mesh)),
            time_captions: Arc::new(captions),
        };
        if cache.len() >= STATIC_CANDLE_CACHE_SLOTS {
            cache.remove(0);
        }
        cache.push(entry.clone());
        Some(entry)
    });

    // Dynamic rightmost slot(s) [static_end_idx..total_slots] (typically at most 2 slots)
    let mut dynamic_mesh = egui::Mesh::default();
    let mut dynamic_clip_mesh = egui::Mesh::default();
    let live_count = total_slots.saturating_sub(static_end_idx) * broker_infos.len().max(1);
    dynamic_mesh.vertices.reserve(live_count * 12);
    dynamic_mesh.indices.reserve(live_count * 18);

    for i in static_end_idx..total_slots {
        let offset_from_latest = (total_slots - 1).saturating_sub(i) as f32;
        let slot_center_x = (right_slot_center_x - offset_from_latest * slot_width).round();
        if slot_center_x + slot_width * 0.5 < plot_rect.left() {
            continue;
        }
        let group_left = slot_center_x - candle_group_width * 0.5;
        for (broker_index, info) in broker_infos.iter().enumerate() {
            if let Some(s) = info.slots.get(i) {
                if s.state != SlotState::Empty {
                    if let Some(ohlc) = &s.ohlc {
                        let cx = (group_left
                            + broker_index as f32 * (bar_width + candle_gap)
                            + bar_width * 0.5)
                            .round();
                        append_candle_to_mesh(
                            &mut dynamic_mesh,
                            ppp,
                            cx,
                            bar_width,
                            ohlc,
                            price_to_y,
                            info.color,
                            info.dim_color,
                        );
                        if ohlc.high > chart_max {
                            append_clip_marker_to_mesh(
                                &mut dynamic_clip_mesh,
                                cx,
                                plot_rect.top() + 3.0,
                                true,
                                info.color,
                            );
                        }
                        if ohlc.low < chart_min {
                            append_clip_marker_to_mesh(
                                &mut dynamic_clip_mesh,
                                cx,
                                plot_rect.bottom() - 3.0,
                                false,
                                info.color,
                            );
                        }
                    }
                }
            }
        }
    }

    // Emit all plot-clipped meshes contiguously so epaint merges them into 1 GPU draw call,
    // then emit outer-clipped markers and footer captions without scissor thrashing.
    if let Some(ref entry) = cached_static {
        if !entry.plot_mesh.is_empty() {
            plot_painter.add(egui::Shape::Mesh(Arc::clone(&entry.plot_mesh)));
        }
    }
    if !dynamic_mesh.is_empty() {
        plot_painter.add(egui::Shape::mesh(dynamic_mesh));
    }

    if let Some(ref entry) = cached_static {
        if let Some(ref clip_mesh) = entry.clip_mesh {
            painter.add(egui::Shape::Mesh(Arc::clone(clip_mesh)));
        }
    }
    if !dynamic_clip_mesh.is_empty() {
        painter.add(egui::Shape::mesh(dynamic_clip_mesh));
    }

    if let Some(ref entry) = cached_static {
        let fy = footer_y(plot_rect);
        for &(x, hrs, mins) in entry.time_captions.iter() {
            painter.text(
                Pos2::new(x, fy),
                egui::Align2::CENTER_CENTER,
                format!("{hrs:02}:{mins:02}"),
                fonts::NUMBER,
                crate::ui::style::MUTED,
            );
        }
    }

    let live_market_price = fallback_price.or_else(|| {
        broker_overviews
            .iter()
            .find_map(|b| b.latest_quote.as_ref().map(|q| q.mid))
    });

    if let Some((open_pos, hist, time_stop_sec)) = trade_items {
        draw_trade_overlays_impl(
            ui.as_deref_mut(),
            painter,
            rect,
            plot_rect,
            view,
            candle_group_width,
            right_slot_center_x,
            slot_width,
            price_to_y,
            open_pos,
            hist,
            pip_size,
            price_decimals,
            live_market_price,
            display_now_utc,
            time_stop_sec,
        );
    }

    // Draw current price line and price axis badge for selected broker
    if let Some(price) = line_price {
        let target_id = target_broker_id;
        let cur_y = price_to_y(price);
        if cur_y >= plot_rect.top() && cur_y <= plot_rect.bottom() {
            let broker_index = broker_ids
                .iter()
                .position(|&id| id == target_id)
                .unwrap_or(0);
            let color_index =
                crate::ui::shared::broker_index(broker_overviews, target_id, broker_index);
            let target_name = target_overview.map(|b| b.name.as_str());
            let broker_color = broker_color_for_name(theme, target_name, color_index);

            // 1. Current price horizontal line across the plot
            painter.line_segment(
                [
                    Pos2::new(plot_rect.left(), cur_y),
                    Pos2::new(plot_rect.right() + 4.0, cur_y),
                ],
                Stroke::new(1.0_f32, broker_color.gamma_multiply(0.85)),
            );

            // 2. Current price badge on the right price axis
            let axis_left = plot_rect.right();
            let axis_right = rect.right();
            if axis_right > axis_left + 24.0 {
                let full_price = format!("{price:.price_decimals$}");
                let font_id = fonts::NUMBER;
                let galley = painter.layout_no_wrap(full_price, font_id, Color32::WHITE);
                let text_w = galley.size().x;
                let badge_w = (text_w + 12.0).clamp(64.0, 80.0);
                let badge_h = 17.0;

                let badge_rect = Rect::from_center_size(
                    Pos2::new(axis_left + badge_w * 0.5 + 4.0, badge_y(cur_y)),
                    egui::vec2(badge_w, badge_h),
                );

                painter.rect_filled(badge_rect, 2.0, Color32::from_rgb(30, 40, 55));
                painter.rect_stroke(
                    badge_rect,
                    2.0,
                    Stroke::new(1.0_f32, broker_color),
                    egui::StrokeKind::Middle,
                );
                painter.galley(
                    Pos2::new(
                        badge_rect.center().x - text_w * 0.5,
                        badge_rect.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    Color32::WHITE,
                );
            }
        }
    }

    // Mouse hover crosshair and price/slot inspection
    if let Some(pos) = pointer_pos {
        if plot_rect.contains(pos) {
            // 1. Horizontal crosshair at pointer Y
            painter.line_segment(
                [
                    Pos2::new(plot_rect.left(), pos.y),
                    Pos2::new(plot_rect.right(), pos.y),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(180, 210, 255, 70)),
            );

            // 2. Hovered price badge on the right price axis
            let norm_y = (pos.y - plot_rect.top()) / plot_rect.height();
            let hover_price = chart_max - (norm_y as f64) * price_range;
            let axis_left = plot_rect.right();
            let axis_right = rect.right();
            if axis_right > axis_left + 24.0 {
                let full_price = format!("{hover_price:.price_decimals$}");
                let font_id = fonts::NUMBER;
                let galley = painter.layout_no_wrap(full_price, font_id, Color32::WHITE);
                let text_w = galley.size().x;
                let badge_w = (text_w + 12.0).clamp(64.0, 80.0);
                let badge_h = 17.0;

                let badge_cy = badge_y(pos.y);
                let badge_rect = Rect::from_center_size(
                    Pos2::new(axis_left + badge_w * 0.5 + 4.0, badge_cy),
                    egui::vec2(badge_w, badge_h),
                );

                painter.rect_filled(badge_rect, 2.0, Color32::from_rgb(30, 45, 65));
                painter.rect_stroke(
                    badge_rect,
                    2.0,
                    Stroke::new(1.0_f32, Color32::from_rgb(100, 180, 255)),
                    egui::StrokeKind::Middle,
                );
                painter.galley(
                    Pos2::new(
                        badge_rect.center().x - text_w * 0.5,
                        badge_rect.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    Color32::from_rgb(180, 220, 255),
                );
            }

            // 3. Find closest slot in visible viewport
            let offset_f = (right_slot_center_x - pos.x) / slot_width;
            let offset_round = offset_f.round();
            let idx_from_latest = if offset_round <= 0.0 {
                0usize
            } else {
                offset_round as usize
            };

            if idx_from_latest < total_slots {
                let slot_idx = (total_slots - 1) - idx_from_latest;
                if slot_idx >= start_idx && slot_idx < total_slots {
                    let hovered_slot_cx =
                        (right_slot_center_x - (idx_from_latest as f32) * slot_width).round();

                    // Find closest broker candle within this slot
                    let group_left = hovered_slot_cx - candle_group_width * 0.5;
                    let mut closest_broker = None;
                    let mut min_dist = f32::MAX;

                    for (b_idx, &b_id) in broker_ids.iter().enumerate() {
                        let bcx = (group_left
                            + (b_idx as f32) * (bar_width + candle_gap)
                            + bar_width * 0.5)
                            .round();
                        let dist = (pos.x - bcx).abs();
                        if dist < min_dist {
                            min_dist = dist;
                            closest_broker = Some((b_id, bcx));
                        }
                    }

                    let (target_id, target_cx) = closest_broker
                        .unwrap_or_else(|| (selected_broker.unwrap_or(1), hovered_slot_cx));

                    // Vertical crosshair line at hovered broker candle center
                    painter.line_segment(
                        [
                            Pos2::new(target_cx, plot_rect.top()),
                            Pos2::new(target_cx, plot_rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(180, 210, 255, 90)),
                    );

                    // Time label on footer at vertical crosshair
                    if let Some(utc_ms) = view.slot_starts.get(slot_idx) {
                        let (offset_ms, _) = resolve_chart_offset_ms(
                            *chart_timezone,
                            is_replay,
                            target_id,
                            broker_overviews,
                        );
                        let local_ms = utc_ms.0 + offset_ms;
                        let day_ms = local_ms.rem_euclid(86_400_000);
                        let hrs = day_ms / 3_600_000;
                        let mins = (day_ms % 3_600_000) / 60_000;
                        let secs = (day_ms % 60_000) / 1_000;
                        let time_str = format!("{hrs:02}:{mins:02}:{secs:02}");

                        let time_label = painter.layout_no_wrap(
                            time_str,
                            fonts::NUMBER,
                            Color32::from_rgb(180, 220, 255),
                        );
                        let width = time_label.size().x + 8.0;
                        let left = caption_left(plot_rect, target_cx, width);
                        let time_badge_rect = Rect::from_center_size(
                            Pos2::new(left + width * 0.5, footer_y(plot_rect)),
                            egui::vec2(width, super::common::CHART_FOOTER_HEIGHT - 2.0),
                        );
                        painter.rect_filled(time_badge_rect, 2.0, Color32::from_rgb(25, 35, 50));
                        painter.rect_stroke(
                            time_badge_rect,
                            1.0,
                            Stroke::new(1.0_f32, Color32::from_rgb(100, 180, 255)),
                            egui::StrokeKind::Middle,
                        );
                        painter.galley(
                            time_badge_rect.center() - time_label.size() * 0.5,
                            time_label,
                            Color32::WHITE,
                        );

                        // 4. Header inspection info (OHLC for closest broker)
                        let b_name = broker_name(broker_overviews, target_id, "Broker");
                        let slot_opt = view
                            .slots_by_broker
                            .get(&target_id)
                            .and_then(|slots| slots.get(slot_idx));
                        if let Some(ohlc) = slot_opt.and_then(|s| s.ohlc.as_ref()) {
                            let diff_pips = (ohlc.close - ohlc.open) / pip_size;
                            let header_info = format!(
                                "{hrs:02}:{mins:02}:{secs:02}  O {:.prec$}  H {:.prec$}  L {:.prec$}  C {:.prec$} ({diff_pips:+.1}p)",
                                ohlc.open, ohlc.high, ohlc.low, ohlc.close,
                                prec = price_decimals,
                            );

                            let mut job = legend_text(
                                b_name.to_owned(),
                                &header_info,
                                "",
                                Color32::from_rgb(255, 215, 100),
                            );
                            job.wrap = egui::text::TextWrapping::truncate_at_width(
                                (plot_rect.width() - 16.0).max(0.0),
                            );
                            let galley = painter.layout_job(job);
                            let bg_rect = Rect::from_min_size(
                                Pos2::new(plot_rect.left() + 4.0, plot_rect.top() - 6.0),
                                egui::vec2(galley.size().x + 8.0, STRIP_HEIGHT),
                            );
                            painter.rect_filled(
                                bg_rect,
                                2.0,
                                Color32::from_rgba_unmultiplied(20, 30, 45, 220),
                            );
                            painter.galley(
                                bg_rect.center() - galley.size() * 0.5,
                                galley,
                                Color32::from_rgb(255, 215, 100),
                            );
                        }
                    }
                }
            }
        }
    }

    draw_chart_clock_badge(
        ui,
        painter,
        plot_rect,
        rect,
        display_now_utc,
        is_replay,
        chart_timezone,
        target_broker_id,
        broker_overviews,
    );
    clicked
}

fn draw_trade_overlays_impl(
    mut ui: Option<&mut egui::Ui>,
    painter: &egui::Painter,
    chart_rect: Rect,
    plot_rect: Rect,
    view: &CandleView,
    candle_group_width: f32,
    right_slot_center_x: f32,
    slot_width: f32,
    price_to_y: impl Fn(f64) -> f32,
    open_positions: &[ReplayTrade],
    history: &[ReplayTrade],
    pip_size: f64,
    price_decimals: usize,
    live_market_price: Option<f64>,
    display_now_utc: UtcMs,
    time_stop_seconds: u32,
) {
    if view.slot_starts.is_empty() || view.period_ms <= 0 {
        return;
    }

    let clip_painter = painter.with_clip_rect(plot_rect);

    // 1. 履歴トレード (振り返りモード時に全履歴を展開)
    for trade in history {
        let (entry_left, entry_right, entry_cx) = slot_span_for_time(
            view,
            trade.open_utc_ms,
            right_slot_center_x,
            slot_width,
            candle_group_width,
        );
        let entry_y = price_to_y(trade.open_price);
        let entry_pt = Pos2::new(entry_cx, entry_y);

        let exit_data = trade
            .close_utc_ms
            .zip(trade.close_price)
            .map(|(close_time, close_p)| {
                let (x_left, x_right, x_cx) = slot_span_for_time(
                    view,
                    close_time,
                    right_slot_center_x,
                    slot_width,
                    candle_group_width,
                );
                let y = price_to_y(close_p);
                (x_left, x_right, x_cx, y, Pos2::new(x_cx, y))
            });

        let entry_visible = plot_rect.contains(entry_pt)
            || (entry_y >= plot_rect.top()
                && entry_y <= plot_rect.bottom()
                && entry_right >= plot_rect.left()
                && entry_left <= plot_rect.right());
        let exit_visible = exit_data.as_ref().is_some_and(|d| {
            plot_rect.contains(d.4)
                || (d.3 >= plot_rect.top()
                    && d.3 <= plot_rect.bottom()
                    && d.1 >= plot_rect.left()
                    && d.0 <= plot_rect.right())
        });

        if !entry_visible && !exit_visible {
            continue;
        }

        let is_buy = trade.side.eq_ignore_ascii_case("BUY");
        let entry_color = if is_buy {
            crate::ui::chart::theme::TRADE_ENTRY_BUY
        } else {
            crate::ui::chart::theme::TRADE_ENTRY_SELL
        };
        let exit_color = if trade.profit >= 0.0 {
            crate::ui::chart::theme::TRADE_EXIT_PROFIT
        } else {
            crate::ui::chart::theme::TRADE_EXIT_LOSS
        };

        // バー全体をホバー判定領域にする
        let entry_bar_rect = Rect::from_min_max(
            Pos2::new(entry_left.max(plot_rect.left()), entry_y - 6.0),
            Pos2::new(entry_right.min(plot_rect.right()), entry_y + 6.0),
        );
        let entry_hovered = entry_visible
            && interact_trade_rect(
                ui.as_deref_mut(),
                entry_bar_rect,
                plot_rect,
                trade,
                0,
                true,
                pip_size,
                price_decimals,
            );

        let exit_hovered = if let Some((x_left, x_right, _, y, _)) = exit_data {
            if exit_visible {
                let exit_bar_rect = Rect::from_min_max(
                    Pos2::new(x_left.max(plot_rect.left()), y - 6.0),
                    Pos2::new(x_right.min(plot_rect.right()), y + 6.0),
                );
                interact_trade_rect(
                    ui.as_deref_mut(),
                    exit_bar_rect,
                    plot_rect,
                    trade,
                    1,
                    true,
                    pip_size,
                    price_decimals,
                )
            } else {
                false
            }
        } else {
            false
        };

        // トレード結果ライン（エントリー〜エグジットの結線）
        if let Some((_, _, _, _, exit_pt)) = exit_data {
            let line_color = if trade.profit >= 0.0 {
                crate::ui::chart::theme::TRADE_LINE_PROFIT
            } else {
                crate::ui::chart::theme::TRADE_LINE_LOSS
            };
            let stroke = if entry_hovered || exit_hovered {
                Stroke::new(1.6_f32, line_color.gamma_multiply(0.9))
            } else {
                Stroke::new(1.0_f32, line_color.gamma_multiply(0.4))
            };
            clip_painter.line_segment([entry_pt, exit_pt], stroke);
        }

        // エントリー足: 全ブローカー横断バー
        if entry_visible {
            draw_slot_cross_bar(
                &clip_painter,
                entry_left.max(plot_rect.left()),
                entry_right.min(plot_rect.right()),
                entry_y,
                entry_color,
                is_buy,
                true,
            );
        }

        // 決済足: 全ブローカー横断バー & ×印
        if let Some((x_left, x_right, x_cx, y, _)) = exit_data {
            if exit_visible {
                draw_slot_cross_bar(
                    &clip_painter,
                    x_left.max(plot_rect.left()),
                    x_right.min(plot_rect.right()),
                    y,
                    exit_color,
                    !is_buy,
                    false,
                );
                draw_exit_marker(&clip_painter, Pos2::new(x_cx, y), exit_color);
            }
        }
    }

    let now_utc_ms = display_now_utc.0;

    // 2. オープンポジション (建玉保有中)
    for trade in open_positions {
        let is_buy = trade.side.eq_ignore_ascii_case("BUY");
        let (entry_left, entry_right, _) = slot_span_for_time(
            view,
            trade.open_utc_ms,
            right_slot_center_x,
            slot_width,
            candle_group_width,
        );
        let entry_y = price_to_y(trade.open_price);
        let entry_color = if is_buy {
            crate::ui::chart::theme::TRADE_MARK_BUY
        } else {
            crate::ui::chart::theme::TRADE_MARK_SELL
        };

        // 保有時間およびプレッシャー（警告・タイムアップ）判定
        let elapsed_ms = if now_utc_ms > 0 && trade.open_utc_ms > 0 {
            (now_utc_ms - trade.open_utc_ms).max(0)
        } else {
            0
        };

        let (pressure, is_blink_on) = if time_stop_seconds > 0 {
            let limit_ms = (time_stop_seconds as i64) * 1000;
            let warn_ms = limit_ms * 7 / 10;
            if elapsed_ms >= limit_ms {
                // 100% 超過: 危険（点滅: 250ms ON / 250ms OFF）
                let blink = (now_utc_ms / 250) % 2 == 0;
                ("over", blink)
            } else if elapsed_ms >= warn_ms {
                ("warn", true)
            } else {
                ("normal", true)
            }
        } else {
            ("normal", false)
        };

        if pressure == "over" {
            if let Some(ref mut u) = ui {
                u.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(150));
            }
        }

        let (badge_stroke_color, badge_stroke_width) = match pressure {
            "over" => {
                if is_blink_on {
                    (Color32::from_rgb(239, 68, 68), 2.5_f32) // 赤 (太枠2.5)
                } else {
                    (entry_color.gamma_multiply(0.35), 1.0_f32)
                }
            }
            "warn" => (Color32::from_rgb(255, 230, 0), 2.5_f32), // 蛍光ネオンイエロー (太枠2.5)
            _ => (entry_color, 1.0_f32),
        };

        let entry_bar_rect = Rect::from_min_max(
            Pos2::new(entry_left.max(plot_rect.left()), entry_y - 6.0),
            Pos2::new(plot_rect.right(), entry_y + 6.0),
        );
        let hovered = interact_trade_rect(
            ui.as_deref_mut(),
            entry_bar_rect,
            plot_rect,
            trade,
            2,
            false,
            pip_size,
            price_decimals,
        );

        // ① エントリー足: 全ブローカー横断バー
        let bar_left = entry_left.clamp(plot_rect.left(), plot_rect.right());
        let bar_right = entry_right.clamp(plot_rect.left(), plot_rect.right());
        if bar_right > bar_left {
            draw_slot_cross_bar(
                &clip_painter,
                bar_left,
                bar_right,
                entry_y,
                entry_color,
                is_buy,
                true,
            );
        }

        // ② エントリー足の右端から最新足・価格軸への極薄ガイド線（超過・警告時は連動して視認性向上）
        let guide_start_x = bar_right.max(plot_rect.left());
        if plot_rect.right() > guide_start_x {
            let (guide_color, guide_width) = match pressure {
                "over" => {
                    if is_blink_on {
                        (Color32::from_rgb(239, 68, 68).gamma_multiply(0.9), 2.0_f32)
                    } else {
                        (entry_color.gamma_multiply(0.25), 0.8_f32)
                    }
                }
                "warn" => (Color32::from_rgb(255, 230, 0).gamma_multiply(0.9), 2.0_f32),
                _ => (
                    entry_color.gamma_multiply(if hovered { 0.7 } else { 0.28 }),
                    if hovered { 1.2_f32 } else { 0.8_f32 },
                ),
            };
            clip_painter.line_segment(
                [
                    Pos2::new(guide_start_x, entry_y),
                    Pos2::new(plot_rect.right(), entry_y),
                ],
                Stroke::new(guide_width, guide_color),
            );
        }

        // ③ 右側価格軸上のポジションタグ (形式B: 建値 (+pips))
        let cur_price = live_market_price.or(trade.current_price);
        let pips = if pip_size > 0.0 {
            if let Some(cur) = cur_price {
                let diff = if is_buy {
                    cur - trade.open_price
                } else {
                    trade.open_price - cur
                };
                diff / pip_size
            } else {
                0.0
            }
        } else {
            0.0
        };
        draw_price_axis_position_badge(
            painter,
            plot_rect,
            chart_rect,
            entry_y,
            trade.open_price,
            pips,
            price_decimals,
            badge_stroke_color,
            badge_stroke_width,
        );
    }
}

fn slot_span_for_time(
    view: &CandleView,
    utc_ms: i64,
    right_slot_center_x: f32,
    slot_width: f32,
    candle_group_width: f32,
) -> (f32, f32, f32) {
    let total_slots = view.slot_starts.len();
    if total_slots == 0 || view.period_ms <= 0 {
        return (0.0, 0.0, 0.0);
    }

    let slot_idx = match view.slot_starts.binary_search_by_key(&utc_ms, |s| s.0) {
        Ok(idx) => Some(idx),
        Err(idx) => {
            if idx > 0 {
                let start = view.slot_starts[idx - 1].0;
                if utc_ms < start + view.period_ms {
                    Some(idx - 1)
                } else if idx < total_slots {
                    Some(idx)
                } else {
                    None
                }
            } else {
                Some(0)
            }
        }
    };

    let cx = if let Some(idx) = slot_idx {
        let offset = (total_slots - 1).saturating_sub(idx) as f32;
        (right_slot_center_x - offset * slot_width).round()
    } else {
        let latest_slot_start = view.slot_starts.last().map_or(0, |s| s.0);
        let latest_slot_center_time = latest_slot_start + (view.period_ms / 2);
        let dt = utc_ms.saturating_sub(latest_slot_center_time) as f64;
        right_slot_center_x + (dt / view.period_ms as f64) as f32 * slot_width
    };

    let half_w = (candle_group_width * 0.5 + 2.0).max(8.0);
    (cx - half_w, cx + half_w, cx)
}

fn draw_slot_cross_bar(
    painter: &egui::Painter,
    left: f32,
    right: f32,
    y: f32,
    color: Color32,
    is_buy: bool,
    show_marker: bool,
) {
    if right <= left {
        return;
    }
    // 全ブローカーを跨ぐ横断バー本体
    painter.line_segment(
        [Pos2::new(left, y), Pos2::new(right, y)],
        Stroke::new(1.6_f32, color),
    );
    // スロット範囲を明確にする両端キャップ
    painter.line_segment(
        [Pos2::new(left, y - 2.5), Pos2::new(left, y + 2.5)],
        Stroke::new(1.5_f32, color),
    );
    painter.line_segment(
        [Pos2::new(right, y - 2.5), Pos2::new(right, y + 2.5)],
        Stroke::new(1.5_f32, color),
    );
    // 方向を示す中央の小さなエントリーマーカー
    if show_marker {
        let cx = (left + right) * 0.5;
        draw_entry_marker(painter, cx, y, is_buy, color);
    }
}

fn draw_price_axis_position_badge(
    painter: &egui::Painter,
    plot_rect: Rect,
    chart_rect: Rect,
    y: f32,
    open_price: f64,
    pips: f64,
    price_decimals: usize,
    stroke_color: Color32,
    stroke_width: f32,
) {
    let axis_left = plot_rect.right();
    let axis_right = chart_rect.right();
    if axis_right <= axis_left + 24.0 {
        return;
    }

    let badge_h = 16.0;
    let badge_y = y.clamp(
        plot_rect.top() + badge_h * 0.5,
        plot_rect.bottom() - badge_h * 0.5,
    );

    // 整数部を省略した建値 (例: 157.835 -> ".835") と 評価pips (例: "0.5p", "-1.2p")
    let full_price = format!("{open_price:.price_decimals$}");
    let decimal_price = match full_price.find('.') {
        Some(idx) => &full_price[idx..],
        None => &full_price,
    };
    let pips_val = if pips.abs() < 0.05 { 0.0 } else { pips };
    let text = format!("{decimal_price}({pips_val:.1}p)");
    let bg_color = if pips >= 0.0 {
        crate::ui::chart::theme::trade_tooltip_profit_bg()
    } else {
        crate::ui::chart::theme::trade_tooltip_loss_bg()
    };

    let font_id = fonts::SMALL_NUMBER;
    let galley = painter.layout_no_wrap(text, font_id, Color32::WHITE);
    let text_w = galley.size().x;
    let badge_w = (text_w + 6.0).clamp(52.0, 84.0);

    let badge_rect = Rect::from_center_size(
        Pos2::new(axis_left + badge_w * 0.5 + 2.0, badge_y),
        egui::vec2(badge_w, badge_h),
    );

    painter.rect_filled(badge_rect, 3.0, bg_color);
    painter.rect_stroke(
        badge_rect,
        3.0,
        Stroke::new(stroke_width, stroke_color),
        egui::StrokeKind::Middle,
    );
    painter.galley(
        Pos2::new(
            badge_rect.center().x - text_w * 0.5,
            badge_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        Color32::WHITE,
    );
}

fn interact_trade_rect(
    ui: Option<&mut egui::Ui>,
    rect: Rect,
    plot_rect: Rect,
    trade: &ReplayTrade,
    marker_kind: u8,
    is_closed: bool,
    pip_size: f64,
    price_decimals: usize,
) -> bool {
    let Some(ui) = ui else {
        return false;
    };
    let hit_rect = rect.intersect(plot_rect).intersect(ui.clip_rect());
    if hit_rect.width() <= 0.0 || hit_rect.height() <= 0.0 {
        return false;
    }
    let response = ui.interact(
        hit_rect,
        ui.make_persistent_id((
            "replay_trade_bar",
            trade.symbol.as_str(),
            trade.ticket,
            trade.open_time_msc,
            marker_kind,
        )),
        egui::Sense::hover(),
    );
    let hovered = response.hovered();
    if hovered {
        response
            .on_hover_ui(|ui| show_trade_tooltip(ui, trade, is_closed, pip_size, price_decimals));
    }
    hovered
}

fn show_trade_tooltip(
    ui: &mut egui::Ui,
    trade: &ReplayTrade,
    is_closed: bool,
    pip_size: f64,
    price_decimals: usize,
) {
    let symbol = if trade.symbol.is_empty() {
        "トレード"
    } else {
        trade.symbol.as_str()
    };
    let is_buy = trade.side.eq_ignore_ascii_case("BUY");
    let side = if is_buy {
        "買い"
    } else if trade.side.eq_ignore_ascii_case("SELL") {
        "売り"
    } else {
        trade.side.as_str()
    };

    ui.label(format!("{}  #{}", symbol, trade.ticket));
    ui.label(format!("{}  {:.2} lot", side, trade.volume));
    ui.separator();
    ui.label(format!(
        "新規  {}  @ {:.*}",
        format_utc_timestamp(trade.open_utc_ms),
        price_decimals,
        trade.open_price
    ));

    if is_closed {
        if let (Some(close_time), Some(close_price)) = (trade.close_utc_ms, trade.close_price) {
            ui.label(format!(
                "決済  {}  @ {:.*}",
                format_utc_timestamp(close_time),
                price_decimals,
                close_price
            ));
            if pip_size > 0.0 {
                let price_delta = if is_buy {
                    close_price - trade.open_price
                } else {
                    trade.open_price - close_price
                };
                ui.label(format!("値幅  {:+.1} pips", price_delta / pip_size));
            }
            let duration_ms = close_time.saturating_sub(trade.open_utc_ms);
            ui.label(format!("保有時間  {}", format_trade_duration(duration_ms)));
        }
        ui.label(format!("損益  {:+.2}", trade.profit));
        if let Some(reason) = trade
            .close_reason
            .as_deref()
            .filter(|reason| !reason.trim().is_empty())
        {
            ui.label(format!("決済理由  {reason}"));
        }
    } else {
        if let Some(current_price) = trade.current_price {
            ui.label(format!("現在値  {current_price:.price_decimals$}"));
            if pip_size > 0.0 {
                let price_delta = if is_buy {
                    current_price - trade.open_price
                } else {
                    trade.open_price - current_price
                };
                ui.label(format!("含み値幅  {:+.1} pips", price_delta / pip_size));
            }
        }
        ui.label(format!("含み損益  {:+.2}", trade.profit));
        if let Some(sl) = trade.sl.filter(|price| *price > 0.0) {
            ui.label(format!("損切り  {sl:.price_decimals$}"));
        }
        if let Some(tp) = trade.tp.filter(|price| *price > 0.0) {
            ui.label(format!("利確  {tp:.price_decimals$}"));
        }
    }
}

/// Formats a UTC millisecond timestamp as `YYYY-MM-DD HH:MM:SS.mmm UTC`.
///
/// The calendar conversion is shared with the logger and the tlog writer through
/// [`crate::core::civil_date::civil_from_days`].
fn format_utc_timestamp(utc_ms: i64) -> String {
    let ms_of_day = utc_ms.rem_euclid(86_400_000);
    let (year, month, day_of_month) =
        crate::core::civil_date::civil_from_days(utc_ms.div_euclid(86_400_000));

    let hours = ms_of_day / 3_600_000;
    let minutes = (ms_of_day / 60_000) % 60;
    let seconds = (ms_of_day / 1_000) % 60;
    let millis = ms_of_day % 1_000;
    format!(
        "{year:04}-{month:02}-{day_of_month:02} {hours:02}:{minutes:02}:{seconds:02}.{millis:03} UTC"
    )
}

fn format_trade_duration(duration_ms: i64) -> String {
    let duration_ms = duration_ms.max(0);
    if duration_ms < 1_000 {
        format!("{duration_ms} ms")
    } else if duration_ms < 60_000 {
        format!("{:.1} 秒", duration_ms as f64 / 1_000.0)
    } else {
        format!(
            "{} 分 {:02} 秒",
            duration_ms / 60_000,
            (duration_ms / 1_000) % 60
        )
    }
}

fn draw_entry_marker(painter: &egui::Painter, x: f32, y: f32, is_buy: bool, color: Color32) {
    let points = if is_buy {
        [
            Pos2::new(x, y - 5.0),
            Pos2::new(x - 3.5, y),
            Pos2::new(x + 3.5, y),
        ]
    } else {
        [
            Pos2::new(x, y + 5.0),
            Pos2::new(x - 3.5, y),
            Pos2::new(x + 3.5, y),
        ]
    };
    painter.add(egui::Shape::convex_polygon(
        points.to_vec(),
        color,
        Stroke::new(0.75_f32, Color32::BLACK.gamma_multiply(0.7)),
    ));
}

fn draw_exit_marker(painter: &egui::Painter, point: Pos2, color: Color32) {
    let radius = 3.0;
    painter.line_segment(
        [
            Pos2::new(point.x - radius, point.y - radius),
            Pos2::new(point.x + radius, point.y + radius),
        ],
        Stroke::new(1.25_f32, color),
    );
    painter.line_segment(
        [
            Pos2::new(point.x - radius, point.y + radius),
            Pos2::new(point.x + radius, point.y - radius),
        ],
        Stroke::new(1.25_f32, color),
    );
}
#[inline]
#[allow(clippy::too_many_arguments)]
fn append_candle_to_mesh<F>(
    mesh: &mut egui::Mesh,
    ppp: f32,
    cx: f32,
    bar_width: f32,
    ohlc: &Ohlc,
    price_to_y: F,
    up_color: Color32,
    down_color: Color32,
) where
    F: Fn(f64) -> f32,
{
    let y_open = price_to_y(ohlc.open).round();
    let y_close = price_to_y(ohlc.close).round();
    let y_high = price_to_y(ohlc.high).round();
    let y_low = price_to_y(ohlc.low).round();

    let color = if ohlc.close >= ohlc.open {
        up_color
    } else {
        down_color
    };

    let wick_x = cx.round();
    let top_body = y_open.min(y_close);
    let bottom_body = y_open.max(y_close).max(top_body + 1.0);
    let half_width = (bar_width * 0.5).floor().max(1.0);

    // Split upper and lower wicks around the body so wick pixels never overdraw body pixels.
    let (wick_l, wick_r) = snap_1pt_band(wick_x, ppp);
    if y_high < top_body {
        mesh.add_colored_rect(
            Rect::from_min_max(Pos2::new(wick_l, y_high), Pos2::new(wick_r, top_body)),
            color,
        );
    }
    if y_low > bottom_body {
        mesh.add_colored_rect(
            Rect::from_min_max(Pos2::new(wick_l, bottom_body), Pos2::new(wick_r, y_low)),
            color,
        );
    }

    let body_rect = Rect::from_min_max(
        Pos2::new(wick_x - half_width, top_body),
        Pos2::new(wick_x + half_width, bottom_body),
    );
    mesh.add_colored_rect(body_rect, color);
}

pub fn draw_single_candle<F>(
    painter: &egui::Painter,
    cx: f32,
    bar_width: f32,
    ohlc: &Ohlc,
    price_to_y: F,
    up_color: Color32,
    down_color: Color32,
) where
    F: Fn(f64) -> f32,
{
    let ppp = painter.ctx().pixels_per_point().max(1.0);
    let mut mesh = egui::Mesh::default();
    append_candle_to_mesh(
        &mut mesh, ppp, cx, bar_width, ohlc, price_to_y, up_color, down_color,
    );
    painter.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_utc_timestamp_known_values() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01 00:00:00.000 UTC");
        // 2026-02-28 23:59:59.999 UTC: one of the dates the old divisor bug used to break.
        assert_eq!(
            format_utc_timestamp(1_772_323_199_999),
            "2026-02-28 23:59:59.999 UTC"
        );
    }
}
