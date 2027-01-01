//! Abstract ports and sinks for inter-module communication.

use super::models::{PriceMode, UiSnapshot};
use super::types::{BrokerId, ClockReading, Diagnostic, HealthState, LogRecord, MonoNs};
use crate::protocol::IngressItem;
use std::sync::Arc;

pub trait ClockPort: Send + Sync {
    fn sample(&self) -> ClockReading;

    /// Fast monotonic-only reading for hot paths that do not need wall-clock Unix time.
    fn mono_ns(&self) -> MonoNs {
        self.sample().mono_ns
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitResult<T> {
    Accepted,
    Full(T),
    Closed(T),
}

pub trait RawIngressSink: Send + Sync {
    fn try_submit(&self, item: IngressItem) -> SubmitResult<IngressItem>;

    /// Submit an item with a timeout when the queue is full, avoiding busy polling.
    fn submit_timeout(
        &self,
        item: IngressItem,
        timeout: std::time::Duration,
    ) -> SubmitResult<IngressItem> {
        let _ = timeout;
        self.try_submit(item)
    }
}

pub trait HealthSink: Send + Sync {
    fn update_health(&self, broker_id: BrokerId, health: HealthState);
    fn report_diagnostic(&self, diagnostic: Diagnostic);
}

pub trait TransportControl: Send + Sync {
    fn close_connection(&self, broker_id: BrokerId, generation: u64, reason: &str);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppendResult<T> {
    Accepted,
    Full(T),
    Fault(T, String),
}

pub trait LogSinkPort: Send + Sync {
    fn try_append(&self, record: Arc<LogRecord>) -> AppendResult<Arc<LogRecord>>;

    /// Append a record at the durable boundary used by the reliable transport.
    ///
    /// Implementations that only provide an in-memory sink may retain the
    /// default behaviour. The production logger overrides this to wait until
    /// the record is flushed and synced before reporting success.
    /// # Errors
    ///
    /// Returns the sink reason string when the queue is full or the sink reports a fault; durable
    /// implementations return the underlying storage error instead.
    fn append_durable(&self, record: Arc<LogRecord>) -> Result<(), String> {
        match self.try_append(record) {
            AppendResult::Accepted => Ok(()),
            AppendResult::Full(_) => Err("Log queue is full".to_string()),
            AppendResult::Fault(_, reason) => Err(reason),
        }
    }

    /// Flush every record accepted so far.
    ///
    /// # Errors
    ///
    /// Returns a human-readable reason when the sink cannot flush its pending data.
    fn flush(&self) -> Result<(), String>;
}

/// Active UI view demand reported to the snapshot publisher so background snapshots
/// only materialize currently visible series and pause when the window is minimized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiProjectionDemand {
    /// When `true` (initial state before the UI binds), materialize every view.
    pub all_views: bool,
    /// `Some((timeframe_ms, price_mode))` when the upper candlestick chart is active.
    pub candle_request: Option<(i64, PriceMode)>,
    /// Whether either upper or lower pane is displaying the Realtime Quote Path.
    pub needs_quote_path: bool,
    /// `Some(broker_id)` when the lower pane is displaying Tick Candle for `broker_id`.
    pub tick_candle_broker: Option<BrokerId>,
    /// `true` while the native window is minimized / iconic.
    pub window_minimized: bool,
}

impl UiProjectionDemand {
    #[must_use]
    pub const fn all() -> Self {
        Self {
            all_views: true,
            candle_request: None,
            needs_quote_path: true,
            tick_candle_broker: None,
            window_minimized: false,
        }
    }
}

impl Default for UiProjectionDemand {
    fn default() -> Self {
        Self::all()
    }
}

pub trait SnapshotExchangePort: Send + Sync {
    fn publish(&self, snapshot: Arc<UiSnapshot>);
    fn load_latest(&self) -> Arc<UiSnapshot>;
    fn register_repaint_signal(&self, _signal: Arc<dyn Fn() + Send + Sync>) {}
    fn update_ui_demand(&self, _demand: UiProjectionDemand) {}
    fn ui_demand(&self) -> UiProjectionDemand {
        UiProjectionDemand::all()
    }
    fn register_demand_wake_signal(&self, _signal: Arc<dyn Fn() + Send + Sync>) {}
    fn register_immediate_snapshot_provider(
        &self,
        _provider: Arc<dyn Fn(UiProjectionDemand) -> Arc<UiSnapshot> + Send + Sync>,
    ) {
    }
    fn request_immediate_snapshot(&self, demand: UiProjectionDemand) -> Option<Arc<UiSnapshot>> {
        self.update_ui_demand(demand);
        None
    }
}
