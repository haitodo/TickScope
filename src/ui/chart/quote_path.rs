use super::common::{
    caption_left, chart_plot_rect, draw_legend, footer_y, grid_steps, is_live, legend_text,
    price_decimals_for_pip, price_label_y, x_axis_coordinate,
};
use super::theme::{broker_color_for_name, dim_color, ChartTheme};
use crate::core::models::{BrokerOverview, RealtimeQuotePoint};
use crate::core::types::{BrokerId, ConnectionState, FreshnessState, MonoNs};
use crate::ui::{fonts, style};
use egui::{Pos2, Rect, Stroke};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChartXAxisMode {
    #[default]
    ReceiveTime,
    TickCount,
}

#[derive(Clone, Copy)]
struct M4Bucket {
    col: i32,
    count: usize,
    first: Pos2,
    min_idx: usize,
    min: Pos2,
    max_idx: usize,
    max: Pos2,
    last_idx: usize,
    last: Pos2,
}

/// Spike-preserving M4 pixel-column line decimator `(first, min, max, last)`.
///
/// Compresses arbitrarily dense tick bursts falling into the same physical pixel column
/// to at most 4 chronological extrema points, preserving 100% of single-tick high/low spikes
/// while eliminating sub-pixel miter/feathering vertex explosion and overdraw.
pub(crate) struct M4LineDecimator {
    ppp: f32,
    eps: f32,
    active: Option<M4Bucket>,
    last_raw: Option<Pos2>,
}

impl M4LineDecimator {
    #[inline]
    pub fn new(pixels_per_point: f32) -> Self {
        let ppp = pixels_per_point.max(1.0);
        Self {
            ppp,
            eps: 0.2 / ppp,
            active: None,
            last_raw: None,
        }
    }

    #[inline]
    fn push_distinct(out: &mut Vec<Pos2>, pt: Pos2, eps: f32) {
        if let Some(prev) = out.last() {
            if (prev.x - pt.x).abs() <= eps && (prev.y - pt.y).abs() <= eps {
                return;
            }
        }
        out.push(pt);
    }

    #[inline]
    fn flush_bucket(bucket: &M4Bucket, out: &mut Vec<Pos2>, eps: f32, is_final: bool) {
        Self::push_distinct(out, bucket.first, eps);
        if bucket.count >= 2 {
            let (idx1, p1, idx2, p2) = if bucket.min_idx <= bucket.max_idx {
                (bucket.min_idx, bucket.min, bucket.max_idx, bucket.max)
            } else {
                (bucket.max_idx, bucket.max, bucket.min_idx, bucket.min)
            };
            if idx1 > 0 && idx1 < bucket.last_idx {
                Self::push_distinct(out, p1, eps);
            }
            if idx2 > 0 && idx2 < bucket.last_idx && idx2 != idx1 {
                Self::push_distinct(out, p2, eps);
            }
            if is_final {
                if let Some(prev) = out.last_mut() {
                    if (prev.x - bucket.last.x).abs() <= eps
                        && (prev.y - bucket.last.y).abs() <= eps
                    {
                        *prev = bucket.last;
                    } else {
                        out.push(bucket.last);
                    }
                } else {
                    out.push(bucket.last);
                }
            } else {
                Self::push_distinct(out, bucket.last, eps);
            }
        } else if is_final {
            if let Some(prev) = out.last_mut() {
                *prev = bucket.last;
            }
        }
    }

    #[inline]
    pub fn push(&mut self, pt: Pos2, out: &mut Vec<Pos2>) {
        self.last_raw = Some(pt);
        let col = (pt.x * self.ppp).floor() as i32;
        if let Some(ref mut b) = self.active {
            if b.col == col {
                let idx = b.count;
                b.count += 1;
                if pt.y < b.min.y {
                    b.min = pt;
                    b.min_idx = idx;
                }
                if pt.y > b.max.y {
                    b.max = pt;
                    b.max_idx = idx;
                }
                b.last = pt;
                b.last_idx = idx;
                return;
            }
            Self::flush_bucket(b, out, self.eps, false);
        }
        self.active = Some(M4Bucket {
            col,
            count: 1,
            first: pt,
            min_idx: 0,
            min: pt,
            max_idx: 0,
            max: pt,
            last_idx: 0,
            last: pt,
        });
    }

    #[inline]
    pub fn finish(mut self, out: &mut Vec<Pos2>) -> Option<Pos2> {
        if let Some(b) = self.active.take() {
            Self::flush_bucket(&b, out, self.eps, true);
        }
        self.last_raw
    }
}

pub fn advance_chart_anchor(
    chart_anchor: &mut Option<f64>,
    center_price: f64,
    half_span: f64,
    deadzone_pct: f64,
) -> f64 {
    if let Some(anchor) = chart_anchor {
        let delta = center_price - *anchor;
        // If price moved far outside the visible range (e.g. seek / market jump), snap immediately
        if delta.abs() > half_span * 3.0 {
            *anchor = center_price;
            return center_price;
        }
        let deadzone_half = half_span * (1.0 - deadzone_pct.clamp(0.0, 0.95));
        let required_shift = (delta.abs() - deadzone_half).max(0.0) * delta.signum();
        // Move at most 12% of the visible range per repaint. This keeps a
        // large price move visible without replacing the whole chart at once.
        let max_step = half_span * 0.12;
        *anchor += required_shift.clamp(-max_step, max_step);
        *anchor
    } else {
        *chart_anchor = Some(center_price);
        center_price
    }
}

/// Realtime Quote Path Chart with explicit visible brokers list
pub fn draw_realtime_quote_path_chart_with_visibility(
    painter: &egui::Painter,
    rect: Rect,
    quote_points: &[RealtimeQuotePoint],
    broker_overviews: &[BrokerOverview],
    visible_broker_ids: Option<&[BrokerId]>,
    selected_pair: (BrokerId, BrokerId),
    x_axis_mode: ChartXAxisMode,
    now_mono: MonoNs,
    visible_seconds: u64,
    visible_ticks: usize,
    pip_size: f64,
    fixed_follow_span_pips: f64,
    deadzone_pct: f64,
    chart_anchor: &mut Option<f64>,
    theme: &ChartTheme,
) {
    painter.rect_filled(rect, 4.0, theme.bg_color);

    if quote_points.is_empty() {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "気配値の受信待ち",
            fonts::BODY,
            style::MUTED,
        );
        return;
    }

    let latest_mid = quote_points.last().and_then(|p| {
        p.consensus_mid.or_else(|| {
            broker_overviews
                .iter()
                .find_map(|b| p.broker_mids.get(&b.broker_id).copied())
        })
    });

    let Some(center_price) = latest_mid else {
        return;
    };

    let pip_size = pip_size.max(f64::EPSILON);
    let half_span = (fixed_follow_span_pips * pip_size / 2.0).max(f64::EPSILON);
    let anchor = advance_chart_anchor(chart_anchor, center_price, half_span, deadzone_pct);

    let chart_min = anchor - half_span;
    let chart_max = anchor + half_span;
    let price_range = chart_max - chart_min;
    let price_decimals = price_decimals_for_pip(pip_size);
    let mut ordered_brokers: Vec<(usize, &BrokerOverview)> = broker_overviews
        .iter()
        .enumerate()
        .filter(|(_, broker)| visible_broker_ids.is_none_or(|v| v.contains(&broker.broker_id)))
        .collect();
    if let Some(ids) = visible_broker_ids {
        ordered_brokers.sort_by_key(|(_, b)| ids.iter().position(|&id| id == b.broker_id));
    }
    let highlighted = |id| id == selected_pair.0 || id == selected_pair.1;
    super::common::info_strip(painter, rect);
    let (_, header_height) = draw_legend(
        painter,
        rect,
        ordered_brokers.iter().map(|(index, broker)| {
            let role = if broker.broker_id == selected_pair.0 {
                "A  "
            } else if broker.broker_id == selected_pair.1 {
                "B  "
            } else {
                ""
            };
            let quote = broker.latest_quote.as_ref().map_or_else(
                || "—".to_string(),
                |q| format!("{:.*}", price_decimals, q.mid),
            );
            let state = match broker.health.connection {
                ConnectionState::Disconnected => "切断",
                ConnectionState::Connecting => "接続中",
                ConnectionState::Connected => match broker.health.data_freshness {
                    FreshnessState::Live => "",
                    FreshnessState::Stale => "遅延",
                    FreshnessState::Unknown => "待機",
                },
            };
            let text = if !state.is_empty() {
                style::WARNING
            } else if highlighted(broker.broker_id) {
                style::TEXT
            } else {
                style::MUTED
            };
            (
                broker.broker_id,
                broker_color_for_name(theme, Some(&broker.name), *index),
                legend_text(format!("{role}{}", broker.name), &quote, state, text),
            )
        }),
        None,
    );

    let plot_rect = chart_plot_rect(rect, header_height);

    let price_to_y = |p: f64| -> f32 {
        let normalized = (chart_max - p) / price_range;
        plot_rect.top() + (normalized as f32) * plot_rect.height()
    };

    // Batch horizontal and vertical grid lines into a single unfeathered Mesh draw call
    let ppp = painter.ctx().pixels_per_point().max(1.0);
    let px = 1.0 / ppp;
    let snap_1pt = |center: f32| -> (f32, f32) {
        let start = ((center - 0.5) * ppp).round() / ppp;
        let span = ((1.0 * ppp).round() / ppp).max(px);
        (start, start + span)
    };
    let mut grid_mesh = egui::Mesh::default();
    let grid_steps = grid_steps(plot_rect, 5);
    grid_mesh.vertices.reserve((grid_steps as usize + 8) * 4);
    grid_mesh.indices.reserve((grid_steps as usize + 8) * 6);

    for i in 0..=grid_steps {
        let p = chart_min + (price_range / f64::from(grid_steps)) * f64::from(i);
        let y = price_to_y(p);
        let (y0, y1) = snap_1pt(y);
        grid_mesh.add_colored_rect(
            Rect::from_min_max(
                Pos2::new(plot_rect.left(), y0),
                Pos2::new(plot_rect.right(), y1),
            ),
            theme.grid_color,
        );
        painter.text(
            Pos2::new(rect.right() - 10.0, price_label_y(plot_rect, y)),
            egui::Align2::RIGHT_CENTER,
            format!("{p:.price_decimals$}"),
            fonts::NUMBER,
            crate::ui::style::TEXT_AXIS,
        );
    }

    // Label positions use the same time/tick span as the plotted samples.
    let (span, unit) = match x_axis_mode {
        ChartXAxisMode::ReceiveTime => {
            let (start, end) = super::common::fixed_time_window(now_mono, visible_seconds);
            ((end - start) as f64 / 1e9, "s")
        }
        ChartXAxisMode::TickCount => (visible_ticks.saturating_sub(1) as f64, " ticks"),
    };
    let divisions = (plot_rect.width() / 125.0).clamp(2.0, 6.0) as i32;
    let mut last_offset = 0;
    for i in 1..=divisions {
        let offset = (span * f64::from(i) / f64::from(divisions)).round() as u64;
        if offset <= last_offset || offset as f64 > span {
            continue;
        }
        last_offset = offset;
        let x = plot_rect.right() - plot_rect.width() * (offset as f64 / span) as f32;
        let (x0, x1) = snap_1pt(x);
        grid_mesh.add_colored_rect(
            Rect::from_min_max(
                Pos2::new(x0, plot_rect.top()),
                Pos2::new(x1, plot_rect.bottom()),
            ),
            theme.grid_color,
        );
        let label = painter.layout_no_wrap(format!("-{offset}{unit}"), fonts::NUMBER, style::MUTED);
        let left = caption_left(plot_rect, x, label.size().x);
        painter.galley(
            Pos2::new(left, footer_y(plot_rect) - label.size().y * 0.5),
            label,
            style::MUTED,
        );
    }
    painter.text(
        Pos2::new(plot_rect.right(), footer_y(plot_rect)),
        egui::Align2::RIGHT_CENTER,
        "現在",
        fonts::LEGEND,
        style::TEXT_AXIS,
    );

    let painter = painter.with_clip_rect(plot_rect.expand2(egui::vec2(4.0, 0.0)));
    if !grid_mesh.is_empty() {
        painter.add(egui::Shape::mesh(grid_mesh));
    }
    ordered_brokers.sort_by_key(|(_, broker)| highlighted(broker.broker_id));
    // Skip out-of-window points once via binary search / offset instead of scanning all
    // points once per broker plus once for consensus.
    let first_visible_idx = match x_axis_mode {
        ChartXAxisMode::ReceiveTime => {
            let (start_ns, _) = super::common::fixed_time_window(now_mono, visible_seconds);
            quote_points.partition_point(|p| p.mono_ns.0 < start_ns)
        }
        ChartXAxisMode::TickCount => quote_points.len().saturating_sub(visible_ticks.max(1)),
    };
    let visible_slice = &quote_points[first_visible_idx..];
    let decimated_cap = (((plot_rect.width() * ppp).ceil() as usize).saturating_mul(2))
        .clamp(16, visible_slice.len().max(16));

    // Draw background brokers first. The selected pair is drawn last in full
    // color, while every broker keeps the same line width.
    for (index, broker) in &ordered_brokers {
        let selected = highlighted(broker.broker_id);
        let color = broker_color_for_name(theme, Some(&broker.name), *index);
        let line_color = if selected {
            color
        } else {
            dim_color(color, if is_live(broker) { 155 } else { 70 })
        };
        let mut points: Vec<Pos2> = Vec::with_capacity(decimated_cap);
        let mut decimator = M4LineDecimator::new(ppp);
        let mut last_x = f32::NEG_INFINITY;
        for (rel_index, pt) in visible_slice.iter().enumerate() {
            let sample_index = first_visible_idx + rel_index;
            if let Some(&mid) = pt
                .broker_mids
                .get(&broker.broker_id)
                .filter(|m| m.is_finite())
            {
                if let Some(x) = x_axis_coordinate(
                    x_axis_mode,
                    plot_rect,
                    sample_index,
                    quote_points.len(),
                    pt.mono_ns,
                    now_mono,
                    visible_seconds,
                    visible_ticks,
                ) {
                    // Defensive guard: never draw line segments backwards in time
                    if x >= last_x {
                        decimator.push(Pos2::new(x, price_to_y(mid)), &mut points);
                        last_x = x;
                    }
                }
            }
        }
        let last_point = decimator.finish(&mut points);
        if points.len() >= 2 {
            painter.add(egui::Shape::line(points, Stroke::new(1.4, line_color)));
        }
        if let Some(point) = last_point {
            painter.circle_filled(point, if selected { 3.5 } else { 2.0 }, line_color);
        }
    }

    // Draw Broker Median (consensus_mid) as one continuous line.
    {
        let mut points: Vec<Pos2> = Vec::with_capacity(decimated_cap);
        let mut decimator = M4LineDecimator::new(ppp);
        let mut last_x = f32::NEG_INFINITY;
        for (rel_index, pt) in visible_slice.iter().enumerate() {
            let index = first_visible_idx + rel_index;
            if let Some(mid) = pt.consensus_mid.filter(|m| m.is_finite()) {
                if let Some(x) = x_axis_coordinate(
                    x_axis_mode,
                    plot_rect,
                    index,
                    quote_points.len(),
                    pt.mono_ns,
                    now_mono,
                    visible_seconds,
                    visible_ticks,
                ) {
                    // Defensive guard: never draw line segments backwards in time
                    if x >= last_x {
                        decimator.push(Pos2::new(x, price_to_y(mid)), &mut points);
                        last_x = x;
                    }
                }
            }
        }
        let _ = decimator.finish(&mut points);
        if points.len() >= 2 {
            painter.add(egui::Shape::line(
                points,
                Stroke::new(1.0_f32, dim_color(theme.median_line, 145)),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_anchor_limits_a_large_recenter_to_one_small_step() {
        let mut anchor = Some(100.0);
        let next = advance_chart_anchor(&mut anchor, 120.0, 10.0, 0.4);

        assert!((next - 101.2).abs() < f64::EPSILON);
        assert_eq!(anchor, Some(next));
    }

    #[test]
    fn m4_decimator_preserves_single_tick_spikes_and_exact_endpoint() {
        let mut out = Vec::new();
        let mut dec = M4LineDecimator::new(1.5); // 150% HiDPI

        // 80 burst ticks all landing inside physical pixel column floor(100.0 * 1.5) = 150
        let base_x = 100.05_f32;
        for i in 0..80 {
            let y = match i {
                17 => 12.5,  // single-tick extreme high spike (minimum Y)
                53 => 288.0, // single-tick extreme low spike (maximum Y)
                79 => 143.75,
                _ => 150.0 + ((i % 5) as f32 - 2.0) * 0.5,
            };
            dec.push(Pos2::new(base_x + (i as f32) * 0.002, y), &mut out);
        }
        let expected_last = Pos2::new(base_x + 79.0 * 0.002, 143.75);
        let last = dec.finish(&mut out);

        assert_eq!(last, Some(expected_last));
        assert!(
            out.len() <= 4,
            "80 intra-pixel ticks must compress to at most 4 M4 points, got {}",
            out.len()
        );
        // Chronological order: first (~149.0) -> high spike (12.5) -> low spike (288.0) -> last (143.75)
        let high_pos = out
            .iter()
            .position(|p| (p.y - 12.5).abs() < f32::EPSILON)
            .expect("single-tick high spike must be preserved");
        let low_pos = out
            .iter()
            .position(|p| (p.y - 288.0).abs() < f32::EPSILON)
            .expect("single-tick low spike must be preserved");
        assert!(
            high_pos < low_pos,
            "chronological spike ordering must be preserved"
        );
        assert_eq!(out.last().copied(), Some(expected_last));
    }
}
