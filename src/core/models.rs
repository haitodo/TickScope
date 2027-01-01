//! Analysis, projection, and UI data models.

use super::types::{
    AnalysisSegmentId, BrokerId, Diagnostic, HealthState, MonoNs, Quote, RunId, Sequence, UtcMs,
};
use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;
use std::fmt;

const INLINE_BROKER_MIDS: usize = 8;

/// Compact inline map of `(BrokerId, f64)` sorted by `BrokerId`.
///
/// Stores up to 8 brokers inline on the stack with zero heap allocations,
/// spilling cleanly to a heap `Vec` only when more than 8 brokers are present.
#[derive(Debug, Clone)]
pub struct BrokerMids {
    inline: [(BrokerId, f64); INLINE_BROKER_MIDS],
    len: u8,
    spill: Option<Vec<(BrokerId, f64)>>,
}

impl Default for BrokerMids {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl BrokerMids {
    #[inline]
    #[must_use]
    pub const fn new() -> Self {
        Self {
            inline: [(0, 0.0); INLINE_BROKER_MIDS],
            len: 0,
            spill: None,
        }
    }

    #[inline]
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        if capacity <= INLINE_BROKER_MIDS {
            Self::new()
        } else {
            Self {
                inline: [(0, 0.0); INLINE_BROKER_MIDS],
                len: 0,
                spill: Some(Vec::with_capacity(capacity)),
            }
        }
    }

    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[(BrokerId, f64)] {
        if let Some(vec) = &self.spill {
            vec.as_slice()
        } else {
            &self.inline[..self.len as usize]
        }
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    #[must_use]
    pub fn get(&self, broker_id: &BrokerId) -> Option<&f64> {
        let target = *broker_id;
        let slice = self.as_slice();
        if slice.len() <= INLINE_BROKER_MIDS {
            for (id, val) in slice {
                if *id == target {
                    return Some(val);
                }
            }
            None
        } else {
            slice
                .binary_search_by_key(&target, |&(id, _)| id)
                .ok()
                .map(|idx| &slice[idx].1)
        }
    }

    #[inline]
    #[must_use]
    pub fn contains_key(&self, broker_id: &BrokerId) -> bool {
        self.get(broker_id).is_some()
    }

    pub fn insert(&mut self, broker_id: BrokerId, mid: f64) -> Option<f64> {
        if let Some(vec) = &mut self.spill {
            match vec.binary_search_by_key(&broker_id, |&(id, _)| id) {
                Ok(idx) => {
                    let prev = std::mem::replace(&mut vec[idx].1, mid);
                    return Some(prev);
                }
                Err(idx) => {
                    vec.insert(idx, (broker_id, mid));
                    return None;
                }
            }
        }

        let len = self.len as usize;
        let mut insert_pos = len;
        for (i, entry) in self.inline.iter_mut().enumerate().take(len) {
            let existing_id = entry.0;
            if existing_id == broker_id {
                let prev = std::mem::replace(&mut entry.1, mid);
                return Some(prev);
            }
            if existing_id > broker_id {
                insert_pos = i;
                break;
            }
        }

        if len < INLINE_BROKER_MIDS {
            self.inline.copy_within(insert_pos..len, insert_pos + 1);
            self.inline[insert_pos] = (broker_id, mid);
            self.len += 1;
        } else {
            let mut vec = Vec::with_capacity(INLINE_BROKER_MIDS * 2);
            vec.extend_from_slice(&self.inline[..insert_pos]);
            vec.push((broker_id, mid));
            vec.extend_from_slice(&self.inline[insert_pos..len]);
            self.spill = Some(vec);
        }
        None
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (&BrokerId, &f64)> {
        self.as_slice().iter().map(|(k, v)| (k, v))
    }

    #[inline]
    pub fn values(&self) -> impl Iterator<Item = &f64> {
        self.as_slice().iter().map(|(_, v)| v)
    }
}

impl PartialEq for BrokerMids {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<const N: usize> From<[(BrokerId, f64); N]> for BrokerMids {
    fn from(arr: [(BrokerId, f64); N]) -> Self {
        let mut mids = Self::with_capacity(N);
        for (id, val) in arr {
            mids.insert(id, val);
        }
        mids
    }
}

impl From<HashMap<BrokerId, f64>> for BrokerMids {
    fn from(map: HashMap<BrokerId, f64>) -> Self {
        let mut mids = Self::with_capacity(map.len());
        for (id, val) in map {
            mids.insert(id, val);
        }
        mids
    }
}

impl FromIterator<(BrokerId, f64)> for BrokerMids {
    fn from_iter<T: IntoIterator<Item = (BrokerId, f64)>>(iter: T) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut mids = Self::with_capacity(lower);
        for (id, val) in iter {
            mids.insert(id, val);
        }
        mids
    }
}

impl<'a> IntoIterator for &'a BrokerMids {
    type Item = (&'a BrokerId, &'a f64);
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, (BrokerId, f64)>,
        fn(&'a (BrokerId, f64)) -> (&'a BrokerId, &'a f64),
    >;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter().map(|(k, v)| (k, v))
    }
}

impl Serialize for BrokerMids {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let slice = self.as_slice();
        let mut map = serializer.serialize_map(Some(slice.len()))?;
        for (k, v) in slice {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for BrokerMids {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BrokerMidsVisitor;

        impl<'de> Visitor<'de> for BrokerMidsVisitor {
            type Value = BrokerMids;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a map of BrokerId to mid price")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut access: M) -> Result<Self::Value, M::Error> {
                let mut mids = BrokerMids::with_capacity(access.size_hint().unwrap_or(0));
                while let Some((k, v)) = access.next_entry()? {
                    mids.insert(k, v);
                }
                Ok(mids)
            }
        }

        deserializer.deserialize_map(BrokerMidsVisitor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PriceMode {
    Bid,
    Ask,
    Mid,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ohlc {
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub open_key: (UtcMs, Sequence),
    pub close_key: (UtcMs, Sequence),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotState {
    Empty,
    Active,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlotCoverage {
    Full,
    Partial,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CandleSlot {
    pub broker_id: BrokerId,
    pub segment_id: AnalysisSegmentId,
    pub period_ms: i64,
    pub start_utc_ms: UtcMs,
    pub state: SlotState,
    pub ohlc: Option<Ohlc>,
    pub tick_count: u64,
    pub revision: u64,
    pub coverage: SlotCoverage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandleView {
    pub period_ms: i64,
    pub slot_starts: Vec<UtcMs>,
    pub slots_by_broker: HashMap<BrokerId, Vec<CandleSlot>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveDirection {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveQuality {
    BidOnly,
    AskOnly,
    BothSides,
    SpreadDriven,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MoveEvent {
    pub segment_id: AnalysisSegmentId,
    pub broker_id: BrokerId,
    pub trigger_sequence: Sequence,
    pub rx_mono_ns: MonoNs,
    pub direction: MoveDirection,
    pub anchor_mid: f64,
    pub current_mid: f64,
    pub mid_delta_points: f64,
    pub bid_delta: f64,
    pub ask_delta: f64,
    pub mid_delta: f64,
    pub spread_delta: f64,
    pub quality: MoveQuality,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LeadLagMatch {
    pub match_id: u64,
    pub leader: BrokerId,
    pub follower: BrokerId,
    pub leader_event: MoveEvent,
    pub follower_event: MoveEvent,
    pub t_leader: MonoNs,
    pub t_follower: MonoNs,
    pub signed_delta_ns: i64, // t_B - t_A: positive means A leads, negative means B leads
    pub abs_delta_ns: u64,
    pub raw_delta_ms: f64,
    pub ema_delta_ms: Option<f64>,
    pub segment_id: AnalysisSegmentId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BrokerOverview {
    pub broker_id: BrokerId,
    pub name: String,
    pub symbol: String,
    pub latest_quote: Option<Quote>,
    pub min_spread: Option<f64>,
    pub max_spread: Option<f64>,
    pub health: HealthState,
    pub tick_rate_1s: f64,
    pub active_utc_offset_sec: i32,
    pub is_auto_offset: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DiffPoint {
    pub mono_ns: MonoNs,
    pub bid_diff: f64,
    pub ask_diff: f64,
    pub mid_diff: f64,
    pub spread_diff: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PairComparison {
    pub broker_a: BrokerId,
    pub broker_b: BrokerId,
    pub as_of_mono_ns: MonoNs,
    pub bid_diff: Option<f64>, // A - B
    pub ask_diff: Option<f64>,
    pub mid_diff: Option<f64>,
    pub spread_diff: Option<f64>,
    pub recent_diff_series: Vec<DiffPoint>,
    pub latest_match: Option<LeadLagMatch>,
    pub ema_lead_lag_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RealtimeQuotePoint {
    pub mono_ns: MonoNs,
    pub broker_mids: BrokerMids,
    pub consensus_mid: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TickCandleBar {
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub time_sec: i64,
    pub is_minute_changed: bool,
    pub is_confirmed: bool,
}

impl TickCandleBar {
    #[inline]
    #[must_use]
    pub fn is_bull(&self) -> bool {
        self.close > self.open
    }

    #[inline]
    #[must_use]
    pub fn is_bear(&self) -> bool {
        self.close < self.open
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineProjection {
    pub revision: u64,
    pub watermark_ns: MonoNs,
    pub broker_overviews: Vec<BrokerOverview>,
    pub active_pair: (BrokerId, BrokerId),
    pub active_pair_comparison: Option<PairComparison>,
    /// Bid OHLC views indexed by timeframe.
    pub candle_views: HashMap<i64, CandleView>,
    /// Mid OHLC views built independently from each quote's Bid and Ask.
    #[serde(default)]
    pub mid_candle_views: HashMap<i64, CandleView>,
    pub global_diagnostics: Vec<Diagnostic>,
    pub consensus: Option<crate::metrics::ObservedBrokerConsensus>,
    pub active_clusters: Vec<crate::metrics::EventCluster>,
    pub current_breadth: Option<crate::metrics::MoveBreadth>,
    pub fingerprints: HashMap<BrokerId, crate::metrics::BrokerFingerprint>,
    pub hypotheses: Vec<crate::metrics::Hypothesis>,
    pub latency_summary: crate::metrics::StageLatencySummary,
    pub realtime_quote_points: Vec<RealtimeQuotePoint>,
    #[serde(default)]
    pub tick_candles: HashMap<BrokerId, Vec<TickCandleBar>>,
}

impl Default for EngineProjection {
    fn default() -> Self {
        Self {
            revision: 0,
            watermark_ns: MonoNs::ZERO,
            broker_overviews: Vec::new(),
            active_pair: (1, 2),
            active_pair_comparison: None,
            candle_views: HashMap::new(),
            mid_candle_views: HashMap::new(),
            global_diagnostics: Vec::new(),
            consensus: None,
            active_clusters: Vec::new(),
            current_breadth: None,
            fingerprints: HashMap::new(),
            hypotheses: Vec::new(),
            latency_summary: crate::metrics::StageLatencySummary::default(),
            realtime_quote_points: Vec::new(),
            tick_candles: HashMap::new(),
        }
    }
}

pub const SCHEMA_REVISION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiSnapshot {
    pub schema_revision: u32,
    pub snapshot_revision: u64,
    pub projection_revision: u64,
    pub run_id: RunId,
    pub built_mono_ns: MonoNs,
    pub processed_watermark_ns: MonoNs,
    pub display_now_utc: UtcMs,
    pub active_pair: (BrokerId, BrokerId),
    pub broker_overviews: Vec<BrokerOverview>,
    pub active_pair_comparison: Option<PairComparison>,
    pub active_candles: Option<CandleView>,
    /// Bid OHLC views indexed by timeframe.
    pub candle_views: HashMap<i64, CandleView>,
    /// Mid OHLC views built independently from each quote's Bid and Ask.
    #[serde(default)]
    pub mid_candle_views: HashMap<i64, CandleView>,
    pub diagnostics: Vec<Diagnostic>,
    pub consensus: Option<crate::metrics::ObservedBrokerConsensus>,
    pub active_clusters: Vec<crate::metrics::EventCluster>,
    pub current_breadth: Option<crate::metrics::MoveBreadth>,
    pub fingerprints: HashMap<BrokerId, crate::metrics::BrokerFingerprint>,
    pub hypotheses: Vec<crate::metrics::Hypothesis>,
    pub latency_summary: crate::metrics::StageLatencySummary,
    pub realtime_quote_points: Vec<RealtimeQuotePoint>,
    #[serde(default)]
    pub tick_candles: HashMap<BrokerId, Vec<TickCandleBar>>,
}

impl Default for UiSnapshot {
    fn default() -> Self {
        Self {
            schema_revision: SCHEMA_REVISION,
            snapshot_revision: 0,
            projection_revision: 0,
            run_id: RunId([0u8; 16]),
            built_mono_ns: MonoNs::ZERO,
            processed_watermark_ns: MonoNs::ZERO,
            display_now_utc: UtcMs::ZERO,
            active_pair: (1, 2),
            broker_overviews: Vec::new(),
            active_pair_comparison: None,
            active_candles: None,
            candle_views: HashMap::new(),
            mid_candle_views: HashMap::new(),
            diagnostics: Vec::new(),
            consensus: None,
            active_clusters: Vec::new(),
            current_breadth: None,
            fingerprints: HashMap::new(),
            hypotheses: Vec::new(),
            latency_summary: crate::metrics::StageLatencySummary::default(),
            realtime_quote_points: Vec::new(),
            tick_candles: HashMap::new(),
        }
    }
}

/// Trade data overlay for historical replay visualization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayTrade {
    pub ticket: i32,
    #[serde(default)]
    pub symbol: String,
    #[serde(rename = "type", default)]
    pub side: String,
    #[serde(default)]
    pub volume: f64,
    #[serde(default)]
    pub open_price: f64,
    #[serde(default)]
    pub open_time_msc: i64,
    #[serde(default)]
    pub close_price: Option<f64>,
    #[serde(default)]
    pub close_time_msc: Option<i64>,
    #[serde(default)]
    pub sl: Option<f64>,
    #[serde(default)]
    pub tp: Option<f64>,
    #[serde(default)]
    pub current_price: Option<f64>,
    #[serde(default)]
    pub profit: f64,
    #[serde(default)]
    pub close_reason: Option<String>,
    #[serde(default)]
    pub open_utc_ms: i64,
    #[serde(default)]
    pub close_utc_ms: Option<i64>,
}

/// Shared repository of active open positions and completed historical trades.
#[derive(Debug, Clone, Default)]
pub struct ReplayTradeStore {
    pub open_positions: Vec<ReplayTrade>,
    pub history: Vec<ReplayTrade>,
    pub time_stop_seconds: u32,
}
