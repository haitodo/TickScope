//! `UiSnapshot` builder and atomic `ArcSwap` exchange.

use crate::core::models::{EngineProjection, UiSnapshot, SCHEMA_REVISION};
use crate::core::ports::{SnapshotExchangePort, UiProjectionDemand};
use crate::core::types::{MonoNs, RunId, UtcMs};
use arc_swap::ArcSwap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub struct SnapshotBuilder {
    run_id: RunId,
    snapshot_revision: AtomicU64,
}

impl SnapshotBuilder {
    #[must_use]
    pub const fn new(run_id: RunId) -> Self {
        Self {
            run_id,
            snapshot_revision: AtomicU64::new(0),
        }
    }

    pub fn build(
        &self,
        projection: &EngineProjection,
        display_now_utc: UtcMs,
        now_mono: MonoNs,
        timeframe_ms: i64,
    ) -> Arc<UiSnapshot> {
        self.build_owned(projection.clone(), display_now_utc, now_mono, timeframe_ms)
    }

    /// Move an owned projection directly into the snapshot without cloning its collections.
    pub fn build_owned(
        &self,
        projection: EngineProjection,
        display_now_utc: UtcMs,
        now_mono: MonoNs,
        _timeframe_ms: i64,
    ) -> Arc<UiSnapshot> {
        let snap_rev = self.snapshot_revision.fetch_add(1, Ordering::SeqCst) + 1;

        Arc::new(UiSnapshot {
            schema_revision: SCHEMA_REVISION,
            snapshot_revision: snap_rev,
            projection_revision: projection.revision,
            run_id: self.run_id,
            built_mono_ns: now_mono,
            processed_watermark_ns: projection.watermark_ns,
            display_now_utc,
            active_pair: projection.active_pair,
            broker_overviews: projection.broker_overviews,
            active_pair_comparison: projection.active_pair_comparison,
            active_candles: None,
            candle_views: projection.candle_views,
            mid_candle_views: projection.mid_candle_views,
            diagnostics: projection.global_diagnostics,
            consensus: projection.consensus,
            active_clusters: projection.active_clusters,
            current_breadth: projection.current_breadth,
            fingerprints: projection.fingerprints,
            hypotheses: projection.hypotheses,
            latency_summary: projection.latency_summary,
            realtime_quote_points: projection.realtime_quote_points,
            tick_candles: projection.tick_candles,
        })
    }
}

type RepaintSignal = Arc<dyn Fn() + Send + Sync>;
type ImmediateSnapshotProvider = Arc<dyn Fn(UiProjectionDemand) -> Arc<UiSnapshot> + Send + Sync>;

pub struct SnapshotExchange {
    current: ArcSwap<UiSnapshot>,
    repaint_signal: parking_lot::RwLock<Option<RepaintSignal>>,
    ui_demand: parking_lot::RwLock<UiProjectionDemand>,
    demand_wake_signal: parking_lot::RwLock<Option<RepaintSignal>>,
    immediate_provider: parking_lot::RwLock<Option<ImmediateSnapshotProvider>>,
}

impl SnapshotExchange {
    #[must_use]
    pub fn new(initial: Arc<UiSnapshot>) -> Self {
        Self {
            current: ArcSwap::from(initial),
            repaint_signal: parking_lot::RwLock::new(None),
            ui_demand: parking_lot::RwLock::new(UiProjectionDemand::all()),
            demand_wake_signal: parking_lot::RwLock::new(None),
            immediate_provider: parking_lot::RwLock::new(None),
        }
    }

    #[must_use]
    pub fn new_empty(run_id: RunId) -> Self {
        let initial = UiSnapshot {
            run_id,
            ..Default::default()
        };
        Self::new(Arc::new(initial))
    }
}

impl SnapshotExchangePort for SnapshotExchange {
    fn publish(&self, snapshot: Arc<UiSnapshot>) {
        self.current.store(snapshot);
        let guard = self.repaint_signal.read();
        if let Some(signal) = guard.as_ref() {
            signal();
        }
    }

    fn load_latest(&self) -> Arc<UiSnapshot> {
        self.current.load_full()
    }

    fn register_repaint_signal(&self, signal: Arc<dyn Fn() + Send + Sync>) {
        *self.repaint_signal.write() = Some(signal);
    }

    fn update_ui_demand(&self, demand: UiProjectionDemand) {
        let changed = {
            let mut guard = self.ui_demand.write();
            if *guard == demand {
                false
            } else {
                *guard = demand;
                true
            }
        };
        if changed && !demand.window_minimized {
            let guard = self.demand_wake_signal.read();
            if let Some(wake) = guard.as_ref() {
                wake();
            }
        }
    }

    fn ui_demand(&self) -> UiProjectionDemand {
        *self.ui_demand.read()
    }

    fn register_demand_wake_signal(&self, signal: Arc<dyn Fn() + Send + Sync>) {
        *self.demand_wake_signal.write() = Some(signal);
    }

    fn register_immediate_snapshot_provider(
        &self,
        provider: Arc<dyn Fn(UiProjectionDemand) -> Arc<UiSnapshot> + Send + Sync>,
    ) {
        *self.immediate_provider.write() = Some(provider);
    }

    fn request_immediate_snapshot(&self, demand: UiProjectionDemand) -> Option<Arc<UiSnapshot>> {
        {
            *self.ui_demand.write() = demand;
        }
        if demand.window_minimized {
            return None;
        }
        let provider = self.immediate_provider.read().clone()?;
        let snap = provider(demand);
        self.current.store(Arc::clone(&snap));
        Some(snap)
    }
}
