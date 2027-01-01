//! Quantitative GPU rendering, draw-call batching, mesh caching, and low-latency
//! projection regression tests.

use std::collections::HashMap;
use std::sync::Arc;
use tick_scope::config::{AppConfig, BrokerConfig, TimezoneRule};
use tick_scope::core::models::{
    BrokerMids, BrokerOverview, CandleSlot, CandleView, Ohlc, PriceMode, RealtimeQuotePoint,
    SlotCoverage, SlotState, TickCandleBar,
};
use tick_scope::core::ports::UiProjectionDemand;
use tick_scope::core::types::{
    BrokerId, ConnectionState, FreshnessState, HealthState, MonoNs, Quote, RunId, TickId, UtcMs,
};
use tick_scope::protocol::{
    BatchAckPayload, Frame, FramePayload, Header, HeartbeatPayload, IngressItem, ReceivedFrame,
    TickRecord, BATCH_ACK_PAYLOAD_LENGTH, HEADER_LENGTH, HEARTBEAT_PAYLOAD_LENGTH, MAGIC_TICK,
    MSG_TYPE_BATCH_ACK, MSG_TYPE_HEARTBEAT, MSG_TYPE_TICK_BATCH, PROTOCOL_VERSION,
    TICK_RECORD_LENGTH,
};
use tick_scope::tick::engine::TickEngine;
use tick_scope::ui::chart::{
    draw_candlestick_chart_for_brokers, draw_realtime_quote_path_chart_with_visibility,
    draw_tick_candle_view, ChartTheme, ChartXAxisMode,
};
use tick_scope::ui::settings::{CandleFollowCriteria, CandlePriceScaleMode};

fn count_primitives(primitives: &[egui::ClippedPrimitive]) -> (usize, usize, usize) {
    let mut draw_calls = 0;
    let mut vertices = 0;
    let mut triangles = 0;
    for cp in primitives {
        if let egui::epaint::Primitive::Mesh(mesh) = &cp.primitive {
            draw_calls += 1;
            vertices += mesh.vertices.len();
            triangles += mesh.indices.len() / 3;
        }
    }
    (draw_calls, vertices, triangles)
}

#[test]
fn candlestick_chart_eliminates_clip_rect_thrashing_and_caches_static_mesh() {
    let broker_ids: Vec<BrokerId> = (1..=5).collect();
    let total_slots = 100usize;
    let mut slot_starts = Vec::with_capacity(total_slots);
    for i in 0..total_slots {
        slot_starts.push(UtcMs((i as i64) * 10_000));
    }

    let build_view = |live_close: f64| -> CandleView {
        let mut slots_by_broker = HashMap::new();
        for &bid in &broker_ids {
            let mut slots = Vec::with_capacity(total_slots);
            for (i, &start) in slot_starts.iter().enumerate() {
                // Intentionally oscillate outside a tight ±2.5 pip fixed scale so many bars
                // emit out-of-bounds top/bottom clip markers (previously causing hundreds of draw calls).
                let wave = ((i as f64 + f64::from(bid)) * 0.45).sin() * 0.06;
                let open = 155.000 + wave;
                let close = if i + 1 == total_slots && bid == 1 {
                    live_close
                } else {
                    open + 0.008
                };
                let high = open.max(close) + 0.012;
                let low = open.min(close) - 0.012;
                slots.push(CandleSlot {
                    broker_id: bid,
                    segment_id: 1,
                    period_ms: 10_000,
                    start_utc_ms: start,
                    state: if i + 1 == total_slots {
                        SlotState::Active
                    } else {
                        SlotState::Closed
                    },
                    ohlc: Some(Ohlc {
                        open,
                        high,
                        low,
                        close,
                        open_key: (start, 1),
                        close_key: (start, 2),
                    }),
                    tick_count: 10,
                    revision: 1,
                    coverage: SlotCoverage::Full,
                });
            }
            slots_by_broker.insert(bid, slots);
        }
        CandleView {
            period_ms: 10_000,
            slot_starts: slot_starts.clone(),
            slots_by_broker,
        }
    };

    let overviews: Vec<BrokerOverview> = broker_ids
        .iter()
        .map(|&bid| BrokerOverview {
            broker_id: bid,
            name: format!("Broker{bid}"),
            symbol: "USDJPY".to_string(),
            latest_quote: Some(Quote {
                tick_id: TickId {
                    broker_id: bid,
                    session_id: 1,
                    sequence: 1,
                },
                bid: 155.000,
                ask: 155.002,
                mid: 155.001,
                spread: 0.002,
                rx_mono_ns: MonoNs(1_000_000_000),
                utc_ms: Some(UtcMs(990_000)),
                is_warmup: false,
                is_valid: true,
            }),
            health: HealthState {
                broker_id: bid,
                connection: ConnectionState::Connected,
                data_freshness: FreshnessState::Live,
                ..Default::default()
            },
            ..Default::default()
        })
        .collect();

    let ctx = egui::Context::default();
    tick_scope::ui::setup_fonts(&ctx);
    ctx.set_pixels_per_point(1.5);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1800.0, 520.0));
    let theme = ChartTheme::default();

    let render_frame =
        |view: &CandleView| -> (Vec<egui::epaint::ClippedShape>, Vec<egui::ClippedPrimitive>) {
            let input = egui::RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let painter = ui.painter_at(rect);
                let mut anchor = Some(155.000);
                let mut latch = None;
                draw_candlestick_chart_for_brokers(
                    &painter,
                    rect,
                    Some(view),
                    &broker_ids,
                    &overviews,
                    5.0,
                    CandlePriceScaleMode::Fixed(5.0),
                    CandleFollowCriteria::Median,
                    0.01,
                    &mut anchor,
                    &mut latch,
                    Some(155.000),
                    1_000,
                    MonoNs(1_000_000_000),
                    PriceMode::Bid,
                    &theme,
                );
            });
            out.textures_delta.clear();
            let shapes = out.shapes;
            let primitives = ctx.tessellate(shapes.clone(), 1.5);
            (shapes, primitives)
        };

    let view1 = build_view(155.005);
    let _ = render_frame(&view1); // warm font layout pass
    let (shapes1, prims1) = render_frame(&view1);
    let (draw_calls, vertices, triangles) = count_primitives(&prims1);
    println!(
        "[Candlestick 500 bars + clip markers] draw_calls={draw_calls}, vertices={vertices}, triangles={triangles}"
    );

    // 500 multi-broker candles with dozens of out-of-bounds clip markers must merge cleanly
    // into at most a few scissor groups instead of hundreds of split draw calls.
    assert!(
        draw_calls <= 5,
        "Expected <= 5 merged GPU draw calls for 500 candles + clip markers, got {draw_calls}"
    );
    assert!(
        vertices <= 7_500 && triangles <= 4_500,
        "Expected compact unfeathered geometry for 500 candles, got {vertices} vertices / {triangles} triangles"
    );

    // Live tick updates only the rightmost active candle: the static historical `Arc<Mesh>` must be reused!
    let view2 = build_view(155.018);
    let (shapes2, _) = render_frame(&view2);

    let first_large_mesh = |shapes: &[egui::epaint::ClippedShape]| -> Arc<egui::Mesh> {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Mesh(m) if m.vertices.len() > 500 => Some(Arc::clone(m)),
                _ => None,
            })
            .expect("static historical candle mesh should exist")
    };
    assert!(
        Arc::ptr_eq(&first_large_mesh(&shapes1), &first_large_mesh(&shapes2)),
        "Historical candle Arc<Mesh> must hit cache with zero CPU rebuild when only the live candle moves"
    );
}

#[test]
fn tick_candle_chart_batches_into_minimal_draw_calls_and_reuses_static_mesh() {
    let mut bars = Vec::with_capacity(200);
    for i in 0..200 {
        let base = 155.000 + ((i as f64) * 0.25).sin() * 0.03;
        bars.push(TickCandleBar {
            open: base,
            high: base + 0.004,
            low: base - 0.004,
            close: base + if i % 2 == 0 { 0.003 } else { -0.003 },
            time_sec: 10_000 + (i as i64) * 4,
            is_minute_changed: i > 0 && i % 15 == 0,
            is_confirmed: i + 1 < 200,
        });
    }

    let ctx = egui::Context::default();
    tick_scope::ui::setup_fonts(&ctx);
    ctx.set_pixels_per_point(1.5);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 300.0));
    let theme = ChartTheme::default();

    let render = |candles: &[TickCandleBar]| {
        let input = egui::RawInput {
            screen_rect: Some(rect),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let painter = ui.painter_at(rect);
            draw_tick_candle_view(
                &painter, rect, candles, "JFX", 32_400, 0.01, 3.0, true, &theme, None,
            );
        });
        out.textures_delta.clear();
        let shapes = out.shapes;
        let prims = ctx.tessellate(shapes.clone(), 1.5);
        (shapes, prims)
    };

    let _ = render(&bars);
    let (shapes1, prims1) = render(&bars);
    let (draw_calls, vertices, triangles) = count_primitives(&prims1);
    println!(
        "[TickCandle 200 bars] draw_calls={draw_calls}, vertices={vertices}, triangles={triangles}"
    );
    assert!(
        draw_calls <= 4,
        "Expected <= 4 GPU draw calls for 200 tick candles, got {draw_calls}"
    );
    assert!(
        vertices <= 2_200 && triangles <= 1_400,
        "Expected unfeathered 4-vertex/2-triangle bars for 200 tick candles, got {vertices}v / {triangles}t"
    );

    // Move the unconfirmed rightmost bar inside the existing visible price range -> static mesh cache hit!
    bars.last_mut().unwrap().close += 0.001;
    let (shapes2, _) = render(&bars);
    let find_static = |shapes: &[egui::epaint::ClippedShape]| -> Arc<egui::Mesh> {
        shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Mesh(m) if m.vertices.len() > 400 => Some(Arc::clone(m)),
                _ => None,
            })
            .expect("confirmed tick-candle static mesh")
    };
    assert!(
        Arc::ptr_eq(&find_static(&shapes1), &find_static(&shapes2)),
        "Confirmed Tick Candle Arc<Mesh> must be reused without CPU rebuild on intra-range tick updates"
    );
}

#[test]
fn quote_path_m4_decimation_bounds_burst_vertices() {
    let brokers: Vec<BrokerOverview> = (1..=5)
        .map(|bid| BrokerOverview {
            broker_id: bid,
            name: format!("B{bid}"),
            symbol: "USDJPY".to_string(),
            health: HealthState {
                broker_id: bid,
                connection: ConnectionState::Connected,
                data_freshness: FreshnessState::Live,
                ..Default::default()
            },
            ..Default::default()
        })
        .collect();

    // 1,200 ticks concentrated into a 2-second burst inside a 60-second window (~27px wide!)
    let mut quote_points = Vec::with_capacity(1_200);
    let base_ns = 58_000_000_000u64;
    for i in 0..1_200u64 {
        let mut mids = BrokerMids::new();
        for bid in 1..=5 {
            let p = 155.000 + (((i + u64::from(bid)) as f64) * 0.7).sin() * 0.015;
            mids.insert(bid, p);
        }
        quote_points.push(RealtimeQuotePoint {
            mono_ns: MonoNs(base_ns + i * 1_500_000),
            consensus_mid: Some(155.000),
            broker_mids: mids,
        });
    }

    let ctx = egui::Context::default();
    tick_scope::ui::setup_fonts(&ctx);
    ctx.set_pixels_per_point(1.5);
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 300.0));
    let theme = ChartTheme::default();
    let input = egui::RawInput {
        screen_rect: Some(rect),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let painter = ui.painter_at(rect);
        let mut anchor = Some(155.000);
        draw_realtime_quote_path_chart_with_visibility(
            &painter,
            rect,
            &quote_points,
            &brokers,
            None,
            (1, 2),
            ChartXAxisMode::ReceiveTime,
            MonoNs(60_000_000_000),
            60,
            1_200,
            0.01,
            5.0,
            0.4,
            &mut anchor,
            &theme,
        );
    });
    out.textures_delta.clear();
    let prims = ctx.tessellate(out.shapes, 1.5);
    let (draw_calls, vertices, triangles) = count_primitives(&prims);
    println!(
        "[QuotePath 5x1200 burst M4] draw_calls={draw_calls}, vertices={vertices}, triangles={triangles}"
    );

    // Without M4 decimation, 6 lines * 1,200 sharp zig-zag points tessellate into >35,000 vertices.
    // With M4 decimation across ~40 physical pixel columns, total vertices stay well below 6,000.
    assert!(
        vertices < 6_000,
        "M4 decimation should bound dense 1,200-tick burst tessellation below 6,000 vertices, got {vertices}"
    );
}

#[test]
fn steady_heartbeats_and_acks_do_not_bump_projection_revision_and_ui_demand_filters_views() {
    let cfg = AppConfig {
        brokers: vec![
            BrokerConfig {
                id: 1,
                name: "JFX".to_string(),
                timezone_rule: TimezoneRule::NyClose,
                utc_offset_sec: 10_800,
                utc_verified: true,
                auto_utc_offset: false,
                ..BrokerConfig::default()
            },
            BrokerConfig {
                id: 2,
                name: "OANDA".to_string(),
                port: 39002,
                timezone_rule: TimezoneRule::NyClose,
                utc_offset_sec: 10_800,
                utc_verified: true,
                auto_utc_offset: false,
                ..BrokerConfig::default()
            },
        ],
        ..AppConfig::default()
    };
    let mut engine = TickEngine::new(cfg);
    let run_id = RunId([7u8; 16]);

    for bid in [1, 2] {
        engine.on_ingress_item(IngressItem::Connected {
            broker_id: bid,
            generation: 1,
            connected_at_mono: MonoNs(10_000_000),
        });
    }

    let send_hb = |eng: &mut TickEngine, bid: BrokerId, mono_ms: u64| {
        eng.on_ingress_item(IngressItem::Frame(ReceivedFrame {
            frame: Frame {
                header: Header {
                    magic: MAGIC_TICK,
                    protocol_version: PROTOCOL_VERSION,
                    message_type: MSG_TYPE_HEARTBEAT,
                    header_length: HEADER_LENGTH,
                    header_flags: 0,
                    broker_id: bid,
                    session_id: 1,
                    sequence_start: 0,
                    tick_count: 0,
                    payload_length: HEARTBEAT_PAYLOAD_LENGTH as u32,
                },
                payload: FramePayload::Heartbeat(HeartbeatPayload {
                    session_id: 1,
                    last_sequence: 0,
                    last_tick_time_msc: 0,
                    server_utc_offset_sec: 10_800,
                    heartbeat_elapsed_us: 100_000,
                }),
            },
            raw_wire_bytes: Arc::default(),
            run_id,
            rx_mono_ns: MonoNs(mono_ms * 1_000_000),
            rx_unix_ns: Some(1_700_000_000_000_000_000),
            connection_generation: 1,
            frame_index: 1,
        }));
    };

    // Initial heartbeats transition Unknown -> Ok, bumping revision once per broker.
    send_hb(&mut engine, 1, 100);
    send_hb(&mut engine, 2, 100);
    let rev_after_initial_hb = engine.make_projection(UtcMs(1_700_000_000_000)).revision;

    // Subsequent steady-state heartbeats within half timeout (e.g. +200ms < 750ms) and BatchAcks
    // must NOT trigger redundant UI snapshot rebuilds / GPU repaints.
    send_hb(&mut engine, 1, 250);
    send_hb(&mut engine, 2, 300);
    engine.on_ingress_item(IngressItem::Frame(ReceivedFrame {
        frame: Frame {
            header: Header {
                magic: MAGIC_TICK,
                protocol_version: PROTOCOL_VERSION,
                message_type: MSG_TYPE_BATCH_ACK,
                header_length: HEADER_LENGTH,
                header_flags: 0,
                broker_id: 1,
                session_id: 1,
                sequence_start: 0,
                tick_count: 0,
                payload_length: BATCH_ACK_PAYLOAD_LENGTH as u32,
            },
            payload: FramePayload::BatchAck(BatchAckPayload { sequence_end: 0 }),
        },
        raw_wire_bytes: Arc::default(),
        run_id,
        rx_mono_ns: MonoNs(320_000_000),
        rx_unix_ns: None,
        connection_generation: 1,
        frame_index: 2,
    }));

    assert_eq!(
        engine.make_projection(UtcMs(1_700_000_000_320)).revision,
        rev_after_initial_hb,
        "Steady heartbeats and BatchAcks must not bump projection_revision"
    );

    // Feed live ticks to both brokers so all series exist, then verify `make_ui_projection`
    // materializes strictly the active views requested by `UiProjectionDemand`.
    for (bid, price) in [(1, 155.000), (2, 155.010), (1, 155.005), (2, 155.015)] {
        let seq = if price > 155.002 && bid == 1 || price > 155.012 && bid == 2 {
            2
        } else {
            1
        };
        engine.on_ingress_item(IngressItem::Frame(ReceivedFrame {
            frame: Frame {
                header: Header {
                    magic: MAGIC_TICK,
                    protocol_version: PROTOCOL_VERSION,
                    message_type: MSG_TYPE_TICK_BATCH,
                    header_length: HEADER_LENGTH,
                    header_flags: 0,
                    broker_id: bid,
                    session_id: 1,
                    sequence_start: seq,
                    tick_count: 1,
                    payload_length: TICK_RECORD_LENGTH as u32,
                },
                payload: FramePayload::TickBatch(vec![TickRecord {
                    sequence: seq,
                    broker_time_msc: 1_700_010_800_500,
                    ea_elapsed_us: 50,
                    bid: price,
                    ask: price + 0.002,
                    last: price + 0.001,
                    volume: 1,
                    volume_real: 1.0,
                    flags: 0,
                    reserved: 0,
                }]),
            },
            raw_wire_bytes: Arc::default(),
            run_id,
            rx_mono_ns: MonoNs(400_000_000 + seq * 10_000_000),
            rx_unix_ns: Some(1_700_000_000_500_000_000),
            connection_generation: 1,
            frame_index: 3,
        }));
    }

    let demand = UiProjectionDemand {
        all_views: false,
        candle_request: Some((10_000, PriceMode::Bid)),
        needs_quote_path: false,
        tick_candle_broker: Some(1),
        window_minimized: false,
    };
    let ui_proj = engine.make_ui_projection(UtcMs(1_700_000_000_600), MonoNs(450_000_000), demand);
    assert_eq!(ui_proj.candle_views.len(), 1);
    assert!(ui_proj.candle_views.contains_key(&10_000));
    assert!(ui_proj.mid_candle_views.is_empty());
    assert!(ui_proj.realtime_quote_points.is_empty());
    assert_eq!(ui_proj.tick_candles.len(), 1);
    assert!(ui_proj.tick_candles.contains_key(&1));
}

#[test]
fn broker_mids_inline_and_spill_serde_roundtrip() {
    let mut inline = BrokerMids::new();
    for id in [5, 2, 8, 1, 3] {
        inline.insert(id, 150.0 + f64::from(id) * 0.01);
    }
    assert_eq!(inline.len(), 5);
    assert_eq!(inline.get(&2), Some(&150.02));
    let json = serde_json::to_string(&inline).unwrap();
    let decoded: BrokerMids = serde_json::from_str(&json).unwrap();
    assert_eq!(inline, decoded);

    // Spill past 8 brokers up to 24 brokers
    let mut spilled = BrokerMids::new();
    for id in (1..=24).rev() {
        spilled.insert(id, 140.0 + f64::from(id) * 0.1);
    }
    assert_eq!(spilled.len(), 24);
    for id in 1..=24 {
        assert_eq!(spilled.get(&id), Some(&(140.0 + f64::from(id) * 0.1)));
    }
    let json_spilled = serde_json::to_string(&spilled).unwrap();
    let decoded_spilled: BrokerMids = serde_json::from_str(&json_spilled).unwrap();
    assert_eq!(spilled, decoded_spilled);
}
