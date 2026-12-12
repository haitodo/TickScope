//! State Rebuilder: Atomic state reconstruction and warm-up pipeline for SEEK operations.

use super::clock::VirtualClock;
use super::driver::{make_ingress_tick_batch, make_ingress_tick_batch_with_mono};
use super::merge_stream::MergeStream;
use super::parquet_source::ReplayTick;
use crate::core::types::{BrokerId, MonoNs, RunId, SessionId};
use crate::protocol::IngressItem;
use crate::tick::engine::TickEngine;
use parking_lot::{Condvar, Mutex, RwLock};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy)]
pub struct RebuildTarget {
    pub target_utc_ms: i64,
    pub is_playing: bool,
    pub multiplier: f64,
    pub session_id: SessionId,
    pub run_id: RunId,
}

pub struct ReplayHandles<'a> {
    pub clock: &'a VirtualClock,
    pub engine: &'a Arc<Mutex<TickEngine>>,
    pub merge_stream: &'a Arc<RwLock<MergeStream>>,
    pub tick_wake: &'a Arc<(Mutex<bool>, Condvar)>,
}

pub struct StateRebuilder;

impl StateRebuilder {
    /// Perform atomic state rebuild for the specified target timestamp.
    /// Ingests historical ticks covering the full retention window (e.g. 2 hours)
    /// to reconstruct Candlesticks across all timeframes (S1, S5, S10, M1) and indicators instantaneously.
    pub fn rebuild_at(target: RebuildTarget, handles: ReplayHandles<'_>) {
        Self::rebuild_and_publish(target, handles, None);
    }

    pub(super) fn rebuild_and_publish(
        target: RebuildTarget,
        handles: ReplayHandles<'_>,
        session_epoch: Option<&AtomicU64>,
    ) {
        let RebuildTarget {
            target_utc_ms,
            is_playing,
            multiplier,
            session_id,
            run_id,
        } = target;
        let ReplayHandles {
            clock,
            engine,
            merge_stream,
            tick_wake,
        } = handles;

        log::info!(
            "[StateRebuilder] Rebuilding state at target_utc: {target_utc_ms} (session: {session_id})"
        );

        // Freeze clock immediately so PlaybackPump pauses during state reconstruction
        clock.set_playing(false);

        // 1. Read retention config briefly without holding the engine lock during disk I/O
        let (max_retention_ms, visible_ticks) = {
            let eng = engine.lock();
            let retention = eng
                .config
                .history
                .retentions
                .iter()
                .map(|r| r.period_ms.saturating_mul(r.slots as i64))
                .max()
                .unwrap_or(7_200_000)
                .max(7_200_000);
            (retention, eng.config.display.visible_ticks)
        };

        // 2. Ensure partitions and warmup ticks are loaded outside engine.lock() so 60Hz publishers never stall on Parquet I/O
        let mut stream = merge_stream.write();
        if let Err(error) = stream.load_for_utc_ms(target_utc_ms) {
            log::warn!("Could not load all replay sources: {error}");
        }
        let warmup_from_utc = target_utc_ms.saturating_sub(max_retention_ms);
        let broker_groups: BTreeMap<BrokerId, Vec<ReplayTick>> = stream
            .warmup_by_broker(warmup_from_utc, target_utc_ms)
            .filter(|(_, ticks)| !ticks.is_empty())
            .collect();

        // Candles need the entire per-broker history. Only the quote chart needs a
        // cross-broker sort, with one extra price per broker to seed the visible range.
        let mut chart_ticks = Vec::new();
        for ticks in broker_groups.values() {
            let start = ticks.len().saturating_sub(visible_ticks.saturating_add(1));
            chart_ticks.extend_from_slice(&ticks[start..]);
        }
        chart_ticks.sort_by_key(|t| (t.effective_utc_ms(), t.broker_id));

        let target_mono = MonoNs((target_utc_ms.max(0) as u64).saturating_mul(1_000_000));

        // 3. Reconstruct in-memory engine state atomically under lock
        let mut eng = engine.lock();
        eng.reset_state();

        for source in &stream.sources {
            let broker_id = source.broker_id;
            if source.current_ticks.is_empty() {
                eng.on_ingress_item(IngressItem::End {
                    broker_id,
                    generation: 1,
                    reason: format!("No historical data for broker {}", source.broker_name),
                });
            } else {
                eng.on_ingress_item(IngressItem::Connected {
                    broker_id,
                    generation: 1,
                    connected_at_mono: target_mono,
                });
            }
        }

        // 4. Batch load warm-up ticks covering the full retention window
        eng.set_suppress_quote_history(true);
        for (b_id, b_ticks) in broker_groups {
            // reset_state cleared every sequence ledger. Each non-empty group ends
            // with one live tick anchored to the seek time to establish freshness.
            let (history, last_tick) = b_ticks.split_at(b_ticks.len() - 1);
            let mut seq = 0;
            for chunk in history.chunks(4096) {
                let item = make_ingress_tick_batch(b_id, session_id, chunk, seq, true, run_id);
                seq += chunk.len() as u64;
                eng.on_ingress_item(item);
            }
            eng.on_ingress_item(make_ingress_tick_batch_with_mono(
                b_id,
                session_id,
                last_tick,
                seq,
                false,
                run_id,
                Some(target_mono),
            ));
        }

        // A quiet broker can hold back live frames until this drain. Keep per-tick
        // history disabled until all of them have been processed.
        eng.advance_connected_watermarks(target_mono);
        eng.set_suppress_quote_history(false);
        eng.rebuild_quote_history_from_replay_ticks(&chart_ticks, target_utc_ms);

        // Warmup includes every tick at the target millisecond. Resume strictly after it.
        stream.seek_to_utc(target_utc_ms.saturating_add(1));
        clock.set_time(target_utc_ms);
        clock.set_multiplier(multiplier);
        clock.set_playing(is_playing);
        // Publish the new epoch while both locks are held. A pump pass that sampled
        // the previous epoch must neither pop this cursor nor submit to this engine.
        if let Some(epoch) = session_epoch {
            epoch.store(session_id, Ordering::SeqCst);
        }
        drop(eng);
        drop(stream);

        // Signal snapshot publisher immediately
        let (lock, cvar) = &**tick_wake;
        let mut pending = lock.lock();
        *pending = true;
        cvar.notify_one();
    }
}
