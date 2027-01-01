//! UI dashboard headless tests: T-S02.

use std::collections::HashMap;
use std::sync::Arc;
use tick_scope::core::models::*;
use tick_scope::core::types::*;
use tick_scope::state::snapshot::SnapshotExchange;
use tick_scope::ui::dashboard::DashboardApp;

fn run_headless(
    ctx: &egui::Context,
    input: egui::RawInput,
    ui_fn: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, ui_fn);
    output.textures_delta.clear();
    output
}

#[test]
fn test_ts02_ui_headless_render() {
    let run_id = RunId([1u8; 16]);
    let initial_snap = Arc::new(UiSnapshot {
        schema_revision: 1,
        snapshot_revision: 1,
        projection_revision: 1,
        run_id,
        built_mono_ns: MonoNs(100_000_000),
        processed_watermark_ns: MonoNs(100_000_000),
        display_now_utc: UtcMs(1000),
        active_pair: (1, 2),
        broker_overviews: vec![
            BrokerOverview {
                broker_id: 1,
                name: "OANDA".to_string(),
                symbol: "USDJPY".to_string(),
                latest_quote: Some(Quote {
                    tick_id: TickId {
                        broker_id: 1,
                        session_id: 1,
                        sequence: 1,
                    },
                    bid: 155.000,
                    ask: 155.003,
                    mid: 155.0015,
                    spread: 0.003,
                    rx_mono_ns: MonoNs(100_000_000),
                    utc_ms: Some(UtcMs(1000)),
                    is_warmup: false,
                    is_valid: true,
                }),
                min_spread: Some(0.002),
                max_spread: Some(0.005),
                health: HealthState::default(),
                tick_rate_1s: 10.0,
                active_utc_offset_sec: 10800,
                is_auto_offset: true,
            },
            BrokerOverview {
                broker_id: 2,
                name: "Axiory".to_string(),
                symbol: "USDJPY.pro".to_string(),
                latest_quote: Some(Quote {
                    tick_id: TickId {
                        broker_id: 2,
                        session_id: 1,
                        sequence: 1,
                    },
                    bid: 154.998,
                    ask: 155.001,
                    mid: 154.9995,
                    spread: 0.003,
                    rx_mono_ns: MonoNs(100_000_000),
                    utc_ms: Some(UtcMs(1000)),
                    is_warmup: false,
                    is_valid: true,
                }),
                min_spread: Some(0.001),
                max_spread: Some(0.004),
                health: HealthState::default(),
                tick_rate_1s: 12.0,
                active_utc_offset_sec: 7200,
                is_auto_offset: true,
            },
            BrokerOverview {
                broker_id: 3,
                name: "XM".to_string(),
                symbol: "USDJPY#".to_string(),
                latest_quote: None,
                min_spread: None,
                max_spread: None,
                health: HealthState::default(),
                tick_rate_1s: 0.0,
                active_utc_offset_sec: 0,
                is_auto_offset: false,
            },
        ],
        active_pair_comparison: Some(PairComparison {
            broker_a: 1,
            broker_b: 2,
            as_of_mono_ns: MonoNs(100_000_000),
            bid_diff: Some(0.002),
            ask_diff: Some(0.002),
            mid_diff: Some(0.002),
            spread_diff: Some(0.0),
            recent_diff_series: vec![DiffPoint {
                mono_ns: MonoNs(100_000_000),
                bid_diff: 0.002,
                ask_diff: 0.002,
                mid_diff: 0.002,
                spread_diff: 0.0,
            }],
            latest_match: None,
            ema_lead_lag_ms: None,
        }),
        active_candles: Some(CandleView {
            period_ms: 60000,
            slot_starts: vec![UtcMs(0), UtcMs(60000)],
            slots_by_broker: HashMap::new(),
        }),
        candle_views: HashMap::new(),
        diagnostics: Vec::new(),
        ..Default::default()
    });

    let exchange = Arc::new(SnapshotExchange::new(initial_snap));
    let mut app = DashboardApp::new(exchange, (1, 2)).with_show_broker_overview(true);

    // Headless egui Context
    let ctx = egui::Context::default();
    let raw_input = egui::RawInput::default();
    let _full_output = run_headless(&ctx, raw_input, |ui| {
        app.render_ui(ui);
    });

    assert_eq!(app.selected_pair(), (1, 2));
    app.set_selected_pair(1, 3);
    assert_eq!(app.selected_pair(), (1, 3));
}

#[test]
fn test_candlestick_chart_scaling_and_timeframe_selection() {
    let run_id = RunId([2u8; 16]);
    let mut candle_views = HashMap::new();

    // S10 candle view with single price candle (high == low == 155.200)
    let s10_view = CandleView {
        period_ms: 10000,
        slot_starts: vec![UtcMs(0)],
        slots_by_broker: {
            let mut m = HashMap::new();
            m.insert(
                1,
                vec![CandleSlot {
                    broker_id: 1,
                    segment_id: 1,
                    period_ms: 10000,
                    start_utc_ms: UtcMs(0),
                    state: SlotState::Active,
                    ohlc: Some(Ohlc {
                        open: 155.200,
                        high: 155.200,
                        low: 155.200,
                        close: 155.200,
                        open_key: (UtcMs(0), 1),
                        close_key: (UtcMs(0), 1),
                    }),
                    tick_count: 1,
                    revision: 1,
                    coverage: SlotCoverage::Full,
                }],
            );
            m
        },
    };
    candle_views.insert(10000, s10_view);

    let snap = Arc::new(UiSnapshot {
        schema_revision: 1,
        snapshot_revision: 1,
        projection_revision: 1,
        run_id,
        built_mono_ns: MonoNs(100_000_000),
        processed_watermark_ns: MonoNs(100_000_000),
        display_now_utc: UtcMs(1000),
        active_pair: (1, 2),
        broker_overviews: vec![BrokerOverview {
            broker_id: 1,
            name: "OANDA".to_string(),
            symbol: "USDJPY".to_string(),
            latest_quote: Some(Quote {
                tick_id: TickId {
                    broker_id: 1,
                    session_id: 1,
                    sequence: 1,
                },
                bid: 155.200,
                ask: 155.203,
                mid: 155.2015,
                spread: 0.003,
                rx_mono_ns: MonoNs(100_000_000),
                utc_ms: Some(UtcMs(1000)),
                is_warmup: false,
                is_valid: true,
            }),
            min_spread: Some(0.002),
            max_spread: Some(0.005),
            health: HealthState::default(),
            tick_rate_1s: 10.0,
            active_utc_offset_sec: 10800,
            is_auto_offset: true,
        }],
        active_pair_comparison: None,
        active_candles: None,
        candle_views,
        diagnostics: Vec::new(),
        ..Default::default()
    });

    let exchange = Arc::new(SnapshotExchange::new(snap));
    let mut app = DashboardApp::new(exchange, (1, 2));

    let ctx = egui::Context::default();
    let raw_input = egui::RawInput::default();
    let _ = run_headless(&ctx, raw_input, |ui| {
        app.render_ui(ui);
    });
}

#[test]
fn test_candlestick_fixed_slot_width_and_responsive_slots() {
    use tick_scope::ui::chart::{draw_candlestick_chart_multi, ChartTheme};
    use tick_scope::ui::settings::{
        DEFAULT_CANDLE_BAR_WIDTH, DEFAULT_TICK_CANDLE_BAR_WIDTH, VALID_CANDLE_BAR_WIDTHS,
        VALID_CANDLE_FIXED_PIPS,
    };

    assert_eq!(DEFAULT_CANDLE_BAR_WIDTH, 8.0);
    assert_eq!(DEFAULT_TICK_CANDLE_BAR_WIDTH, 2.0);
    assert_eq!(VALID_CANDLE_BAR_WIDTHS, [3.0, 4.0, 5.0, 6.0, 8.0, 10.0]);
    assert_eq!(VALID_CANDLE_FIXED_PIPS, [2.5, 5.0, 10.0, 25.0, 50.0]);

    let mut slots_by_broker = HashMap::new();
    let mut ohlc_slots = Vec::new();
    let mut slot_starts = Vec::new();

    for i in 0..60 {
        let utc = UtcMs(i * 1000);
        slot_starts.push(utc);
        ohlc_slots.push(CandleSlot {
            broker_id: 1,
            segment_id: 1,
            period_ms: 1000,
            start_utc_ms: utc,
            state: SlotState::Closed,
            ohlc: Some(Ohlc {
                open: 150.0 + (i as f64 * 0.01),
                high: 150.05 + (i as f64 * 0.01),
                low: 149.95 + (i as f64 * 0.01),
                close: 150.02 + (i as f64 * 0.01),
                open_key: (utc, 1),
                close_key: (utc, 1),
            }),
            tick_count: 5,
            revision: 1,
            coverage: SlotCoverage::Full,
        });
    }
    slots_by_broker.insert(1, ohlc_slots);

    let view = CandleView {
        period_ms: 1000,
        slot_starts,
        slots_by_broker,
    };

    let ctx = egui::Context::default();
    let _ = run_headless(&ctx, egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let theme = ChartTheme::default();

            // Test render on narrow rect (800x400) with 5px bar (Auto scale)
            let rect_narrow =
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(800.0, 400.0));
            let painter_narrow = ui.painter_at(rect_narrow);
            let mut anchor = None;
            let mut latch_narrow = None;
            draw_candlestick_chart_multi(
                &painter_narrow,
                rect_narrow,
                Some(&view),
                &[],
                5.0,
                tick_scope::ui::settings::CandlePriceScaleMode::Auto,
                tick_scope::ui::settings::CandleFollowCriteria::Median,
                0.01,
                &mut anchor,
                &mut latch_narrow,
                Some(150.0),
                1000,
                MonoNs(0),
                &theme,
            );

            // Test render on wide rect (1600x400) with 8px bar (Fixed scale 10 pips)
            let rect_wide =
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1600.0, 400.0));
            let painter_wide = ui.painter_at(rect_wide);
            let mut fixed_anchor = None;
            let mut latch_wide = None;
            draw_candlestick_chart_multi(
                &painter_wide,
                rect_wide,
                Some(&view),
                &[],
                8.0,
                tick_scope::ui::settings::CandlePriceScaleMode::Fixed(10.0),
                tick_scope::ui::settings::CandleFollowCriteria::Median,
                0.01,
                &mut fixed_anchor,
                &mut latch_wide,
                Some(150.0),
                1000,
                MonoNs(0),
                &theme,
            );
            assert!(
                fixed_anchor.is_some(),
                "Fixed scale should set chart anchor"
            );
        });
    });
}

#[test]
fn test_bottom_metric_shortcuts_and_cycling() {
    use tick_scope::ui::chart::BottomMetric;

    let run_id = RunId([3u8; 16]);
    let snap = Arc::new(UiSnapshot {
        schema_revision: 1,
        snapshot_revision: 1,
        projection_revision: 1,
        run_id,
        built_mono_ns: MonoNs(100_000_000),
        processed_watermark_ns: MonoNs(100_000_000),
        display_now_utc: UtcMs(1000),
        active_pair: (1, 2),
        broker_overviews: vec![],
        active_pair_comparison: None,
        active_candles: None,
        candle_views: HashMap::new(),
        diagnostics: Vec::new(),
        ..Default::default()
    });

    let exchange = Arc::new(SnapshotExchange::new(snap));
    let mut app = DashboardApp::new(exchange, (1, 2));

    assert_eq!(app.bottom_metric(), BottomMetric::TickCandle);

    let ctx = egui::Context::default();

    use egui::Key::*;
    for (key, shift, expected) in [
        (Num1, false, BottomMetric::QuotePath),
        (Num2, false, BottomMetric::TickCandle),
        (Q, false, BottomMetric::QuotePath),
        (Tab, false, BottomMetric::TickCandle),
        (Tab, true, BottomMetric::QuotePath),
    ]
    .into_iter()
    .chain(
        [Num3, Num4, Num5, Num6, Num7, Num8, Num9].map(|key| (key, false, BottomMetric::QuotePath)),
    ) {
        let modifiers = egui::Modifiers {
            shift,
            ..Default::default()
        };
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::ModifiersChanged(modifiers));
        for pressed in [true, false] {
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        let _ = run_headless(&ctx, input, |ui| app.render_ui(ui));
        assert_eq!(app.bottom_metric(), expected, "{key:?} shift={shift}");
    }
}

#[test]
fn test_all_bottom_metrics_render_headless() {
    use tick_scope::ui::chart::BottomMetric;

    let snap = Arc::new(UiSnapshot {
        active_pair: (1, 2),
        broker_overviews: vec![
            BrokerOverview {
                broker_id: 1,
                name: "Broker A".into(),
                active_utc_offset_sec: 7200,
                ..Default::default()
            },
            BrokerOverview {
                broker_id: 2,
                name: "Broker B".into(),
                ..Default::default()
            },
        ],
        tick_candles: HashMap::from([(
            1,
            vec![TickCandleBar {
                open: 150.0,
                high: 150.01,
                low: 150.0,
                close: 150.01,
                time_sec: 3600,
                is_confirmed: true,
                is_minute_changed: true,
            }],
        )]),
        realtime_quote_points: vec![RealtimeQuotePoint {
            mono_ns: MonoNs(0),
            broker_mids: BrokerMids::from([(1, 150.01)]),
            consensus_mid: Some(150.01),
        }],
        ..Default::default()
    });

    for size in [egui::vec2(800.0, 500.0), egui::vec2(1100.0, 750.0)] {
        let mut app = DashboardApp::new(Arc::new(SnapshotExchange::new(snap.clone())), (1, 2));
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let _ = run_headless(&ctx, input.clone(), |ui| app.render_ui(ui));
        for metric in BottomMetric::ALL {
            app.set_bottom_metric(metric);
            let output = run_headless(&ctx, input.clone(), |ui| app.render_ui(ui));
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.job.text.trim(),
                        egui::Rect::from_min_size(t.pos, t.galley.size()),
                    )),
                    _ => None,
                })
                .collect();
            assert!(!labels
                .iter()
                .any(|(t, _)| t.contains("Target") || t.contains("Indicator")));
            assert!(labels.iter().any(|(t, _)| *t == "Tick Candle"));
            assert!(labels.iter().any(|(t, _)| *t == "Quote Path"));
            let mid = labels.iter().find(|(t, _)| *t == "Mid").unwrap().1;
            let width = labels.iter().find(|(t, _)| t.ends_with(" px")).unwrap().1;
            assert!(mid.right() < width.left(), "Mid overlaps width at {size:?}");
            let shows_axis = labels.iter().any(|(t, _)| *t == "横軸");
            assert_eq!(shows_axis, metric == BottomMetric::QuotePath);
            if metric == BottomMetric::TickCandle {
                // 01:00 UTC is 10:00 in the live chart timezone.
                assert!(labels.iter().any(|(t, _)| *t == "10:00"));
            }
        }
        let mut state = app.current_ui_state();
        state.chart_timezone = tick_scope::ui::settings::ChartTimeZone::Server;
        app = app.with_is_replay(true).with_ui_state(&state);
        let output = run_headless(&ctx, input, |ui| app.render_ui(ui));
        assert!(output.shapes.iter().any(|s| matches!(
            &s.shape,
            egui::Shape::Text(text) if text.galley.job.text == "03:00"
        )));
    }
}

#[test]
fn lower_chart_tabs_and_divider_respond_to_pointer() {
    use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect, Shape};
    use tick_scope::ui::chart::BottomMetric;

    let exchange = Arc::new(SnapshotExchange::new(Arc::new(UiSnapshot::default())));
    let mut app = DashboardApp::new(exchange.clone(), (1, 2));
    let ctx = egui::Context::default();
    let frame = |app: &mut DashboardApp, events: Vec<Event>| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 750.0))),
            events,
            ..Default::default()
        };
        run_headless(&ctx, input, |ui| app.render_ui(ui))
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = frame(&mut app, vec![]);
    let output = frame(&mut app, vec![]);
    let tab = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(text)
                if text.galley.job.text.trim() == "Quote Path" && text.pos.y > 200.0 =>
            {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    let _ = frame(&mut app, vec![Event::PointerMoved(tab), button(tab, true)]);
    let _ = frame(&mut app, vec![button(tab, false)]);
    assert_eq!(app.bottom_metric(), BottomMetric::QuotePath);
    assert!(app.current_ui_state().show_candle_context);

    let handle = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Rect(r) if r.rect.size() == vec2(40.0, 3.0) => Some(r.rect.center()),
            _ => None,
        })
        .unwrap();
    let before = app.current_ui_state().chart_split;
    let destination = pos2(handle.x, handle.y - 110.0);
    let _ = frame(
        &mut app,
        vec![Event::PointerMoved(handle), button(handle, true)],
    );
    let _ = frame(&mut app, vec![Event::PointerMoved(destination)]);
    let _ = frame(&mut app, vec![button(destination, false)]);
    let state = app.current_ui_state();
    assert!(state.chart_split < before - 0.1);
    let restored = DashboardApp::new(exchange, (1, 2)).with_ui_state(&state);
    assert_eq!(restored.current_ui_state().chart_split, state.chart_split);
}

mod dashboard_controls {
    use super::*;
    use egui::{vec2, Context, Event, FullOutput, Key, Pos2, Rect, Shape};

    fn dashboard() -> DashboardApp {
        let snap = UiSnapshot {
            broker_overviews: (1..=3)
                .map(|id| BrokerOverview {
                    broker_id: id,
                    name: format!("Broker{id}"),
                    symbol: "USDJPY".into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        DashboardApp::new(Arc::new(SnapshotExchange::new(Arc::new(snap))), (1, 2))
    }

    fn frame(app: &mut DashboardApp, ctx: &Context, events: Vec<Event>) -> FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 750.0))),
            events,
            ..Default::default()
        };
        run_headless(ctx, input, |ui| app.render_ui(ui))
    }

    fn text_position(out: &FullOutput, label: &str) -> Pos2 {
        out.shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.job.text.trim() == label => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text {label}"))
    }

    fn click(app: &mut DashboardApp, ctx: &Context, pos: Pos2) {
        for pressed in [true, false] {
            frame(
                app,
                ctx,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    }

    fn open_settings(app: &mut DashboardApp, ctx: &Context) -> FullOutput {
        app.set_show_quick_settings(true);
        for _ in 0..3 {
            frame(app, ctx, vec![]);
        }
        frame(app, ctx, vec![])
    }

    fn broker_toggle(out: &FullOutput) -> Pos2 {
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().contains("3/3  ブローカー") => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("broker toggle")
    }

    #[test]
    fn compact_header_omits_the_symbol_and_keeps_the_panel_buttons_active() {
        let mut app = dashboard();
        let ctx = Context::default();
        frame(&mut app, &ctx, vec![]);
        let out = frame(&mut app, &ctx, vec![]);
        assert!(!out.shapes.iter().any(|s| matches!(&s.shape,
            Shape::Text(t) if t.galley.text().contains("USDJPY") && t.pos.y < 32.0)));
        let broker = broker_toggle(&out);
        let settings = text_position(&out, "設定");
        assert!(broker.y < 32.0 && settings.y < 32.0);
        click(&mut app, &ctx, broker);
        assert!(app.show_broker_overview());
        click(&mut app, &ctx, settings);
        assert!(app.show_quick_settings());
        assert!(!app.show_broker_overview());
    }

    #[test]
    fn broker_popup_preserves_chart_layout_and_closes_on_outside_click() {
        for replay in [false, true] {
            let mut app = dashboard().with_is_replay(replay);
            let ctx = Context::default();
            frame(&mut app, &ctx, vec![]);
            let before = frame(&mut app, &ctx, vec![]);
            let chart_positions = |out: &FullOutput| {
                ["ローソク足", "Broker1 [1]", "Tick Candle"].map(|label| text_position(out, label))
            };
            let positions = chart_positions(&before);
            let toggle = broker_toggle(&before);
            click(&mut app, &ctx, toggle);
            let open = frame(&mut app, &ctx, vec![]);
            assert_eq!(positions, chart_positions(&open));
            let covered_legend = text_position(&before, "Broker3 [3]");
            assert_eq!(
                ctx.layer_id_at(covered_legend).unwrap().order,
                egui::Order::Foreground
            );
            click(&mut app, &ctx, covered_legend);
            assert!(app.is_broker_visible(3));
            let third_a = egui::pos2(
                text_position(&open, "A").x,
                text_position(&open, "Broker3").y,
            );
            click(&mut app, &ctx, third_a);
            assert_eq!(app.selected_pair(), (3, 2));
            assert!(app.show_broker_overview());

            let outside = egui::pos2(550.0, 650.0);
            frame(&mut app, &ctx, vec![Event::PointerMoved(outside)]);
            assert!(app.show_broker_overview());
            click(&mut app, &ctx, outside);
            assert!(!app.show_broker_overview());
            assert_eq!(app.selected_pair(), (3, 2));
            let closed = frame(&mut app, &ctx, vec![]);
            assert_eq!(positions, chart_positions(&closed));
            click(&mut app, &ctx, toggle);
            assert!(app.show_broker_overview());
            click(&mut app, &ctx, toggle);
            assert!(!app.show_broker_overview());
        }
    }

    #[test]
    fn broker_popup_stays_open_for_its_actions_menu() {
        let mut app = dashboard();
        let ctx = Context::default();
        frame(&mut app, &ctx, vec![]);
        let out = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, text_position(&out, "Broker3 [3]"));
        assert!(!app.is_broker_visible(3));
        click(&mut app, &ctx, text_position(&out, "MT5"));
        let mt5 = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, text_position(&mt5, "ブローカー一覧で変更"));
        let list = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, text_position(&list, "操作"));
        let menu = frame(&mut app, &ctx, vec![]);
        click(&mut app, &ctx, text_position(&menu, "すべての業者を表示"));
        assert!(app.is_broker_visible(3));
        assert!(app.show_broker_overview());
        for (key, open) in [(Key::Escape, false), (Key::B, true), (Key::B, false)] {
            let events = [true, false]
                .map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                })
                .to_vec();
            frame(&mut app, &ctx, events);
            assert_eq!(app.show_broker_overview(), open);
        }
    }

    #[test]
    fn legend_can_restore_a_hidden_broker_at_the_same_position() {
        let mut app = dashboard();
        let ctx = Context::default();
        frame(&mut app, &ctx, vec![]);
        let out = frame(&mut app, &ctx, vec![]);
        let p = text_position(&out, "Broker1 [1]");
        click(&mut app, &ctx, p);
        assert!(!app.is_broker_visible(1));
        assert_ne!(app.selected_pair().0, 1);
        let hidden = frame(&mut app, &ctx, vec![]);
        assert_eq!(p, text_position(&hidden, "Broker1 [1]"));
        click(&mut app, &ctx, p);
        assert!(app.is_broker_visible(1));
    }

    #[test]
    fn settings_cancel_discards_edits_and_save_persists_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut app = dashboard().with_ui_state_path(path.clone());
        let ctx = Context::default();
        let before = app.current_ui_state();
        for (button, save) in [("キャンセル", false), ("設定を保存", true)] {
            let out = open_settings(&mut app, &ctx);
            click(&mut app, &ctx, text_position(&out, "常に最前面に表示"));
            click(&mut app, &ctx, text_position(&out, "最小化して起動"));
            click(&mut app, &ctx, text_position(&out, "Broker1"));
            assert_eq!(app.always_on_top(), before.always_on_top);
            assert!(app.is_broker_visible(1));
            click(&mut app, &ctx, text_position(&out, button));
            assert!(!app.show_quick_settings());
            let state = app.current_ui_state();
            assert_eq!(state.always_on_top != before.always_on_top, save);
            assert_eq!(state.mt5_minimized != before.mt5_minimized, save);
            assert_eq!(!app.is_broker_visible(1), save);
        }
        let loaded = tick_scope::ui::settings::load_ui_state(&path).unwrap();
        assert_eq!(loaded.hidden_brokers, vec![1]);
        assert_eq!(loaded.always_on_top, app.always_on_top());
    }

    #[test]
    fn settings_search_does_not_trigger_dashboard_shortcuts() {
        let mut app = dashboard();
        let ctx = Context::default();
        let before = app.current_ui_state();
        let out = open_settings(&mut app, &ctx);
        let pos = text_position(&out, "設定項目を検索...");
        click(&mut app, &ctx, pos);
        let mut events = vec![];
        for key in [Key::S, Key::Num1, Key::B, Key::P, Key::T] {
            for pressed in [true, false] {
                events.push(Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                });
            }
        }
        events.push(Event::Text("broker1".into()));
        frame(&mut app, &ctx, events);
        let filtered = frame(&mut app, &ctx, vec![]);
        text_position(&filtered, "1 件が一致");
        assert!(app.show_quick_settings());
        let state = app.current_ui_state();
        assert_eq!(state.bottom_metric, before.bottom_metric);
        assert_eq!(state.show_broker_overview, before.show_broker_overview);
        assert_eq!(state.active_pair, before.active_pair);
        assert_eq!(state.always_on_top, before.always_on_top);
        frame(
            &mut app,
            &ctx,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(!app.show_quick_settings());
    }
}

#[test]
fn test_ui_settings_persistence_lifecycle() {
    use tick_scope::config::BrokerConfig;
    use tick_scope::ui::chart::BottomMetric;
    use tick_scope::ui::settings::load_ui_state;

    let temp_dir = tempfile::tempdir().unwrap();
    let state_file = temp_dir.path().join("ui_state.json");

    let snap = Arc::new(UiSnapshot::default());
    let exchange = Arc::new(SnapshotExchange::new(snap));

    // 1. First session: change settings and drop
    {
        let mut app =
            DashboardApp::new(exchange.clone(), (1, 2)).with_ui_state_path(state_file.clone());

        app.set_selected_pair(2, 3);
        app.set_bottom_metric(BottomMetric::TickCandle);
        app.set_show_broker_overview(true);
        app.set_candle_bar_width(6.0);
        app.set_candle_show_current_price(false);
        app.set_candle_price_line_broker(Some(3));
        app.set_tick_candle_bar_width(8.0);
        app.set_tick_candle_show_current_price(false);

        let ctx = egui::Context::default();
        app.set_always_on_top(&ctx, true);
        let _ = run_headless(&ctx, egui::RawInput::default(), |ui| {
            app.render_ui(ui);
        });

        // Mutate additional settings
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(50.0, 50.0),
                egui::vec2(1200.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = run_headless(&ctx, input, |ui| {
            // Emulate selecting S10
            app.set_bottom_metric(BottomMetric::QuotePath);
            app.render_ui(ui);
        });
        // Drops here, executing save_state via Drop
    }

    // 2. Verify state file was saved
    assert!(state_file.exists());
    let mut loaded = load_ui_state(&state_file).expect("UI state should load");
    assert_eq!(loaded.active_pair, (2, 3));
    assert_eq!(loaded.bottom_metric, BottomMetric::QuotePath);
    assert!(loaded.show_broker_overview);
    assert_eq!(loaded.candle_bar_width, 6.0);
    assert_eq!(loaded.tick_candle_bar_width, 8.0);
    assert!(!loaded.candle_show_current_price);
    assert_eq!(loaded.candle_price_line_broker, Some(3));
    assert!(!loaded.tick_candle_show_current_price);
    assert!(loaded.always_on_top);

    // 3. Second session: reconcile with brokers and restore into new app instance
    let brokers = vec![
        BrokerConfig {
            id: 1,
            name: "A".to_string(),
            ..Default::default()
        },
        BrokerConfig {
            id: 2,
            name: "B".to_string(),
            ..Default::default()
        },
        BrokerConfig {
            id: 3,
            name: "C".to_string(),
            ..Default::default()
        },
    ];
    loaded.reconcile_with_brokers(&brokers, (1, 2));

    {
        let app = DashboardApp::new(exchange.clone(), (1, 2))
            .with_ui_state(&loaded)
            .with_ui_state_path(state_file.clone());

        assert_eq!(app.selected_pair(), (2, 3));
        assert_eq!(app.bottom_metric(), BottomMetric::QuotePath);
        assert!(app.show_broker_overview());
        assert_eq!(app.candle_bar_width(), 6.0);
        assert_eq!(app.tick_candle_bar_width(), 8.0);
        assert!(!app.candle_show_current_price());
        assert_eq!(app.candle_price_line_broker(), Some(3));
        assert!(!app.tick_candle_show_current_price());
        assert!(app.always_on_top());
    }

    // 4. Test broker disappearance fallback
    let brokers_missing_c = vec![
        BrokerConfig {
            id: 1,
            name: "A".to_string(),
            ..Default::default()
        },
        BrokerConfig {
            id: 2,
            name: "B".to_string(),
            ..Default::default()
        },
    ];
    loaded.reconcile_with_brokers(&brokers_missing_c, (1, 2));
    assert_eq!(loaded.active_pair, (1, 2));
    assert_eq!(loaded.candle_price_line_broker, None);
}

#[test]
fn test_independent_top_and_bottom_x_axis_mode() {
    use tick_scope::ui::chart::ChartXAxisMode;
    use tick_scope::ui::settings::load_ui_state;

    let dir = tempfile::tempdir().unwrap();
    let state_file = dir.path().join("ui_state.json");
    let exchange = Arc::new(SnapshotExchange::new(Arc::new(UiSnapshot::default())));

    let mut app =
        DashboardApp::new(exchange.clone(), (1, 2)).with_ui_state_path(state_file.clone());

    // Initial defaults
    assert_eq!(app.top_x_axis_mode(), ChartXAxisMode::ReceiveTime);
    assert_eq!(app.bottom_x_axis_mode(), ChartXAxisMode::ReceiveTime);

    // Set Top to TickCount while Bottom remains ReceiveTime
    app.set_top_x_axis_mode(ChartXAxisMode::TickCount);
    assert_eq!(app.top_x_axis_mode(), ChartXAxisMode::TickCount);
    assert_eq!(app.bottom_x_axis_mode(), ChartXAxisMode::ReceiveTime);

    // Set Bottom to TickCount, Top to ReceiveTime
    app.set_bottom_x_axis_mode(ChartXAxisMode::TickCount);
    app.set_top_x_axis_mode(ChartXAxisMode::ReceiveTime);
    assert_eq!(app.top_x_axis_mode(), ChartXAxisMode::ReceiveTime);
    assert_eq!(app.bottom_x_axis_mode(), ChartXAxisMode::TickCount);

    // Save and verify persistence
    app.save_state();
    let loaded = load_ui_state(&state_file).expect("UI state should load");
    assert_eq!(loaded.top_x_axis_mode, ChartXAxisMode::ReceiveTime);
    assert_eq!(loaded.bottom_x_axis_mode, ChartXAxisMode::TickCount);

    // Restore in new app instance
    let restored = DashboardApp::new(exchange, (1, 2)).with_ui_state(&loaded);
    assert_eq!(restored.top_x_axis_mode(), ChartXAxisMode::ReceiveTime);
    assert_eq!(restored.bottom_x_axis_mode(), ChartXAxisMode::TickCount);
}

#[test]
fn test_broker_visibility_toggle_and_minimum_guard() {
    let exchange = Arc::new(SnapshotExchange::new(Arc::new(UiSnapshot::default())));
    let mut app = DashboardApp::new(exchange, (1, 2));

    let overviews = vec![
        BrokerOverview {
            broker_id: 1,
            name: "Broker 1".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 2,
            name: "Broker 2".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 3,
            name: "Broker 3".to_string(),
            ..Default::default()
        },
    ];

    // Initial state: all visible
    assert!(app.is_broker_visible(1));
    assert!(app.is_broker_visible(2));
    assert!(app.is_broker_visible(3));
    assert_eq!(app.visible_broker_ids(&overviews), vec![1, 2, 3]);

    // Hide broker 3
    app.set_broker_visible(3, false, &overviews);
    assert!(app.is_broker_visible(1));
    assert!(app.is_broker_visible(2));
    assert!(!app.is_broker_visible(3));
    assert_eq!(app.visible_broker_ids(&overviews), vec![1, 2]);

    // Guard test: Trying to hide broker 2 leaves only 1 visible broker, which should be rejected
    app.set_broker_visible(2, false, &overviews);
    assert!(
        app.is_broker_visible(2),
        "Should remain visible due to minimum 2 broker guard"
    );
    assert_eq!(app.visible_broker_ids(&overviews), vec![1, 2]);

    // Test active pair auto-switching when a selected broker is hidden:
    // First, show broker 3 again so we have 3 visible brokers
    app.set_broker_visible(3, true, &overviews);
    assert!(app.is_broker_visible(3));
    assert_eq!(app.selected_pair(), (1, 2));

    // Now hide broker 2 (current Broker B) -> Broker B should automatically switch to Broker 3
    app.set_broker_visible(2, false, &overviews);
    assert_eq!(app.selected_pair(), (1, 3));

    // Show all brokers
    app.show_all_brokers();
    assert!(app.is_broker_visible(1));
    assert!(app.is_broker_visible(2));
    assert!(app.is_broker_visible(3));
    assert_eq!(app.visible_broker_ids(&overviews), vec![1, 2, 3]);
}

#[test]
fn test_broker_order_reordering_visibility_and_new_brokers() {
    let exchange = Arc::new(SnapshotExchange::new(Arc::new(UiSnapshot::default())));
    let mut app = DashboardApp::new(exchange.clone(), (1, 2));
    let overviews = vec![
        BrokerOverview {
            broker_id: 1,
            name: "Broker 1".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 2,
            name: "Broker 2".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 3,
            name: "Broker 3".to_string(),
            ..Default::default()
        },
    ];

    assert_eq!(app.visible_broker_ids(&overviews), vec![1, 2, 3]);
    app.move_broker_order(3, 2, false);
    assert_eq!(app.visible_broker_ids(&overviews), vec![1, 3, 2]);

    app.set_broker_visible(3, false, &overviews);
    assert_eq!(app.visible_broker_ids(&overviews), vec![1, 2]);
    let saved_state = app.current_ui_state();
    assert_eq!(saved_state.broker_order, vec![1, 3, 2]);

    let restored = DashboardApp::new(exchange, (1, 2)).with_ui_state(&saved_state);
    assert_eq!(restored.current_ui_state().broker_order, vec![1, 3, 2]);

    let overviews_with_new_broker = vec![
        BrokerOverview {
            broker_id: 4,
            name: "Broker 4".to_string(),
            ..Default::default()
        },
        overviews[1].clone(),
        overviews[0].clone(),
        overviews[2].clone(),
    ];
    assert_eq!(
        app.broker_ids_in_order(&overviews_with_new_broker),
        vec![1, 3, 2, 4],
        "new brokers should be appended without changing stored positions",
    );

    app.reset_broker_order(&overviews_with_new_broker);
    assert_eq!(
        app.broker_ids_in_order(&overviews_with_new_broker),
        vec![4, 2, 1, 3]
    );
}

#[test]
fn test_candlestick_chart_hides_broker_without_wasted_gap() {
    use tick_scope::ui::chart::{draw_candlestick_chart_for_brokers, ChartTheme};
    use tick_scope::ui::settings::{CandleFollowCriteria, CandlePriceScaleMode};

    let mut slots_by_broker = HashMap::new();
    let mut slot_starts = Vec::new();

    for i in 0..10 {
        let utc = UtcMs(i * 1000);
        slot_starts.push(utc);
        for b_id in [1, 2, 3] {
            let slots = slots_by_broker.entry(b_id).or_insert_with(Vec::new);
            slots.push(CandleSlot {
                broker_id: b_id,
                segment_id: 1,
                period_ms: 1000,
                start_utc_ms: utc,
                state: SlotState::Closed,
                ohlc: Some(Ohlc {
                    open: 150.0,
                    high: 150.1,
                    low: 149.9,
                    close: 150.05,
                    open_key: (utc, 1),
                    close_key: (utc, 1),
                }),
                tick_count: 5,
                revision: 1,
                coverage: SlotCoverage::Full,
            });
        }
    }

    let view = CandleView {
        period_ms: 1000,
        slot_starts,
        slots_by_broker,
    };

    let overviews = vec![
        BrokerOverview {
            broker_id: 1,
            name: "Broker 1".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 2,
            name: "Broker 2".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 3,
            name: "Broker 3".to_string(),
            ..Default::default()
        },
    ];

    let ctx = egui::Context::default();
    let _ = run_headless(&ctx, egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let theme = ChartTheme::default();
            let rect =
                egui::Rect::from_min_size(egui::Pos2::new(0.0, 0.0), egui::Vec2::new(800.0, 400.0));
            let painter = ui.painter_at(rect);
            let mut anchor = None;
            let mut latch = None;

            // 1. Draw with 3 brokers visible
            draw_candlestick_chart_for_brokers(
                &painter,
                rect,
                Some(&view),
                &[1, 2, 3],
                &overviews,
                5.0,
                CandlePriceScaleMode::Auto,
                CandleFollowCriteria::Median,
                0.01,
                &mut anchor,
                &mut latch,
                Some(150.0),
                1000,
                MonoNs(100_000_000),
                PriceMode::Bid,
                &theme,
            );

            // 2. Draw with broker 2 hidden: only [1, 3] visible
            // The slot_width for 2 brokers (5px * 2 + 1px gap + 4px = 15px) is smaller
            // than for 3 brokers (5px * 3 + 2px gap + 4px = 21px), preventing empty gaps.
            draw_candlestick_chart_for_brokers(
                &painter,
                rect,
                Some(&view),
                &[1, 3],
                &overviews,
                5.0,
                CandlePriceScaleMode::Auto,
                CandleFollowCriteria::Median,
                0.01,
                &mut anchor,
                &mut latch,
                Some(150.0),
                1000,
                MonoNs(100_000_000),
                PriceMode::Bid,
                &theme,
            );
        });
    });
}

#[test]
fn test_reset_window_size_restores_defaults_and_persists() {
    use eframe::egui;
    use tick_scope::ui::settings::{
        load_ui_state, WindowGeometryState, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH,
    };

    let dir = tempfile::tempdir().unwrap();
    let state_file = dir.path().join("ui_state.json");
    let exchange = Arc::new(SnapshotExchange::new(Arc::new(UiSnapshot::default())));

    let mut app = DashboardApp::new(exchange, (1, 2)).with_ui_state_path(state_file.clone());

    // Set non-default custom window size
    app.set_window_geometry(WindowGeometryState {
        inner_size: [1400.0, 900.0],
        physical_inner_size: Some([2100.0, 1350.0]),
        position: Some([120.0, 200.0]),
        physical_position: Some([-1200, 200]),
        maximized: true,
    });
    app.save_state();

    // Verify it was written
    let saved = load_ui_state(&state_file).unwrap();
    assert_eq!(saved.window.inner_size, [1400.0, 900.0]);
    assert!(saved.window.maximized);

    // Trigger window size reset
    let ctx = egui::Context::default();
    app.reset_window_size(&ctx);

    // Verify app state
    assert_eq!(
        app.window_geometry().inner_size,
        [DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT]
    );
    assert!(!app.window_geometry().maximized);
    assert_eq!(app.window_geometry().position, None);
    assert!(app.is_window_resetting());

    // Verify persisted state
    let reloaded = load_ui_state(&state_file).unwrap();
    assert_eq!(
        reloaded.window.inner_size,
        [DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT]
    );
    assert!(!reloaded.window.maximized);
    assert_eq!(reloaded.window.position, None);
}

#[test]
fn test_ctrl_zero_hotkey_triggers_window_reset() {
    use eframe::egui;
    use tick_scope::ui::settings::{
        WindowGeometryState, DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH,
    };

    let exchange = Arc::new(SnapshotExchange::new(Arc::new(UiSnapshot::default())));
    let mut app = DashboardApp::new(exchange, (1, 2));

    app.set_window_geometry(WindowGeometryState {
        inner_size: [1600.0, 1000.0],
        physical_inner_size: None,
        position: None,
        physical_position: None,
        maximized: true,
    });

    let ctx = egui::Context::default();

    // Simulate Ctrl+0 key press input
    let mut raw_input = egui::RawInput::default();
    raw_input
        .events
        .push(egui::Event::ModifiersChanged(egui::Modifiers::COMMAND));
    raw_input.events.push(egui::Event::Key {
        key: egui::Key::Num0,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    });

    let _ = run_headless(&ctx, raw_input, |ui| {
        app.render_ui(ui);
    });

    // Window size should now be reset to defaults
    assert_eq!(
        app.window_geometry().inner_size,
        [DEFAULT_WINDOW_WIDTH, DEFAULT_WINDOW_HEIGHT]
    );
    assert!(!app.window_geometry().maximized);
}

#[test]
fn test_quick_settings_small_screen_viewport_constraint() {
    use eframe::egui;

    // Test matrix across various window dimensions, especially small and constrained viewports
    let test_viewports = [
        (600.0, 380.0),   // Very small compact screen
        (800.0, 500.0),   // TickScope standard minimum window size
        (1024.0, 600.0),  // Netbook / low-res display
        (1100.0, 750.0),  // Default window size
        (1920.0, 1080.0), // Full HD monitor
    ];

    for (screen_w, screen_h) in test_viewports {
        let exchange = Arc::new(SnapshotExchange::new(Arc::new(UiSnapshot::default())));
        let mut app = DashboardApp::new(exchange, (1, 2));
        app.set_show_quick_settings(true);

        let ctx = egui::Context::default();
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(screen_w, screen_h),
            )),
            ..egui::RawInput::default()
        };

        let window_id = egui::Id::unique(Some("設定"));
        let input1 = raw_input.clone();
        let _ = run_headless(&ctx, input1, |ui| {
            app.render_ui(ui);
        });

        let _ = run_headless(&ctx, raw_input, |ui| {
            app.render_ui(ui);
        });

        let rect = ctx.memory(|mem| mem.area_rect(window_id)).unwrap();
        // In all viewports, dialog must stay completely inside screen bounds
        assert!(
            rect.max.y <= screen_h,
            "Viewport {}x{}: Dialog bottom ({}) exceeded screen height ({})",
            screen_w,
            screen_h,
            rect.max.y,
            screen_h
        );
        assert!(
            rect.max.x <= screen_w,
            "Viewport {}x{}: Dialog right ({}) exceeded screen width ({})",
            screen_w,
            screen_h,
            rect.max.x,
            screen_w
        );
        assert!(
            rect.min.x >= 0.0,
            "Viewport {}x{}: Dialog left ({}) fell off left edge",
            screen_w,
            screen_h,
            rect.min.x
        );
        if screen_h >= 450.0 {
            // For standard and larger windows, dialog starts cleanly below header
            assert!(
                rect.min.y >= 30.0,
                "Viewport {}x{}: Dialog top ({}) should be below header (~32.0)",
                screen_w,
                screen_h,
                rect.min.y
            );
        }
    }
}

#[test]
fn test_always_on_top_persistence_and_backward_compatibility() {
    use tick_scope::ui::settings::{load_ui_state, save_ui_state, UiState};

    let temp_dir = tempfile::tempdir().unwrap();
    let state_file = temp_dir.path().join("ui_state.json");

    // 1. Default value is true
    let default_state = UiState::default();
    assert!(default_state.always_on_top);

    // 2. Set to false, save, and reload
    let state = UiState {
        always_on_top: false,
        ..Default::default()
    };
    save_ui_state(&state_file, &state).expect("save_ui_state should succeed");

    let loaded = load_ui_state(&state_file).expect("load_ui_state should succeed");
    assert!(!loaded.always_on_top);

    // 3. Backward compatibility: deserialize JSON without always_on_top field
    let legacy_json = r#"{
        "active_pair": [1, 2],
        "show_candle_context": false,
        "selected_timeframe_ms": 10000,
        "candle_bar_width": 5.0,
        "hidden_brokers": []
    }"#;
    let legacy_state: UiState = serde_json::from_str(legacy_json).expect("deserialize legacy json");
    assert!(
        legacy_state.always_on_top,
        "legacy json must default always_on_top to true"
    );
}

#[test]
fn test_always_on_top_toggle_and_hotkey() {
    let snap = Arc::new(UiSnapshot::default());
    let exchange = Arc::new(SnapshotExchange::new(snap));
    let mut app = DashboardApp::new(exchange, (1, 2));

    let ctx = egui::Context::default();

    // Initially true
    assert!(app.always_on_top());

    // Toggle via method
    app.toggle_always_on_top(&ctx);
    assert!(!app.always_on_top());
    assert!(!app.current_ui_state().always_on_top);

    app.toggle_always_on_top(&ctx);
    assert!(app.always_on_top());
    assert!(app.current_ui_state().always_on_top);

    // Toggle via 'T' keyboard shortcut
    let mut input_t = egui::RawInput::default();
    input_t.events.push(egui::Event::Key {
        key: egui::Key::T,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let _ = run_headless(&ctx, input_t, |ui| {
        app.render_ui(ui);
    });
    assert!(
        !app.always_on_top(),
        "Pressing T should disable always_on_top"
    );

    // Press T again to turn back on
    let mut input_t2 = egui::RawInput::default();
    input_t2.events.push(egui::Event::Key {
        key: egui::Key::T,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let _ = run_headless(&ctx, input_t2, |ui| {
        app.render_ui(ui);
    });
    assert!(
        app.always_on_top(),
        "Pressing T again should enable always_on_top"
    );
}

#[test]
fn test_candlestick_5_brokers_hiding_broker_4_tradeview_remains() {
    use tick_scope::ui::chart::{draw_candlestick_chart_for_brokers, ChartTheme};
    use tick_scope::ui::settings::{CandleFollowCriteria, CandlePriceScaleMode};

    let mut slots_by_broker = HashMap::new();
    let mut slot_starts = Vec::new();

    for i in 0..10 {
        let utc = UtcMs(i * 1000);
        slot_starts.push(utc);
        for b_id in [1, 2, 3, 4, 5] {
            let slots = slots_by_broker.entry(b_id).or_insert_with(Vec::new);
            slots.push(CandleSlot {
                broker_id: b_id,
                segment_id: 1,
                period_ms: 1000,
                start_utc_ms: utc,
                state: SlotState::Closed,
                ohlc: Some(Ohlc {
                    open: 150.0 + f64::from(b_id) * 0.01,
                    high: 150.1 + f64::from(b_id) * 0.01,
                    low: 149.9 + f64::from(b_id) * 0.01,
                    close: 150.05 + f64::from(b_id) * 0.01,
                    open_key: (utc, 1),
                    close_key: (utc, 1),
                }),
                tick_count: 5,
                revision: 1,
                coverage: SlotCoverage::Full,
            });
        }
    }

    let view = CandleView {
        period_ms: 1000,
        slot_starts,
        slots_by_broker,
    };

    let overviews = vec![
        BrokerOverview {
            broker_id: 1,
            name: "OANDA".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 2,
            name: "Axiory".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 3,
            name: "JFX".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 4,
            name: "Dukascopy".to_string(),
            ..Default::default()
        },
        BrokerOverview {
            broker_id: 5,
            name: "Tradeview".to_string(),
            ..Default::default()
        },
    ];

    let ctx = egui::Context::default();
    let output = run_headless(&ctx, egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let theme = ChartTheme::default();
            let rect =
                egui::Rect::from_min_size(egui::Pos2::new(0.0, 0.0), egui::Vec2::new(800.0, 400.0));
            let painter = ui.painter_at(rect);
            let mut anchor = None;
            let mut latch = None;

            // Draw with broker 4 hidden: [1, 2, 3, 5]
            draw_candlestick_chart_for_brokers(
                &painter,
                rect,
                Some(&view),
                &[1, 2, 3, 5],
                &overviews,
                5.0,
                CandlePriceScaleMode::Auto,
                CandleFollowCriteria::Median,
                0.01,
                &mut anchor,
                &mut latch,
                Some(150.0),
                1000,
                MonoNs(100_000_000),
                PriceMode::Bid,
                &theme,
            );
        });
    });

    println!("Output shapes count: {}", output.shapes.len());
}

#[test]
fn test_candlestick_chart_with_more_than_16_brokers_heap_fallback() {
    use tick_scope::ui::chart::{draw_candlestick_chart_for_brokers, ChartTheme};
    use tick_scope::ui::settings::{CandleFollowCriteria, CandlePriceScaleMode};

    let mut slots_by_broker = HashMap::new();
    let mut slot_starts = Vec::new();

    for i in 0..5 {
        let utc = UtcMs(i * 1000);
        slot_starts.push(utc);
        for b_id in 1..=20 {
            let slots = slots_by_broker.entry(b_id).or_insert_with(Vec::new);
            slots.push(CandleSlot {
                broker_id: b_id,
                segment_id: 1,
                period_ms: 1000,
                start_utc_ms: utc,
                state: SlotState::Closed,
                ohlc: Some(Ohlc {
                    open: 150.0 + f64::from(b_id) * 0.01,
                    high: 150.1 + f64::from(b_id) * 0.01,
                    low: 149.9 + f64::from(b_id) * 0.01,
                    close: 150.05 + f64::from(b_id) * 0.01,
                    open_key: (utc, 1),
                    close_key: (utc, 1),
                }),
                tick_count: 5,
                revision: 1,
                coverage: SlotCoverage::Full,
            });
        }
    }

    let view = CandleView {
        period_ms: 1000,
        slot_starts,
        slots_by_broker,
    };

    let mut overviews = Vec::new();
    for b_id in 1..=20 {
        overviews.push(BrokerOverview {
            broker_id: b_id,
            name: format!("Broker_{b_id}"),
            ..Default::default()
        });
    }

    // Configure 20 requested brokers, where broker 10 is filtered/hidden
    let requested_brokers: Vec<u32> = (1..=20).filter(|&id| id != 10).collect();
    assert_eq!(requested_brokers.len(), 19);

    let ctx = egui::Context::default();
    let output = run_headless(&ctx, egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let theme = ChartTheme::default();
            let rect =
                egui::Rect::from_min_size(egui::Pos2::new(0.0, 0.0), egui::Vec2::new(800.0, 400.0));
            let painter = ui.painter_at(rect);
            let mut anchor = None;
            let mut latch = None;

            draw_candlestick_chart_for_brokers(
                &painter,
                rect,
                Some(&view),
                &requested_brokers,
                &overviews,
                5.0,
                CandlePriceScaleMode::Auto,
                CandleFollowCriteria::Median,
                0.01,
                &mut anchor,
                &mut latch,
                Some(150.0),
                1000,
                MonoNs(100_000_000),
                PriceMode::Bid,
                &theme,
            );
        });
    });

    assert!(
        !output.shapes.is_empty(),
        "Chart with >16 brokers must render shapes without dropping brokers"
    );
}

#[test]
fn test_candlestick_chart_current_price_line_toggle() {
    use tick_scope::core::models::{
        BrokerOverview, CandleSlot, CandleView, Ohlc, SlotCoverage, SlotState,
    };
    use tick_scope::core::types::{MonoNs, Quote, TickId, UtcMs};
    use tick_scope::ui::chart::{
        draw_candlestick_chart_for_brokers_with_trades_interactive, ChartTheme,
    };
    use tick_scope::ui::settings::{CandleFollowCriteria, CandlePriceScaleMode};

    let utc1 = UtcMs(1000);
    let utc2 = UtcMs(2000);
    let mut slots_by_broker = std::collections::HashMap::new();
    slots_by_broker.insert(
        1,
        vec![
            CandleSlot {
                broker_id: 1,
                segment_id: 1,
                period_ms: 1000,
                start_utc_ms: utc1,
                state: SlotState::Closed,
                ohlc: Some(Ohlc {
                    open: 150.10,
                    high: 150.25,
                    low: 150.05,
                    close: 150.20,
                    open_key: (utc1, 1),
                    close_key: (utc1, 2),
                }),
                tick_count: 10,
                revision: 1,
                coverage: SlotCoverage::Full,
            },
            CandleSlot {
                broker_id: 1,
                segment_id: 1,
                period_ms: 1000,
                start_utc_ms: utc2,
                state: SlotState::Active,
                ohlc: Some(Ohlc {
                    open: 150.20,
                    high: 150.30,
                    low: 150.15,
                    close: 150.25,
                    open_key: (utc2, 1),
                    close_key: (utc2, 2),
                }),
                tick_count: 5,
                revision: 1,
                coverage: SlotCoverage::Partial,
            },
        ],
    );

    let view = CandleView {
        period_ms: 1000,
        slot_starts: vec![utc1, utc2],
        slots_by_broker,
    };

    let overviews = vec![BrokerOverview {
        broker_id: 1,
        name: "Broker A".to_string(),
        latest_quote: Some(Quote {
            tick_id: TickId {
                broker_id: 1,
                session_id: 1,
                sequence: 1,
            },
            bid: 150.25,
            ask: 150.27,
            mid: 150.26,
            spread: 0.02,
            rx_mono_ns: MonoNs(100),
            utc_ms: Some(utc2),
            is_warmup: false,
            is_valid: true,
        }),
        ..Default::default()
    }];

    let ctx = egui::Context::default();

    // 1. Render with show_current_price = false
    let shapes_without_price = run_headless(&ctx, egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let theme = ChartTheme::default();
                let rect = egui::Rect::from_min_size(
                    egui::Pos2::new(0.0, 0.0),
                    egui::Vec2::new(800.0, 400.0),
                );
                let painter = ui.painter_at(rect);
                let mut anchor = None;
                let mut latch = None;
                draw_candlestick_chart_for_brokers_with_trades_interactive(
                    ui,
                    &painter,
                    rect,
                    Some(&view),
                    &[1],
                    &overviews,
                    5.0,
                    CandlePriceScaleMode::Auto,
                    CandleFollowCriteria::Median,
                    0.01,
                    &mut anchor,
                    &mut latch,
                    Some(150.25),
                    1000,
                    MonoNs(100_000_000),
                    PriceMode::Bid,
                    &theme,
                    None,
                    Some(1),
                    false,
                    UtcMs::ZERO,
                    false,
                    &mut tick_scope::ui::settings::ChartTimeZone::default(),
                );
            });
        })
        .shapes
        .len();

    // 2. Render with show_current_price = true
    let shapes_with_price = run_headless(&ctx, egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let theme = ChartTheme::default();
                let rect = egui::Rect::from_min_size(
                    egui::Pos2::new(0.0, 0.0),
                    egui::Vec2::new(800.0, 400.0),
                );
                let painter = ui.painter_at(rect);
                let mut anchor = None;
                let mut latch = None;
                draw_candlestick_chart_for_brokers_with_trades_interactive(
                    ui,
                    &painter,
                    rect,
                    Some(&view),
                    &[1],
                    &overviews,
                    5.0,
                    CandlePriceScaleMode::Auto,
                    CandleFollowCriteria::Median,
                    0.01,
                    &mut anchor,
                    &mut latch,
                    Some(150.25),
                    1000,
                    MonoNs(100_000_000),
                    PriceMode::Bid,
                    &theme,
                    None,
                    Some(1),
                    true,
                    UtcMs::ZERO,
                    false,
                    &mut tick_scope::ui::settings::ChartTimeZone::default(),
                );
            });
        })
        .shapes
        .len();

    assert!(
        shapes_with_price > shapes_without_price,
        "Enabling show_current_price should produce additional shapes: with={shapes_with_price}, without={shapes_without_price}"
    );
}

#[test]
fn test_candlestick_price_line_broker_independent_from_tick_candle() {
    let snap = Arc::new(UiSnapshot::default());
    let exchange = Arc::new(SnapshotExchange::new(snap));
    let mut app = DashboardApp::new(exchange, (1, 2));

    // Initially Some(5) (defaults to OANDA broker ID 5)
    assert_eq!(app.candle_price_line_broker(), Some(5));
    assert_eq!(app.selected_pair().0, 1);

    // Set Price Line broker explicitly to broker 3
    app.set_candle_price_line_broker(Some(3));
    assert_eq!(app.candle_price_line_broker(), Some(3));

    // Change Tick Candle source to broker 2
    app.set_broker_a(2);
    assert_eq!(app.selected_pair().0, 2);

    // Price Line broker remains 3 (independent of broker A)
    assert_eq!(app.candle_price_line_broker(), Some(3));
}

#[test]
fn test_candlestick_chart_crosshair_render() {
    use tick_scope::ui::chart::{
        draw_candlestick_chart_for_brokers_with_trades_interactive, ChartTheme,
    };
    use tick_scope::ui::settings::{CandleFollowCriteria, CandlePriceScaleMode};

    let utc1 = UtcMs(1000);
    let utc2 = UtcMs(2000);
    let mut slots_by_broker = std::collections::HashMap::new();
    slots_by_broker.insert(
        1,
        vec![
            CandleSlot {
                broker_id: 1,
                segment_id: 1,
                period_ms: 1000,
                start_utc_ms: utc1,
                state: SlotState::Closed,
                ohlc: Some(Ohlc {
                    open: 150.10,
                    high: 150.30,
                    low: 150.05,
                    close: 150.25,
                    open_key: (utc1, 1),
                    close_key: (utc1, 2),
                }),
                tick_count: 10,
                revision: 1,
                coverage: SlotCoverage::Full,
            },
            CandleSlot {
                broker_id: 1,
                segment_id: 1,
                period_ms: 1000,
                start_utc_ms: utc2,
                state: SlotState::Active,
                ohlc: Some(Ohlc {
                    open: 150.25,
                    high: 150.40,
                    low: 150.20,
                    close: 150.35,
                    open_key: (utc2, 1),
                    close_key: (utc2, 2),
                }),
                tick_count: 12,
                revision: 1,
                coverage: SlotCoverage::Full,
            },
        ],
    );

    let view = CandleView {
        period_ms: 1000,
        slot_starts: vec![utc1, utc2],
        slots_by_broker,
    };

    let overviews = vec![BrokerOverview {
        broker_id: 1,
        name: "TestBroker".to_string(),
        symbol: "USDJPY".to_string(),
        latest_quote: None,
        min_spread: None,
        max_spread: None,
        health: HealthState::default(),
        tick_rate_1s: 1.0,
        active_utc_offset_sec: 0,
        is_auto_offset: true,
    }];

    let theme = ChartTheme::default();
    let mut anchor = None;
    let mut latch = None;
    let rect = egui::Rect::from_min_size(egui::Pos2::new(0.0, 0.0), egui::vec2(600.0, 300.0));

    // 1. Without pointer hover
    let ctx = egui::Context::default();
    let shapes_without_hover = run_headless(&ctx, Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let painter = ui.painter_at(rect);
                draw_candlestick_chart_for_brokers_with_trades_interactive(
                    ui,
                    &painter,
                    rect,
                    Some(&view),
                    &[1],
                    &overviews,
                    5.0,
                    CandlePriceScaleMode::Auto,
                    CandleFollowCriteria::Median,
                    0.01,
                    &mut anchor,
                    &mut latch,
                    Some(150.25),
                    1000,
                    MonoNs(100_000_000),
                    PriceMode::Bid,
                    &theme,
                    None,
                    Some(1),
                    false,
                    UtcMs::ZERO,
                    false,
                    &mut tick_scope::ui::settings::ChartTimeZone::default(),
                );
            });
        })
        .shapes
        .len();

    // 2. With pointer hover over plot area
    let mut raw_input = egui::RawInput::default();
    raw_input
        .events
        .push(egui::Event::PointerMoved(egui::Pos2::new(300.0, 150.0)));
    let shapes_with_hover = run_headless(&ctx, raw_input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let painter = ui.painter_at(rect);
                draw_candlestick_chart_for_brokers_with_trades_interactive(
                    ui,
                    &painter,
                    rect,
                    Some(&view),
                    &[1],
                    &overviews,
                    5.0,
                    CandlePriceScaleMode::Auto,
                    CandleFollowCriteria::Median,
                    0.01,
                    &mut anchor,
                    &mut latch,
                    Some(150.25),
                    1000,
                    MonoNs(100_000_000),
                    PriceMode::Bid,
                    &theme,
                    None,
                    Some(1),
                    false,
                    UtcMs::ZERO,
                    false,
                    &mut tick_scope::ui::settings::ChartTimeZone::default(),
                );
            });
        })
        .shapes
        .len();

    assert!(
        shapes_with_hover > shapes_without_hover,
        "Hovering over candlestick chart should render crosshairs and inspection badges: with={shapes_with_hover}, without={shapes_without_hover}"
    );
}

#[test]
fn test_candlestick_chart_crosshair_closest_broker_multi() {
    use tick_scope::ui::chart::{
        draw_candlestick_chart_for_brokers_with_trades_interactive, ChartTheme,
    };
    use tick_scope::ui::settings::{CandleFollowCriteria, CandlePriceScaleMode};

    let utc = UtcMs(1000);
    let mut slots_by_broker = std::collections::HashMap::new();
    slots_by_broker.insert(
        1,
        vec![CandleSlot {
            broker_id: 1,
            segment_id: 1,
            period_ms: 1000,
            start_utc_ms: utc,
            state: SlotState::Closed,
            ohlc: Some(Ohlc {
                open: 150.10,
                high: 150.30,
                low: 150.05,
                close: 150.25,
                open_key: (utc, 1),
                close_key: (utc, 2),
            }),
            tick_count: 10,
            revision: 1,
            coverage: SlotCoverage::Full,
        }],
    );
    slots_by_broker.insert(
        2,
        vec![CandleSlot {
            broker_id: 2,
            segment_id: 1,
            period_ms: 1000,
            start_utc_ms: utc,
            state: SlotState::Closed,
            ohlc: Some(Ohlc {
                open: 150.12,
                high: 150.32,
                low: 150.08,
                close: 150.28,
                open_key: (utc, 1),
                close_key: (utc, 2),
            }),
            tick_count: 15,
            revision: 1,
            coverage: SlotCoverage::Full,
        }],
    );

    let view = CandleView {
        period_ms: 1000,
        slot_starts: vec![utc],
        slots_by_broker,
    };

    let overviews = vec![
        BrokerOverview {
            broker_id: 1,
            name: "BrokerA".to_string(),
            symbol: "USDJPY".to_string(),
            latest_quote: None,
            min_spread: None,
            max_spread: None,
            health: HealthState::default(),
            tick_rate_1s: 1.0,
            active_utc_offset_sec: 0,
            is_auto_offset: true,
        },
        BrokerOverview {
            broker_id: 2,
            name: "BrokerB".to_string(),
            symbol: "USDJPY".to_string(),
            latest_quote: None,
            min_spread: None,
            max_spread: None,
            health: HealthState::default(),
            tick_rate_1s: 1.0,
            active_utc_offset_sec: 0,
            is_auto_offset: true,
        },
    ];

    let theme = ChartTheme::default();
    let mut anchor = None;
    let mut latch = None;
    let rect = egui::Rect::from_min_size(egui::Pos2::new(0.0, 0.0), egui::vec2(600.0, 300.0));

    // Hover closer to broker 1 vs broker 2: both render successfully without panics
    let ctx = egui::Context::default();
    for hover_x in [500.0_f32, 510.0_f32] {
        let mut raw_input = egui::RawInput::default();
        raw_input
            .events
            .push(egui::Event::PointerMoved(egui::Pos2::new(hover_x, 150.0)));
        let shapes = run_headless(&ctx, raw_input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let painter = ui.painter_at(rect);
                    draw_candlestick_chart_for_brokers_with_trades_interactive(
                        ui,
                        &painter,
                        rect,
                        Some(&view),
                        &[1, 2],
                        &overviews,
                        5.0,
                        CandlePriceScaleMode::Auto,
                        CandleFollowCriteria::Median,
                        0.01,
                        &mut anchor,
                        &mut latch,
                        Some(150.25),
                        1000,
                        MonoNs(100_000_000),
                        PriceMode::Bid,
                        &theme,
                        None,
                        None,
                        false,
                        UtcMs::ZERO,
                        false,
                        &mut tick_scope::ui::settings::ChartTimeZone::default(),
                    );
                });
            })
            .shapes
            .len();
        assert!(shapes > 0);
    }
}

#[test]
fn test_chart_clock_badge_renders_and_toggles_timezone() {
    use tick_scope::core::models::BrokerOverview;
    use tick_scope::core::types::UtcMs;
    use tick_scope::ui::chart::draw_chart_clock_badge;
    use tick_scope::ui::settings::ChartTimeDisplayMode;

    let ctx = egui::Context::default();
    let chart_rect = egui::Rect::from_min_size(egui::Pos2::new(0.0, 0.0), egui::vec2(600.0, 300.0));
    let plot_rect = egui::Rect::from_min_size(egui::Pos2::new(0.0, 0.0), egui::vec2(512.0, 282.0));

    // UTC: 2026-10-14 06:30:52 -> JST: 15:30:52
    let utc_time = UtcMs(23_452_000);
    let overviews = vec![BrokerOverview {
        broker_id: 1,
        name: "BrokerA".to_string(),
        symbol: "USDJPY".to_string(),
        latest_quote: None,
        min_spread: None,
        max_spread: None,
        health: HealthState::default(),
        tick_rate_1s: 1.0,
        active_utc_offset_sec: 7200, // UTC+2 (SERVER)
        is_auto_offset: true,
    }];

    let badge_rect = egui::Rect::from_min_max(
        egui::Pos2::new(plot_rect.right() + 2.0, plot_rect.bottom() + 1.0),
        egui::Pos2::new(chart_rect.right() - 2.0, chart_rect.bottom() - 1.0),
    );

    // 1. Realtime mode: fixed to JST, clicking does NOT toggle
    let mut realtime_mode = ChartTimeDisplayMode::Jst;
    let shapes_jst = run_headless(&ctx, Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let painter = ui.painter_at(chart_rect);
                draw_chart_clock_badge(
                    Some(ui),
                    &painter,
                    plot_rect,
                    chart_rect,
                    utc_time,
                    false, // is_replay = false
                    &mut realtime_mode,
                    1,
                    &overviews,
                );
            });
        })
        .shapes
        .len();

    assert!(shapes_jst > 0);
    assert_eq!(realtime_mode, ChartTimeDisplayMode::Jst);

    // Attempt click in realtime mode
    let mut click_input = egui::RawInput::default();
    click_input
        .events
        .push(egui::Event::PointerMoved(badge_rect.center()));
    click_input.events.push(egui::Event::PointerButton {
        pos: badge_rect.center(),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_headless(&ctx, click_input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let painter = ui.painter_at(chart_rect);
            draw_chart_clock_badge(
                Some(ui),
                &painter,
                plot_rect,
                chart_rect,
                utc_time,
                false,
                &mut realtime_mode,
                1,
                &overviews,
            );
        });
    });
    let mut release_input = egui::RawInput::default();
    release_input.events.push(egui::Event::PointerButton {
        pos: badge_rect.center(),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_headless(&ctx, release_input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let painter = ui.painter_at(chart_rect);
            draw_chart_clock_badge(
                Some(ui),
                &painter,
                plot_rect,
                chart_rect,
                utc_time,
                false,
                &mut realtime_mode,
                1,
                &overviews,
            );
        });
    });
    assert_eq!(
        realtime_mode,
        ChartTimeDisplayMode::Jst,
        "Realtime mode should remain JST even when clicked"
    );

    // 2. Replay mode: click toggles between JST and SERVER
    let mut replay_mode = ChartTimeDisplayMode::Jst;
    let _ = run_headless(&ctx, Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let painter = ui.painter_at(chart_rect);
            draw_chart_clock_badge(
                Some(ui),
                &painter,
                plot_rect,
                chart_rect,
                utc_time,
                true, // is_replay = true
                &mut replay_mode,
                1,
                &overviews,
            );
        });
    });

    let mut click_input_replay = egui::RawInput::default();
    click_input_replay
        .events
        .push(egui::Event::PointerMoved(badge_rect.center()));
    click_input_replay.events.push(egui::Event::PointerButton {
        pos: badge_rect.center(),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_headless(&ctx, click_input_replay, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let painter = ui.painter_at(chart_rect);
            draw_chart_clock_badge(
                Some(ui),
                &painter,
                plot_rect,
                chart_rect,
                utc_time,
                true,
                &mut replay_mode,
                1,
                &overviews,
            );
        });
    });
    let mut release_input_replay = egui::RawInput::default();
    release_input_replay
        .events
        .push(egui::Event::PointerButton {
            pos: badge_rect.center(),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        });
    let _ = run_headless(&ctx, release_input_replay, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let painter = ui.painter_at(chart_rect);
            draw_chart_clock_badge(
                Some(ui),
                &painter,
                plot_rect,
                chart_rect,
                utc_time,
                true,
                &mut replay_mode,
                1,
                &overviews,
            );
        });
    });
    assert_eq!(
        replay_mode,
        ChartTimeDisplayMode::Server,
        "Replay mode should toggle to Server when clicked"
    );

    // Click again to toggle back to JST
    let mut click2 = egui::RawInput::default();
    click2
        .events
        .push(egui::Event::PointerMoved(badge_rect.center()));
    click2.events.push(egui::Event::PointerButton {
        pos: badge_rect.center(),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_headless(&ctx, click2, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let painter = ui.painter_at(chart_rect);
            draw_chart_clock_badge(
                Some(ui),
                &painter,
                plot_rect,
                chart_rect,
                utc_time,
                true,
                &mut replay_mode,
                1,
                &overviews,
            );
        });
    });
    let mut release2 = egui::RawInput::default();
    release2.events.push(egui::Event::PointerButton {
        pos: badge_rect.center(),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_headless(&ctx, release2, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let painter = ui.painter_at(chart_rect);
            draw_chart_clock_badge(
                Some(ui),
                &painter,
                plot_rect,
                chart_rect,
                utc_time,
                true,
                &mut replay_mode,
                1,
                &overviews,
            );
        });
    });
    assert_eq!(
        replay_mode,
        ChartTimeDisplayMode::Jst,
        "Replay mode should toggle back to JST on second click"
    );
}
