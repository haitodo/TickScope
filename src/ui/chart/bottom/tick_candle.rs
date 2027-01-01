//! Noise-cancelled tick candlestick chart (0.2p zigzag threshold cancellation).
//!
//! Inspired by MQL5 `replay-TickCandle.mq5`, this module aggregates raw price updates
//! into high-definition, noise-filtered candlesticks, ignoring sub-threshold price vibration
//! and canceling bidirectional noise within the threshold.

use super::super::common::{
    caption_left, chart_plot_rect, footer_y, grid_steps, legend_text, minute_width,
    price_decimals_for_pip, price_label_y, CHART_HEADER_HEIGHT, PRICE_AXIS_WIDTH, STRIP_HEIGHT,
};
use super::super::theme::ChartTheme;
use crate::ui::{fonts, style};
use egui::{Color32, Pos2, Rect, Stroke};
use std::cell::RefCell;
use std::sync::Arc;

pub use crate::core::models::TickCandleBar;

const STATIC_TICK_CANDLE_CACHE_SLOTS: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq)]
struct StaticTickCandleKey {
    plot_min_bits: [u32; 2],
    plot_max_bits: [u32; 2],
    ppp_bits: u32,
    price_min_bits: u64,
    price_max_bits: u64,
    candle_width_bits: u32,
    step_x_bits: u32,
    time_width_bits: u32,
    offset_sec: i64,
    total_candles: usize,
    visible_count: usize,
    latest_is_minute_changed: bool,
    content_hash: u64,
}

#[derive(Clone, Copy)]
struct TickBoundaryCaption {
    label_x: f32,
    hrs: u8,
    mins: u8,
    bars_in_min: Option<usize>,
}

#[derive(Clone)]
struct StaticTickCandleEntry {
    key: StaticTickCandleKey,
    mesh: Arc<egui::Mesh>,
    captions: Arc<Vec<TickBoundaryCaption>>,
}

thread_local! {
    static STATIC_TICK_CANDLE_CACHE: RefCell<Vec<StaticTickCandleEntry>> =
        RefCell::new(Vec::with_capacity(STATIC_TICK_CANDLE_CACHE_SLOTS));
}

#[inline]
fn fnv_mix_tc(mut hash: u64, val: u64) -> u64 {
    hash ^= val;
    hash.wrapping_mul(0x0000_0100_0000_01B3)
}

#[inline]
fn snap_band(center: f32, thickness_pt: f32, ppp: f32) -> (f32, f32) {
    let px = 1.0 / ppp;
    let start = ((center - thickness_pt * 0.5) * ppp).round() / ppp;
    let span = ((thickness_pt * ppp).round() / ppp).max(px);
    (start, start + span)
}

#[inline]
fn append_tick_candle_bar(
    mesh: &mut egui::Mesh,
    ppp: f32,
    center_x: f32,
    half_w: f32,
    y_open: f32,
    y_close: f32,
    body_color: Color32,
) {
    let px = 1.0 / ppp;
    let left = ((center_x - half_w) * ppp).round() / ppp;
    let right = (((center_x + half_w) * ppp).round() / ppp).max(left + px);
    let top_body = y_open.min(y_close);
    let bottom_body = y_open.max(y_close);
    let (y0, y1) = if (bottom_body - top_body).abs() < 1.0 {
        snap_band(y_open, 1.0, ppp)
    } else {
        let t = (top_body * ppp).round() / ppp;
        let b = ((bottom_body * ppp).round() / ppp).max(t + px);
        (t, b)
    };
    mesh.add_colored_rect(
        Rect::from_min_max(Pos2::new(left, y0), Pos2::new(right, y1)),
        body_color,
    );
}

/// Generate noise-cancelled tick candles from a sequence of raw `(price, time_sec)` tuples.
///
/// Mimics the 0.2pips zigzag cancellation logic from `replay-TickCandle.mq5`:
/// 1. Price changes below epsilon (0.1 point = 0.01 pip) are skipped.
/// 2. If the current price move is opposite and equal in size (within `threshold_pips`)
///    to the previous unconfirmed candle's move, it cancels that move and reuses the candle.
/// 3. Candles are bounded to at most `max_candles`.
pub fn generate_tick_candles(
    ticks: &[(f64, i64)],
    pip_size: f64,
    threshold_pips: f64,
    max_candles: usize,
) -> Vec<TickCandleBar> {
    if ticks.is_empty() || pip_size <= 0.0 || max_candles == 0 {
        return Vec::new();
    }

    let epsilon = (pip_size * 0.01).max(1e-9);
    let mut candles: std::collections::VecDeque<TickCandleBar> =
        std::collections::VecDeque::with_capacity(max_candles);

    let mut last_price = 0.0;
    let mut has_unconfirmed = false;
    let mut is_reusing_candle = false;

    for &(price, time_sec) in ticks {
        if price <= 0.0 || price.is_nan() {
            continue;
        }

        if last_price == 0.0 {
            last_price = price;
            continue;
        }

        let diff = price - last_price;
        if diff.abs() < epsilon {
            continue;
        }

        let diff_pips = diff / pip_size;
        let abs_diff_pips = diff_pips.abs();

        if has_unconfirmed && !candles.is_empty() && !is_reusing_candle {
            let last_idx = candles.len() - 1;
            let prev_diff = candles[last_idx].close - candles[last_idx].open;
            let prev_diff_pips = prev_diff / pip_size;

            let is_opposite = prev_diff_pips * diff_pips < 0.0;
            let is_same_size = (prev_diff_pips.abs() - abs_diff_pips).abs() < 1e-4;
            let is_within_threshold = abs_diff_pips <= threshold_pips + 1e-4;

            if is_opposite && is_same_size && is_within_threshold {
                // Cancel out bidirectional noise: restore previous open and mark for reuse
                let open = candles[last_idx].open;
                candles[last_idx].close = open;
                candles[last_idx].high = open;
                candles[last_idx].low = open;
                candles[last_idx].is_confirmed = false;

                last_price = open;
                is_reusing_candle = true;
                continue;
            } else {
                candles[last_idx].is_confirmed = true;
            }
        }

        if is_reusing_candle && !candles.is_empty() {
            let target_idx = candles.len() - 1;
            candles[target_idx].close = price;
            candles[target_idx].high = candles[target_idx].high.max(price);
            candles[target_idx].low = candles[target_idx].low.min(price);
            candles[target_idx].time_sec = time_sec;

            if target_idx > 0 {
                let prev_time = candles[target_idx - 1].time_sec;
                candles[target_idx].is_minute_changed = time_sec / 60 != prev_time / 60;
            }
            is_reusing_candle = false;
        } else {
            if candles.len() >= max_candles {
                candles.pop_front();
            }

            let prev_minute = candles.back().map(|c| c.time_sec / 60);
            let is_minute_changed = prev_minute.is_some_and(|pm| time_sec / 60 != pm);

            candles.push_back(TickCandleBar {
                open: last_price,
                high: last_price.max(price),
                low: last_price.min(price),
                close: price,
                time_sec,
                is_minute_changed,
                is_confirmed: false,
            });
        }

        has_unconfirmed = true;
        last_price = price;
    }

    candles.into()
}

/// Draw the noise-cancelled tick candlestick chart.
pub fn draw_tick_candle_view(
    painter: &egui::Painter,
    rect: Rect,
    candles: &[TickCandleBar],
    broker_name: &str,
    offset_sec: i64,
    pip_size: f64,
    bar_width: f32,
    show_current_price: bool,
    theme: &ChartTheme,
    pointer_pos: Option<Pos2>,
) {
    painter.rect_filled(rect, 4.0, theme.bg_color);

    super::super::common::info_strip(painter, rect);
    let label_color =
        super::super::theme::broker_color_by_name(broker_name).unwrap_or(style::MUTED);
    painter.circle_filled(
        rect.min + egui::vec2(12.0, STRIP_HEIGHT * 0.5),
        4.0,
        label_color,
    );
    if candles.is_empty() {
        painter.text(
            rect.min + egui::vec2(24.0, STRIP_HEIGHT * 0.5),
            egui::Align2::LEFT_CENTER,
            broker_name,
            fonts::LEGEND,
            style::TEXT,
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{broker_name}   ティックの受信待ち"),
            fonts::BODY,
            style::MUTED,
        );
        return;
    }

    let plot_rect = chart_plot_rect(rect, CHART_HEADER_HEIGHT);
    let pip_size = pip_size.max(1e-9);
    let price_prec = price_decimals_for_pip(pip_size);

    // Layout configuration (supports slim bars down to 1.0px for dense tick candle flows)
    let candle_width = bar_width.clamp(1.0, 15.0);
    let candle_spacing = if candle_width <= 2.0 {
        1.0_f32
    } else {
        (candle_width * 0.4).clamp(1.5, 4.0)
    };
    let step_x = candle_width + candle_spacing;
    let right_edge = plot_rect.right() - 8.0;

    // Determine candles visible inside the plot viewport (right-to-left)
    let max_visible_bars = if step_x > 0.0 {
        let available_w = (right_edge - (plot_rect.left() - candle_width)).max(0.0);
        ((available_w / step_x).ceil() as usize + 1).min(candles.len())
    } else {
        candles.len()
    };
    let visible_candles = &candles[candles.len().saturating_sub(max_visible_bars)..];

    // Compute price range strictly across visible candles for responsive auto-fit
    let mut min_price = f64::INFINITY;
    let mut max_price = f64::NEG_INFINITY;
    for c in visible_candles {
        min_price = min_price.min(c.low);
        max_price = max_price.max(c.high);
    }

    if !min_price.is_finite() || !max_price.is_finite() || min_price >= max_price {
        if let Some(first) = visible_candles.first().or_else(|| candles.last()) {
            min_price = first.close - 0.5 * pip_size;
            max_price = first.close + 0.5 * pip_size;
        } else {
            return;
        }
    }

    // Dynamic padding optimized for 0.2p noise-cancelled tick candles:
    // Scale tightly to visible swings without leaving excessive empty margins at top/bottom.
    let raw_span = max_price - min_price;
    let effective_span = raw_span.max(0.4 * pip_size);
    let padding = (effective_span * 0.08).max(0.15 * pip_size);
    let price_min = min_price - padding;
    let price_max = max_price + padding;
    let price_span = (price_max - price_min).max(1e-9);

    let price_to_y = |p: f64| -> f32 {
        let norm = (price_max - p) / price_span;
        plot_rect.top() + (norm as f32) * plot_rect.height()
    };

    // Count only the current minute and the completed blocks visible in the plot.
    let mut remaining = candles;
    let mut minute_size = || {
        let start = remaining
            .iter()
            .rposition(|bar| bar.is_minute_changed)
            .unwrap_or(0);
        let count = remaining.len() - start;
        remaining = &remaining[..start];
        count
    };
    let ongoing_block_count = minute_size();

    // O(1) hover detection using direct bar-index projection
    let mut hovered_candle: Option<(&TickCandleBar, f32)> = None;
    if let Some(pos) = pointer_pos {
        if plot_rect.contains(pos) && step_x > 0.0 {
            let raw_idx = ((right_edge - pos.x) / step_x).round();
            if raw_idx >= 0.0 {
                let i_from_end = raw_idx as usize;
                if i_from_end < candles.len() {
                    let center_x = right_edge - (i_from_end as f32) * step_x;
                    if center_x >= plot_rect.left() - candle_width
                        && (pos.x - center_x).abs() <= step_x * 0.5
                    {
                        hovered_candle = Some((&candles[candles.len() - 1 - i_from_end], center_x));
                    }
                }
            }
        }
    }

    let latest = candles.last().unwrap();
    let bar = hovered_candle.map_or(latest, |(bar, _)| bar);
    let change = (bar.close - bar.open) / pip_size;
    let mut details = if hovered_candle.is_some() {
        let time = (bar.time_sec + offset_sec).rem_euclid(86400);
        let values = format!(
            "{:02}:{:02}:{:02}  O {:.p$}  H {:.p$}  L {:.p$}  C {:.p$} ({change:+.1}p)",
            time / 3600,
            time / 60 % 60,
            time % 60,
            bar.open,
            bar.high,
            bar.low,
            bar.close,
            p = price_prec
        );
        legend_text(broker_name.to_owned(), &values, "", style::WARNING)
    } else {
        let label = format!(
            "{broker_name} | Tick Candle [0.2p] | Visible: {}/{} bars | Curr 1m: {ongoing_block_count} bars | Close:",
            visible_candles.len(), candles.len(),
        );
        let values = format!("{:.price_prec$} ({change:+.1}p)", bar.close);
        legend_text(label, &values, "", style::TEXT)
    };
    details.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 32.0).max(0.0));
    let galley = painter.layout_job(details);
    painter.galley(
        rect.min + egui::vec2(24.0, (STRIP_HEIGHT - galley.size().y) * 0.5),
        galley,
        style::TEXT,
    );

    // Horizontal grid price labels on right margin (grid lines themselves batch into the plot Mesh)
    let ppp = painter.ctx().pixels_per_point().max(1.0);
    let num_grid_lines = grid_steps(plot_rect, 4);
    for i in 0..=num_grid_lines {
        let ratio = i as f64 / num_grid_lines as f64;
        let p = price_min + ratio * price_span;
        let y = price_label_y(plot_rect, price_to_y(p));
        if show_current_price
            && (price_label_y(plot_rect, price_to_y(latest.close)) - y).abs() < 17.0
        {
            continue;
        }
        painter.text(
            Pos2::new(rect.right() - 10.0, y),
            egui::Align2::RIGHT_CENTER,
            format!("{p:.prec$}", prec = price_prec),
            fonts::NUMBER,
            style::TEXT_AXIS,
        );
    }

    let bull_color = super::super::theme::COLOR_OANDA;
    let bear_color = super::super::theme::COLOR_TRADEVIEW;
    let doji_color = Color32::from_rgb(180, 180, 190);
    let half_w = candle_width * 0.5;
    let time_width = minute_width(painter);
    let plot_painter = painter.with_clip_rect(plot_rect);

    // 1. Evaluate the live rightmost bar (i_from_end == 0) first so `minute_size` and
    //    `last_label_x` advance identically whether historical bars hit cache or rebuild.
    let mut dynamic_mesh = egui::Mesh::default();
    dynamic_mesh.vertices.reserve(8);
    dynamic_mesh.indices.reserve(12);
    let mut dynamic_caption: Option<TickBoundaryCaption> = None;
    let mut initial_last_label_x = f32::INFINITY;

    if right_edge >= plot_rect.left() - candle_width {
        if latest.is_minute_changed {
            let bars_in_min = (1 < candles.len()).then(&mut minute_size);
            let line_x = right_edge - step_x * 0.5;
            if line_x >= plot_rect.left() && line_x <= plot_rect.right() {
                let day_sec = (latest.time_sec + offset_sec).rem_euclid(86400);
                let hrs = (day_sec / 3600) as u8;
                let mins = ((day_sec % 3600) / 60) as u8;
                let line_color = if mins == 0 {
                    Color32::from_rgba_unmultiplied(140, 200, 255, 120)
                } else {
                    Color32::from_rgba_unmultiplied(80, 140, 220, 60)
                };
                let (x0, x1) = snap_band(line_x, 1.0, ppp);
                dynamic_mesh.add_colored_rect(
                    Rect::from_min_max(
                        Pos2::new(x0, plot_rect.top()),
                        Pos2::new(x1, plot_rect.bottom()),
                    ),
                    line_color,
                );
                let label_x = caption_left(plot_rect, line_x, time_width) + time_width * 0.5;
                if initial_last_label_x - label_x >= time_width + 6.0 {
                    initial_last_label_x = label_x;
                    dynamic_caption = Some(TickBoundaryCaption {
                        label_x,
                        hrs,
                        mins,
                        bars_in_min,
                    });
                }
            }
        }

        let latest_color = if latest.is_bull() {
            bull_color
        } else if latest.is_bear() {
            bear_color
        } else {
            doji_color
        };
        append_tick_candle_bar(
            &mut dynamic_mesh,
            ppp,
            right_edge,
            half_w,
            price_to_y(latest.open),
            price_to_y(latest.close),
            latest_color,
        );
    }

    // 2. Cache / build confirmed historical bars (i_from_end >= 1) + horizontal grid + delimiters
    let confirmed_slice = &visible_candles[..visible_candles.len().saturating_sub(1)];
    let mut content_hash: u64 = 0xcbf2_9ce4_8422_2325;
    content_hash = fnv_mix_tc(
        content_hash,
        u32::from_le_bytes(theme.grid_color.to_array()) as u64,
    );
    content_hash = fnv_mix_tc(content_hash, num_grid_lines as u64);
    for c in confirmed_slice {
        content_hash = fnv_mix_tc(content_hash, c.open.to_bits());
        content_hash = fnv_mix_tc(content_hash, c.close.to_bits());
        content_hash = fnv_mix_tc(
            content_hash,
            (c.time_sec as u64) ^ (u64::from(c.is_minute_changed) << 62),
        );
    }

    let cache_key = StaticTickCandleKey {
        plot_min_bits: [plot_rect.min.x.to_bits(), plot_rect.min.y.to_bits()],
        plot_max_bits: [plot_rect.max.x.to_bits(), plot_rect.max.y.to_bits()],
        ppp_bits: ppp.to_bits(),
        price_min_bits: price_min.to_bits(),
        price_max_bits: price_max.to_bits(),
        candle_width_bits: candle_width.to_bits(),
        step_x_bits: step_x.to_bits(),
        time_width_bits: time_width.to_bits(),
        offset_sec,
        total_candles: candles.len(),
        visible_count: visible_candles.len(),
        latest_is_minute_changed: latest.is_minute_changed,
        content_hash,
    };

    let cached_static = STATIC_TICK_CANDLE_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(pos) = cache.iter().position(|e| e.key == cache_key) {
            let entry = cache.remove(pos);
            cache.push(entry.clone());
            return entry;
        }

        let mut static_mesh = egui::Mesh::default();
        static_mesh.vertices.reserve(confirmed_slice.len() * 4 + 64);
        static_mesh.indices.reserve(confirmed_slice.len() * 6 + 96);
        let mut captions = Vec::new();

        // Thin 0.5pt-equivalent crisp 1-physical-pixel horizontal grid lines
        let px = 1.0 / ppp;
        let grid_color = theme.grid_color.gamma_multiply((0.5 * ppp).min(1.0));
        for i in 0..=num_grid_lines {
            let ratio = i as f64 / num_grid_lines as f64;
            let p = price_min + ratio * price_span;
            let y0 = (price_to_y(p) * ppp).round() / ppp;
            static_mesh.add_colored_rect(
                Rect::from_min_max(
                    Pos2::new(plot_rect.left(), y0),
                    Pos2::new(plot_rect.right(), y0 + px),
                ),
                grid_color,
            );
        }

        let mut last_label_x = initial_last_label_x;
        for (i_from_end, candle) in candles.iter().rev().enumerate().skip(1) {
            let center_x = right_edge - (i_from_end as f32) * step_x;
            if center_x < plot_rect.left() - candle_width {
                break;
            }

            if candle.is_minute_changed {
                let bars_in_min = (i_from_end + 1 < candles.len()).then(&mut minute_size);
                let line_x = center_x - step_x * 0.5;
                if line_x >= plot_rect.left() && line_x <= plot_rect.right() {
                    let day_sec = (candle.time_sec + offset_sec).rem_euclid(86400);
                    let hrs = (day_sec / 3600) as u8;
                    let mins = ((day_sec % 3600) / 60) as u8;
                    let line_color = if mins == 0 {
                        Color32::from_rgba_unmultiplied(140, 200, 255, 120)
                    } else {
                        Color32::from_rgba_unmultiplied(80, 140, 220, 60)
                    };
                    let (x0, x1) = snap_band(line_x, 1.0, ppp);
                    static_mesh.add_colored_rect(
                        Rect::from_min_max(
                            Pos2::new(x0, plot_rect.top()),
                            Pos2::new(x1, plot_rect.bottom()),
                        ),
                        line_color,
                    );

                    let label_x = caption_left(plot_rect, line_x, time_width) + time_width * 0.5;
                    if last_label_x - label_x >= time_width + 6.0 {
                        last_label_x = label_x;
                        captions.push(TickBoundaryCaption {
                            label_x,
                            hrs,
                            mins,
                            bars_in_min,
                        });
                    }
                }
            }

            let body_color = if candle.is_bull() {
                bull_color
            } else if candle.is_bear() {
                bear_color
            } else {
                doji_color
            };
            append_tick_candle_bar(
                &mut static_mesh,
                ppp,
                center_x,
                half_w,
                price_to_y(candle.open),
                price_to_y(candle.close),
                body_color,
            );
        }

        let entry = StaticTickCandleEntry {
            key: cache_key,
            mesh: Arc::new(static_mesh),
            captions: Arc::new(captions),
        };
        if cache.len() >= STATIC_TICK_CANDLE_CACHE_SLOTS {
            cache.remove(0);
        }
        cache.push(entry.clone());
        entry
    });

    if !cached_static.mesh.is_empty() {
        plot_painter.add(egui::Shape::Mesh(Arc::clone(&cached_static.mesh)));
    }
    if !dynamic_mesh.is_empty() {
        plot_painter.add(egui::Shape::mesh(dynamic_mesh));
    }

    let fy = footer_y(plot_rect);
    let show_vol_badge = plot_rect.height() >= 85.0;
    let draw_caption = |cap: TickBoundaryCaption| {
        painter.text(
            Pos2::new(cap.label_x, fy),
            egui::Align2::CENTER_CENTER,
            format!("{:02}:{:02}", cap.hrs, cap.mins),
            fonts::NUMBER,
            style::MUTED,
        );
        if let Some(bars_in_min) = cap.bars_in_min.filter(|_| show_vol_badge) {
            let badge_color = if bars_in_min >= 20 {
                Color32::from_rgb(255, 190, 60)
            } else if bars_in_min >= 10 {
                Color32::from_rgb(140, 210, 160)
            } else {
                Color32::from_rgb(110, 145, 185)
            };
            painter.text(
                Pos2::new(cap.label_x, plot_rect.top() + 8.0),
                egui::Align2::CENTER_CENTER,
                format!("{bars_in_min}b"),
                fonts::SMALL,
                badge_color,
            );
        }
    };
    if let Some(cap) = dynamic_caption {
        draw_caption(cap);
    }
    for &cap in cached_static.captions.iter() {
        draw_caption(cap);
    }

    // Hover crosshair and price inspection
    if let (Some((_, h_cx)), Some(pos)) = (hovered_candle, pointer_pos) {
        if plot_rect.contains(pos) {
            // Vertical crosshair at hovered candle
            painter.line_segment(
                [
                    Pos2::new(h_cx, plot_rect.top()),
                    Pos2::new(h_cx, plot_rect.bottom()),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(180, 210, 255, 90)),
            );
            // Horizontal crosshair at pointer Y
            painter.line_segment(
                [
                    Pos2::new(plot_rect.left(), pos.y),
                    Pos2::new(plot_rect.right(), pos.y),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(180, 210, 255, 70)),
            );
            // Hovered price badge on Y axis
            let norm_y = (pos.y - plot_rect.top()) / plot_rect.height();
            let hover_price = price_max - (norm_y as f64) * price_span;
            let hover_badge_rect = Rect::from_center_size(
                Pos2::new(
                    plot_rect.right() + PRICE_AXIS_WIDTH * 0.5,
                    price_label_y(plot_rect, pos.y),
                ),
                egui::vec2(PRICE_AXIS_WIDTH - 8.0, 17.0),
            );
            painter.rect_filled(hover_badge_rect, 2.0, Color32::from_rgb(30, 45, 65));
            painter.rect_stroke(
                hover_badge_rect,
                2.0,
                Stroke::new(1.0_f32, Color32::from_rgb(100, 180, 255)),
                egui::StrokeKind::Middle,
            );
            painter.text(
                hover_badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("{hover_price:.prec$}", prec = price_prec),
                fonts::NUMBER,
                Color32::from_rgb(180, 220, 255),
            );
        }
    }

    // Current price dashed line and axis badge
    if show_current_price {
        let cur_y = price_to_y(latest.close);
        painter.line_segment(
            [
                Pos2::new(plot_rect.left(), cur_y),
                Pos2::new(plot_rect.right() + 4.0, cur_y),
            ],
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 215, 0, 180), // Gold
            ),
        );

        let badge_rect = Rect::from_center_size(
            Pos2::new(
                plot_rect.right() + PRICE_AXIS_WIDTH * 0.5,
                price_label_y(plot_rect, cur_y),
            ),
            egui::vec2(PRICE_AXIS_WIDTH - 8.0, 17.0),
        );
        painter.rect_filled(badge_rect, 2.0, Color32::from_rgb(45, 55, 75));
        painter.rect_stroke(
            badge_rect,
            2.0,
            Stroke::new(1.0_f32, Color32::from_rgb(255, 215, 0)),
            egui::StrokeKind::Middle,
        );
        painter.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{:.prec$}", latest.close, prec = price_prec),
            fonts::NUMBER,
            Color32::from_rgb(255, 225, 80),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_ticks() {
        let candles = generate_tick_candles(&[], 0.001, 0.2, 200);
        assert!(candles.is_empty());
    }

    #[test]
    fn test_single_trend_candles() {
        let pip = 0.001; // JPY pip
        let ticks = vec![
            (150.000, 1000),
            (150.005, 1001),
            (150.010, 1002),
            (150.015, 1003),
        ];
        let candles = generate_tick_candles(&ticks, pip, 0.2, 200);
        assert!(!candles.is_empty());
        assert_eq!(candles.last().unwrap().close, 150.015);
    }

    #[test]
    fn test_noise_cancellation() {
        let pip = 0.001;
        // Move up 0.1 pip, then down 0.1 pip (sub-threshold opposite move of same size)
        let ticks = vec![
            (150.000, 1000),
            (150.001, 1001), // +0.1 pip
            (150.000, 1002), // -0.1 pip (should cancel back to open)
            (150.005, 1003), // +0.5 pip
        ];
        let candles = generate_tick_candles(&ticks, pip, 0.2, 200);
        // The noise should have been absorbed
        assert!(!candles.is_empty());
        assert_eq!(candles.last().unwrap().close, 150.005);
    }

    #[test]
    fn test_draw_tick_candle_view_scaling_headless() {
        let ctx = egui::Context::default();
        let _ = crate::ui::test_support::run_headless(&ctx, Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), egui::vec2(600.0, 250.0));
                let painter = ui.painter_at(rect);
                let theme = ChartTheme::default();

                // Create 100 candles: past candles have a high price spike, recent are tight
                let mut candles = Vec::new();
                for i in 0..100 {
                    let base_price = if i < 20 { 160.0 } else { 150.0 };
                    candles.push(TickCandleBar {
                        open: base_price,
                        high: base_price + 0.005,
                        low: base_price - 0.005,
                        close: base_price + 0.002,
                        time_sec: 1000 + (i as i64),
                        is_minute_changed: i % 15 == 0,
                        is_confirmed: true,
                    });
                }

                // Render with standard bar width and verify no panics
                draw_tick_candle_view(
                    &painter,
                    rect,
                    &candles,
                    "Broker Test",
                    0,
                    0.01,
                    5.0,
                    true,
                    &theme,
                    Some(Pos2::new(300.0, 100.0)),
                );

                // Render with slim 1.0px bar width and hidden current price line
                draw_tick_candle_view(
                    &painter,
                    rect,
                    &candles,
                    "Broker Test",
                    0,
                    0.01,
                    1.0,
                    false,
                    &theme,
                    None,
                );
            });
        });
    }
}
