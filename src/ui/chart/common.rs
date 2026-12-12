use super::quote_path::ChartXAxisMode;
use crate::core::models::BrokerOverview;
use crate::core::types::{BrokerId, ConnectionState, FreshnessState, MonoNs, UtcMs};
use crate::ui::fonts;
use crate::ui::settings::ChartTimeDisplayMode;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Pos2, Rect, Stroke};

pub(super) const STRIP_HEIGHT: f32 = 20.0;
pub const CHART_HEADER_HEIGHT: f32 = STRIP_HEIGHT + 8.0;
pub const CHART_FOOTER_HEIGHT: f32 = 18.0;
pub const PRICE_AXIS_WIDTH: f32 = 88.0;

/// Crosshairs are painted manually, so respect the same layer as chart widgets.
pub(crate) fn chart_hover_pos(ui: &egui::Ui, rect: Rect) -> Option<Pos2> {
    ui.ctx()
        .pointer_hover_pos()
        .filter(|_| ui.rect_contains_pointer(rect))
}

#[must_use]
pub fn chart_plot_rect(rect: Rect, header_height: f32) -> Rect {
    let left = rect.left() + 2.0;
    let right = (rect.right() - PRICE_AXIS_WIDTH).max(left + 1.0);
    let top = (rect.top() + header_height).min(rect.bottom() - 1.0);
    let bottom = (rect.bottom() - CHART_FOOTER_HEIGHT).max(top + 1.0);
    Rect::from_min_max(Pos2::new(left, top), Pos2::new(right, bottom))
}

#[must_use]
pub fn is_live(broker: &BrokerOverview) -> bool {
    broker.health.connection == ConnectionState::Connected
        && broker.health.data_freshness == FreshnessState::Live
}

#[must_use]
pub fn fixed_time_window(now_mono: MonoNs, visible_seconds: u64) -> (u64, u64) {
    let span_ns = visible_seconds.max(1).saturating_mul(1_000_000_000);
    (now_mono.0.saturating_sub(span_ns), now_mono.0)
}

#[must_use]
pub fn x_axis_coordinate(
    mode: ChartXAxisMode,
    rect: Rect,
    sample_index: usize,
    sample_count: usize,
    mono_ns: MonoNs,
    now_mono: MonoNs,
    visible_seconds: u64,
    visible_ticks: usize,
) -> Option<f32> {
    match mode {
        ChartXAxisMode::ReceiveTime => {
            let (start_ns, end_ns) = fixed_time_window(now_mono, visible_seconds);
            if mono_ns.0 < start_ns || mono_ns.0 > end_ns {
                return None;
            }
            let span_ns = end_ns.saturating_sub(start_ns).max(1);
            Some(
                rect.left()
                    + (mono_ns.0.saturating_sub(start_ns) as f64 / span_ns as f64) as f32
                        * rect.width(),
            )
        }
        ChartXAxisMode::TickCount => {
            let slots = visible_ticks.max(1);
            let first_visible = sample_count.saturating_sub(slots);
            if sample_index < first_visible {
                return None;
            }
            if slots == 1 {
                return Some(rect.right());
            }
            let shown_count = sample_count - first_visible;
            let slot_index = slots - shown_count + sample_index - first_visible;
            Some(rect.left() + slot_index as f32 / (slots - 1) as f32 * rect.width())
        }
    }
}

/// Keep the last few price labels legible even with the broker panel expanded.
pub(super) fn grid_steps(plot: Rect, preferred: i32) -> i32 {
    ((plot.height() / 23.0) as i32).clamp(1, preferred)
}

pub(super) fn info_strip(painter: &egui::Painter, rect: Rect) {
    let mut strip = rect;
    strip.set_height(STRIP_HEIGHT);
    painter.rect_filled(
        strip,
        egui::CornerRadius {
            nw: 6,
            ne: 6,
            ..Default::default()
        },
        crate::ui::style::LOW.gamma_multiply(0.4),
    );
    painter.hline(
        strip.x_range(),
        strip.bottom(),
        Stroke::new(1.0, crate::ui::style::DIVIDER),
    );
}

/// Align all time captions in the space already reserved for the footer.
pub(super) fn footer_y(plot: Rect) -> f32 {
    plot.bottom() + CHART_FOOTER_HEIGHT * 0.5
}

/// Centre a caption on its sample, keeping both ends inside the time axis.
pub(super) fn caption_left(plot: Rect, center: f32, width: f32) -> f32 {
    (center - width * 0.5)
        .min(plot.right() - width)
        .max(plot.left())
}

pub(super) fn minute_width(painter: &egui::Painter) -> f32 {
    painter
        .layout_no_wrap("00:00".into(), fonts::NUMBER, Color32::WHITE)
        .size()
        .x
}

pub(super) fn price_label_y(plot: Rect, y: f32) -> f32 {
    // Keep the lower half of the price label clear of the time axis.
    y.min(plot.bottom() - CHART_FOOTER_HEIGHT * 0.5)
}

/// Centre the shorter Mono line in the JP line. A bottom-aligned text
/// section would drop the prices relative to the broker names.
pub(super) fn legend_text(name: String, numbers: &str, suffix: &str, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(name, fonts::LEGEND, color);
    if !numbers.is_empty() {
        let mut numeric = TextFormat::simple(fonts::NUMBER, color);
        numeric.valign = egui::Align::Center;
        job.append(numbers, 6.0, numeric);
    }
    if !suffix.is_empty() {
        job.append(suffix, 5.0, TextFormat::simple(fonts::LEGEND, color));
    }
    job
}

/// Lay out at most two rows using the final advances of each text run.
pub(super) fn draw_legend(
    painter: &egui::Painter,
    rect: Rect,
    entries: impl Iterator<Item = (BrokerId, Color32, LayoutJob)>,
    ui: Option<&egui::Ui>,
) -> (Option<BrokerId>, f32) {
    let mut clicked = None;
    let mut cursor = rect.min + egui::vec2(10.0, STRIP_HEIGHT * 0.5);
    let mut wrapped = false;
    let mut hidden = 0;
    for (id, color, label) in entries {
        let galley = painter.layout_job(label);
        let width = galley.size().x + 12.0;
        if cursor.x + width > rect.right() - 38.0 {
            if wrapped || width > rect.width() - 48.0 {
                hidden += 1;
                continue;
            }
            cursor.x = rect.left() + 10.0;
            cursor.y += STRIP_HEIGHT;
            wrapped = true;
        }
        if let Some(ui) = ui {
            let hit =
                Rect::from_min_size(cursor - egui::vec2(6.0, 9.0), egui::vec2(width + 6.0, 18.0));
            let response = ui
                .interact(
                    hit,
                    ui.make_persistent_id(("legend", id)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("クリックで表示・非表示を切り替え（比較用に最低2社を表示）");
            if response.hovered() {
                painter.rect_filled(hit, 4.0, crate::ui::style::HIGH);
            }
            if response.clicked() {
                clicked = Some(id);
            }
        }
        painter.rect_filled(
            Rect::from_center_size(cursor, egui::vec2(8.0, 8.0)),
            2.5,
            color,
        );
        painter.galley(
            cursor + egui::vec2(9.0, -galley.size().y * 0.5),
            galley,
            Color32::WHITE,
        );
        cursor.x += width + 12.0;
    }
    if hidden > 0 {
        painter.text(
            rect.right_top() + egui::vec2(-6.0, STRIP_HEIGHT * 0.5),
            egui::Align2::RIGHT_CENTER,
            format!("+{hidden}"),
            fonts::SMALL,
            crate::ui::style::MUTED,
        );
    }
    let height = CHART_HEADER_HEIGHT + if wrapped { STRIP_HEIGHT } else { 0.0 };
    (clicked, height)
}

#[test]
fn legend_only_reserves_a_second_row_when_it_wraps() {
    let ctx = egui::Context::default();
    crate::ui::test_support::run_headless(&ctx, egui::RawInput::default(), |ui| {
        let height = |width| {
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 180.0));
            let entries = (1..=3).map(|id| {
                (
                    id,
                    Color32::RED,
                    legend_text(format!("Broker {id}"), "", "", Color32::WHITE),
                )
            });
            draw_legend(ui.painter(), rect, entries, None).1
        };
        assert_eq!(height(800.0), CHART_HEADER_HEIGHT);
        assert_eq!(height(160.0), CHART_HEADER_HEIGHT + STRIP_HEIGHT);
    });
}

#[must_use]
pub fn price_decimals_for_pip(pip_size: f64) -> usize {
    if !pip_size.is_finite() || pip_size <= 0.0 {
        return 3;
    }
    ((-pip_size.log10()).round() as i32 + 1).clamp(3, 6) as usize
}

/// Resolves the timezone offset in milliseconds and mode label for chart clock and timestamps.
///
/// Rules:
/// - Realtime trade mode (`!is_replay`): Always fixed to JST (UTC+9, 32400s).
/// - Replay verification mode (`is_replay`):
///   - `ChartTimeDisplayMode::Jst`: Fixed to JST (UTC+9).
///   - `ChartTimeDisplayMode::Server`: Broker's server time based on `active_utc_offset_sec` (e.g. UTC+2/UTC+3).
#[must_use]
pub fn resolve_chart_offset_ms(
    mode: ChartTimeDisplayMode,
    is_replay: bool,
    broker_id: BrokerId,
    broker_overviews: &[BrokerOverview],
) -> (i64, &'static str) {
    if !is_replay || mode == ChartTimeDisplayMode::Jst {
        (9 * 3600 * 1000, "JST")
    } else {
        let offset_sec = broker_overviews
            .iter()
            .find(|b| b.broker_id == broker_id)
            .map(|b| b.active_utc_offset_sec)
            .or_else(|| broker_overviews.first().map(|b| b.active_utc_offset_sec))
            .unwrap_or(7200);
        (i64::from(offset_sec) * 1000, "SERVER")
    }
}

/// Draws an interactive clock and 00-second progress badge at the bottom-right corner of the chart.
///
/// Features:
/// - Realtime / replay current time in HH:MM:SS format (clean digits without J/U suffix)
/// - Progress bar indicating progress towards next :00 second
/// - Visual warning tint at 55-59s, flash on :00s
/// - Realtime: Fixed to JST (no toggling)
/// - Replay: Clickable to toggle between JST and SERVER time
pub fn draw_chart_clock_badge(
    ui: Option<&mut egui::Ui>,
    painter: &egui::Painter,
    plot_rect: Rect,
    chart_rect: Rect,
    display_now_utc: UtcMs,
    is_replay: bool,
    time_mode: &mut ChartTimeDisplayMode,
    target_broker: BrokerId,
    broker_overviews: &[BrokerOverview],
) {
    let axis_left = plot_rect.right();
    let axis_right = chart_rect.right();
    if axis_right <= axis_left + 24.0 {
        return;
    }

    let badge_left = axis_left + 2.0;
    let badge_right = axis_right - 2.0;
    let badge_top = plot_rect.bottom() + 1.0;
    let badge_bottom = chart_rect.bottom() - 1.0;
    if badge_bottom <= badge_top {
        return;
    }
    let badge_rect = Rect::from_min_max(
        Pos2::new(badge_left, badge_top),
        Pos2::new(badge_right, badge_bottom),
    );

    let display_ms = display_now_utc.0;
    let now_utc_ms = if display_ms > 0 {
        display_ms
    } else {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    };

    let (offset_ms, mode_label) =
        resolve_chart_offset_ms(*time_mode, is_replay, target_broker, broker_overviews);
    let local_ms = now_utc_ms + offset_ms;
    let ms_of_day = local_ms.rem_euclid(86_400_000);
    let hrs = ms_of_day / 3_600_000;
    let mins = (ms_of_day % 3_600_000) / 60_000;
    let secs = (ms_of_day % 60_000) / 1_000;
    let millis = ms_of_day % 1_000;

    let progress = (secs as f32 + millis as f32 / 1000.0) / 60.0;
    let is_flash = secs == 0 && millis < 800;
    let is_warning = secs >= 55;

    let (bg_color, stroke_color, bar_color, text_color) = if is_flash {
        (
            Color32::from_rgb(18, 55, 32),
            Color32::from_rgb(70, 230, 130),
            Color32::from_rgb(70, 230, 130),
            Color32::from_rgb(220, 255, 230),
        )
    } else if is_warning {
        (
            Color32::from_rgb(45, 35, 12),
            Color32::from_rgb(230, 180, 50),
            Color32::from_rgb(230, 180, 50),
            Color32::from_rgb(255, 235, 150),
        )
    } else {
        (
            Color32::from_rgb(16, 22, 32),
            Color32::from_rgb(45, 60, 85),
            Color32::from_rgb(60, 110, 180),
            Color32::from_rgb(220, 235, 255),
        )
    };

    painter.rect_filled(badge_rect, 2.0, bg_color);
    painter.rect_stroke(
        badge_rect,
        2.0,
        Stroke::new(1.0_f32, stroke_color),
        egui::StrokeKind::Middle,
    );

    const PROGRESS_HEIGHT: f32 = 2.0;
    let bar_w = (badge_rect.width() * progress).clamp(0.0, badge_rect.width());
    if bar_w > 0.0 {
        let bar_rect = Rect::from_min_max(
            Pos2::new(badge_rect.left(), badge_rect.bottom() - PROGRESS_HEIGHT),
            Pos2::new(badge_rect.left() + bar_w, badge_rect.bottom()),
        );
        painter.rect_filled(bar_rect, 0.0, bar_color);
    }

    let time_text = format!("{hrs:02}:{mins:02}:{secs:02}");
    painter.text(
        badge_rect.center() - egui::vec2(0.0, PROGRESS_HEIGHT * 0.5),
        egui::Align2::CENTER_CENTER,
        time_text,
        fonts::NUMBER,
        text_color,
    );

    if let Some(ui) = ui {
        let response = ui.interact(
            badge_rect,
            ui.make_persistent_id("chart_clock_badge_interactive"),
            egui::Sense::click(),
        );
        if is_replay && response.clicked() {
            *time_mode = match *time_mode {
                ChartTimeDisplayMode::Jst => ChartTimeDisplayMode::Server,
                ChartTimeDisplayMode::Server => ChartTimeDisplayMode::Jst,
            };
        }
        let current_mode = *time_mode;
        response.on_hover_ui(|ui| {
            let remaining = 60 - secs;
            let hover_text = if is_replay {
                let next_mode = match current_mode {
                    ChartTimeDisplayMode::Jst => "SERVER時間 (MT5時間)",
                    ChartTimeDisplayMode::Server => "JST (日本時間)",
                };
                format!(
                    "リプレイ時刻: {hrs:02}:{mins:02}:{secs:02}.{millis:03} ({mode_label})\n[クリック] {next_mode} に切替\n次の00秒まで: あと {remaining} 秒\n※55〜59秒で黄色に予告、00秒ジャストで緑にフラッシュします"
                )
            } else {
                format!(
                    "現在時刻: {hrs:02}:{mins:02}:{secs:02}.{millis:03} (JST)\n次の00秒まで: あと {remaining} 秒\n※55〜59秒で黄色に予告、00秒ジャストで緑にフラッシュします"
                )
            };
            ui.label(hover_text);
        });
    }
}
