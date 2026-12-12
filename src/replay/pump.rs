//! Playback Pump: High-throughput adaptive dynamic batching tick pipeline.
//! Ingests chronological merged ticks from Parquet sources into `TickEngine` with zero latency lag.

use super::clock::VirtualClock;
use super::driver::make_ingress_tick_batch;
use super::merge_stream::MergeStream;
use crate::core::types::{BrokerId, MonoNs, RunId};
use crate::protocol::IngressItem;
use crate::tick::engine::TickEngine;
use parking_lot::{Condvar, Mutex, RwLock};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub const MIN_BATCH_SIZE: usize = 256;
pub const MAX_BATCH_SIZE: usize = 4096;

pub struct PlaybackPump;

impl PlaybackPump {
    /// Spawns the dedicated high-performance playback worker thread.
    pub fn spawn(
        run_id: RunId,
        clock: VirtualClock,
        engine: Arc<Mutex<TickEngine>>,
        merge_stream: Arc<RwLock<MergeStream>>,
        running: Arc<AtomicBool>,
        tick_wake: Arc<(Mutex<bool>, Condvar)>,
        session_epoch: Arc<AtomicU64>,
    ) -> thread::JoinHandle<()> {
        thread::spawn(move || {
            Self::run_loop(
                run_id,
                clock,
                engine,
                merge_stream,
                running,
                tick_wake,
                session_epoch,
            );
        })
    }

    /// Feeds chronologically merged ticks into the engine.
    ///
    /// The engine stamps every tick of a frame with the frame's `rx_mono_ns`, which is what the
    /// Realtime Quote Path uses as its X coordinate. Ticks are therefore only grouped when they
    /// share the same broker and the same effective receive time; grouping any further (e.g. a
    /// whole broker batch popped after a clock catch-up jump) would collapse many ticks onto a
    /// single X position and draw them as vertical zig-zag noise.
    pub fn dispatch_replay_ticks(
        eng: &mut TickEngine,
        ticks: &[super::parquet_source::ReplayTick],
        session: crate::core::types::SessionId,
        run_id: RunId,
        next_sequences: &mut HashMap<BrokerId, u64>,
    ) {
        if ticks.is_empty() {
            return;
        }
        // Batch frames safely below `max_frames_per_broker` so merge runs once per chunk
        // without risking false MERGE_BACKPRESSURE overload diagnostics.
        let max_batch_frames = eng.config.ingress.max_frames_per_broker.clamp(1, 64);
        let mut batch = Vec::with_capacity(max_batch_frames);
        let mut start = 0;
        while start < ticks.len() {
            let b_id = ticks[start].broker_id;
            let eff = ticks[start].effective_utc_ms();
            let mut end = start + 1;
            while end < ticks.len()
                && ticks[end].broker_id == b_id
                && ticks[end].effective_utc_ms() == eff
            {
                end += 1;
            }
            let group = &ticks[start..end];
            if eng.channels.get(&b_id).is_some_and(|ch| !ch.is_connected) {
                // The seek month was missing, but playback reached a later partition.
                eng.on_ingress_item(IngressItem::Connected {
                    broker_id: b_id,
                    generation: 1,
                    connected_at_mono: MonoNs((eff.max(0) as u64).saturating_mul(1_000_000)),
                });
            }
            let seq = next_sequences.entry(b_id).or_insert_with(|| {
                eng.channels
                    .get(&b_id)
                    .map_or(0, |c| c.ledger.expected_sequence())
            });
            let item = make_ingress_tick_batch(b_id, session, group, *seq, false, run_id);
            *seq += group.len() as u64;
            batch.push(item);
            if batch.len() >= max_batch_frames || end == ticks.len() {
                eng.on_ingress_batch(batch.drain(..), MonoNs::ZERO);
                // MergeStream already ordered all brokers up to this point. Quiet brokers
                // must not hold earlier chunks in the queue while we dispatch the next one.
                eng.advance_connected_watermarks(MonoNs(
                    (eff.max(0) as u64).saturating_mul(1_000_000),
                ));
            }
            start = end;
        }
    }

    /// Adaptive dynamic batching loop.
    /// When behind virtual time (e.g. high multiplier or burst activity), pulls up to
    /// 4096 ticks per pass without sleeping to ensure instantaneous catch-up.
    /// Once caught up, performs cooperative minimal yields to maintain low CPU overhead.
    fn run_loop(
        run_id: RunId,
        clock: VirtualClock,
        engine: Arc<Mutex<TickEngine>>,
        merge_stream: Arc<RwLock<MergeStream>>,
        running: Arc<AtomicBool>,
        tick_wake: Arc<(Mutex<bool>, Condvar)>,
        session_epoch: Arc<AtomicU64>,
    ) {
        let mut next_sequences: HashMap<BrokerId, u64> = HashMap::new();
        let mut last_session = session_epoch.load(Ordering::SeqCst);
        let mut current_batch_limit = MIN_BATCH_SIZE;
        let mut tick_buf = Vec::with_capacity(MAX_BATCH_SIZE);
        let mut last_drained_utc = i64::MIN;
        let mut last_idle_watermark_push = Instant::now();
        let mut has_unflushed_pending = false;

        while running.load(Ordering::SeqCst) {
            let current_session = session_epoch.load(Ordering::SeqCst);
            if current_session != last_session {
                next_sequences.clear();
                last_session = current_session;
                current_batch_limit = MIN_BATCH_SIZE;
                last_drained_utc = i64::MIN;
                has_unflushed_pending = false;
            }

            let is_playing = clock.is_playing();
            let current_utc = clock.current_utc_ms();

            if !is_playing && (current_utc == 0 || last_drained_utc == current_utc) {
                thread::sleep(Duration::from_millis(10));
                continue;
            }

            {
                let mut stream = merge_stream.write();
                // A seek may have replaced the cursor while we waited for the lock.
                // Checking only after pop would discard ticks from the new session.
                if session_epoch.load(Ordering::SeqCst) != current_session {
                    continue;
                }
                stream.pop_up_to_buf(current_utc, current_batch_limit, &mut tick_buf);
            }

            let tick_count = tick_buf.len();
            let has_more = tick_count >= current_batch_limit;

            // Dynamically scale batch limit: expand up to MAX_BATCH_SIZE when lagging,
            // back off to MIN_BATCH_SIZE when caught up.
            if has_more {
                current_batch_limit = (current_batch_limit * 2).min(MAX_BATCH_SIZE);
            } else {
                current_batch_limit = (current_batch_limit / 2).max(MIN_BATCH_SIZE);
            }

            let needs_engine_pass = !tick_buf.is_empty()
                || !is_playing
                || has_unflushed_pending
                || last_idle_watermark_push.elapsed() >= Duration::from_millis(16);

            if needs_engine_pass {
                let current_mono = MonoNs((current_utc.max(0) as u64).saturating_mul(1_000_000));

                let (should_wake, still_pending) = {
                    let mut eng = engine.lock();
                    if session_epoch.load(Ordering::SeqCst) != current_session {
                        continue;
                    }
                    let rev_before = eng.projection_revision;
                    if !tick_buf.is_empty() {
                        Self::dispatch_replay_ticks(
                            &mut eng,
                            &tick_buf,
                            current_session,
                            run_id,
                            &mut next_sequences,
                        );
                    }

                    // A full buffer can leave earlier events in the stream. Advancing to
                    // the clock now would expire their pending lead/lag matches.
                    if !has_more {
                        eng.advance_connected_watermarks(current_mono);
                    }
                    (
                        eng.projection_revision != rev_before || !is_playing,
                        eng.has_pending_frames(),
                    )
                };

                has_unflushed_pending = still_pending;
                last_idle_watermark_push = Instant::now();

                if should_wake {
                    // Signal snapshot publisher immediately to reflect latest quotes & candles
                    let (lock, cvar) = &*tick_wake;
                    let mut pending = lock.lock();
                    if !*pending {
                        *pending = true;
                        cvar.notify_one();
                    }
                }
            }

            // Record last drained timestamp when pause drain has caught up
            if !is_playing && !has_more {
                last_drained_utc = current_utc;
            }

            // When there are more ticks queued up to current_utc, do not sleep!
            // Immediately loop to drain remaining ticks with zero lag.
            if has_more {
                thread::yield_now();
            } else {
                // Caught up with virtual time: sleep briefly
                thread::sleep(Duration::from_millis(1));
            }
        }
    }
}
