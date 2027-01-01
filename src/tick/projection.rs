//! Engine projection and snapshot construction.
//! Builds immutable `EngineProjection` snapshots for the UI exchange.

use crate::config::TimezoneRule;
use crate::core::models::{
    BrokerOverview, EngineProjection, MoveDirection, PairComparison, PriceMode,
};
use crate::core::ports::UiProjectionDemand;
use crate::core::types::{
    BrokerId, ConnectionState, FreshnessState, HeartbeatState, MonoNs, UtcMs,
};
use crate::tick::engine::TickEngine;
use std::collections::HashMap;

impl TickEngine {
    #[must_use]
    pub fn make_projection(&self, current_utc_now: UtcMs) -> EngineProjection {
        self.make_projection_at(current_utc_now, self.current_watermark)
    }

    #[must_use]
    pub fn make_projection_at(&self, current_utc_now: UtcMs, now_mono: MonoNs) -> EngineProjection {
        self.make_projection_at_with_analytics(current_utc_now, now_mono, true)
    }

    #[must_use]
    pub fn make_projection_at_with_analytics(
        &self,
        current_utc_now: UtcMs,
        now_mono: MonoNs,
        include_analytics: bool,
    ) -> EngineProjection {
        self.build_projection(
            current_utc_now,
            now_mono,
            include_analytics,
            UiProjectionDemand::all(),
        )
    }

    /// Lightweight UI-driven projection that materializes only the views currently displayed
    /// in the dashboard, minimizing lock hold duration on the hot tick-ingestion path.
    #[must_use]
    pub fn make_ui_projection(
        &self,
        current_utc_now: UtcMs,
        now_mono: MonoNs,
        demand: UiProjectionDemand,
    ) -> EngineProjection {
        self.build_projection(current_utc_now, now_mono, false, demand)
    }

    fn build_projection(
        &self,
        current_utc_now: UtcMs,
        now_mono: MonoNs,
        include_analytics: bool,
        demand: UiProjectionDemand,
    ) -> EngineProjection {
        let mut broker_overviews = Vec::with_capacity(self.config.brokers.len());

        for b in &self.config.brokers {
            let st = self.spread_trackers.get(&b.id);
            let latest_q = self
                .fast_quotes
                .get(&b.id)
                .or_else(|| self.latest_quotes.get(&b.id))
                .copied();
            let mut health = self.health_states.get(&b.id).copied().unwrap_or_default();
            if health.connection == ConnectionState::Connected {
                health.data_freshness = match health.last_live_tick_rx_mono {
                    Some(last)
                        if now_mono.0.saturating_sub(last.0)
                            <= self.config.health.stale_after_ms.saturating_mul(1_000_000) =>
                    {
                        FreshnessState::Live
                    }
                    Some(_) => FreshnessState::Stale,
                    None => FreshnessState::Unknown,
                };
                health.heartbeat = match health.last_heartbeat_rx_mono {
                    Some(last)
                        if now_mono.0.saturating_sub(last.0)
                            <= self
                                .config
                                .health
                                .heartbeat_timeout_ms
                                .saturating_mul(1_000_000) =>
                    {
                        HeartbeatState::Ok
                    }
                    Some(_) => HeartbeatState::Timeout,
                    None => HeartbeatState::Unknown,
                };
            }
            let ch = self.channels.get(&b.id);
            let active_utc_offset_sec = ch.map_or(b.utc_offset_sec, |c| c.active_utc_offset_sec);
            let is_auto_offset = ch.map_or(
                b.timezone_rule == TimezoneRule::NyClose || b.auto_utc_offset,
                |c| c.timezone_rule == TimezoneRule::NyClose || c.auto_utc_offset,
            );

            broker_overviews.push(BrokerOverview {
                broker_id: b.id,
                name: b.name.clone(),
                symbol: b.symbol.clone(),
                latest_quote: latest_q,
                min_spread: st.and_then(super::super::metrics::spread::SpreadTracker::min_spread),
                max_spread: st.and_then(super::super::metrics::spread::SpreadTracker::max_spread),
                health,
                tick_rate_1s: st.map_or(0.0, |s| s.tick_rate_1s_at(now_mono)),
                active_utc_offset_sec,
                is_auto_offset,
            });
        }

        let (a, b) = self.active_pair;
        let fresh_quote = |broker_id: BrokerId| {
            self.latest_quotes.get(&broker_id).filter(|q| {
                self.channels
                    .get(&broker_id)
                    .is_some_and(|ch| ch.is_connected)
                    && q.is_valid
                    && !q.is_warmup
                    && q.mid.is_finite()
                    && now_mono.0.saturating_sub(q.rx_mono_ns.0)
                        <= self.config.health.stale_after_ms.saturating_mul(1_000_000)
            })
        };
        let q_a = fresh_quote(a);
        let q_b = fresh_quote(b);
        let synchronized_pair = q_a.zip(q_b).filter(|(qa, qb)| {
            qa.rx_mono_ns.0.abs_diff(qb.rx_mono_ns.0)
                <= self
                    .config
                    .matcher
                    .max_quote_skew_ms
                    .saturating_mul(1_000_000)
        });

        let active_pair_comparison = Some(PairComparison {
            broker_a: a,
            broker_b: b,
            as_of_mono_ns: now_mono,
            bid_diff: if let Some((qa, qb)) = synchronized_pair {
                Some(qa.bid - qb.bid)
            } else {
                None
            },
            ask_diff: if let Some((qa, qb)) = synchronized_pair {
                Some(qa.ask - qb.ask)
            } else {
                None
            },
            mid_diff: if let Some((qa, qb)) = synchronized_pair {
                Some(qa.mid - qb.mid)
            } else {
                None
            },
            spread_diff: if let Some((qa, qb)) = synchronized_pair {
                Some(qa.spread - qb.spread)
            } else {
                None
            },
            // The dashboard still publishes current differences to snapshot consumers.
            // Only full projections need a copy of the historical series.
            recent_diff_series: if include_analytics {
                self.pair_tracker.series()
            } else {
                Vec::new()
            },
            latest_match: self
                .latest_pair_match
                .as_ref()
                .filter(|m| {
                    q_a.is_some()
                        && q_b.is_some()
                        && now_mono.0.saturating_sub(m.t_follower.0) <= 5_000_000_000
                })
                .copied(),
            ema_lead_lag_ms: self.matcher.current_ema_ms,
        });

        let mut candle_views = HashMap::new();
        let mut mid_candle_views = HashMap::new();
        if demand.all_views || demand.candle_request.is_some() {
            let mut stack_broker_ids = [0 as BrokerId; 16];
            let mut heap_broker_ids = Vec::new();
            let broker_ids: &[BrokerId] = if self.config.brokers.len() <= stack_broker_ids.len() {
                for (i, b) in self.config.brokers.iter().enumerate() {
                    stack_broker_ids[i] = b.id;
                }
                &stack_broker_ids[..self.config.brokers.len()]
            } else {
                heap_broker_ids.extend(self.config.brokers.iter().map(|b| b.id));
                &heap_broker_ids
            };

            if demand.all_views {
                candle_views.reserve(self.config.history.retentions.len());
                mid_candle_views.reserve(self.config.history.retentions.len());
                for retention in &self.config.history.retentions {
                    let period = retention.period_ms;
                    let cv = self.candle_book.get_candle_view(
                        period,
                        broker_ids,
                        retention.slots,
                        current_utc_now,
                    );
                    candle_views.insert(period, cv);
                    let mid_cv = self.mid_candle_book.get_candle_view(
                        period,
                        broker_ids,
                        retention.slots,
                        current_utc_now,
                    );
                    mid_candle_views.insert(period, mid_cv);
                }
            } else if let Some((requested_period, mode)) = demand.candle_request {
                let slots = self
                    .config
                    .history
                    .retentions
                    .iter()
                    .find(|r| r.period_ms == requested_period)
                    .map_or(120, |r| r.slots);
                match mode {
                    PriceMode::Bid | PriceMode::Ask => {
                        let cv = self.candle_book.get_candle_view(
                            requested_period,
                            broker_ids,
                            slots,
                            current_utc_now,
                        );
                        candle_views.insert(requested_period, cv);
                    }
                    PriceMode::Mid => {
                        let mid_cv = self.mid_candle_book.get_candle_view(
                            requested_period,
                            broker_ids,
                            slots,
                            current_utc_now,
                        );
                        mid_candle_views.insert(requested_period, mid_cv);
                    }
                }
            }
        }

        // 1. Observed Broker Consensus & Dispersion
        let mut stack_stale = [0 as BrokerId; 16];
        let mut stale_len = 0usize;
        let mut heap_stale = Vec::new();
        let stale_after_ns = self.config.health.stale_after_ms.saturating_mul(1_000_000);
        for b in &self.config.brokers {
            let is_stale = !self.channels.get(&b.id).is_some_and(|ch| ch.is_connected)
                || !self.latest_quotes.get(&b.id).is_some_and(|q| {
                    q.is_valid
                        && !q.is_warmup
                        && q.mid.is_finite()
                        && now_mono.0.saturating_sub(q.rx_mono_ns.0) <= stale_after_ns
                });
            if is_stale {
                if stale_len < stack_stale.len() && heap_stale.is_empty() {
                    stack_stale[stale_len] = b.id;
                    stale_len += 1;
                } else {
                    if heap_stale.is_empty() {
                        heap_stale.extend_from_slice(&stack_stale[..stale_len]);
                    }
                    heap_stale.push(b.id);
                }
            }
        }
        let stale_brokers: &[BrokerId] = if heap_stale.is_empty() {
            &stack_stale[..stale_len]
        } else {
            &heap_stale
        };
        let mut consensus = self.consensus_calc.compute(
            self.latest_quotes
                .values()
                .filter(|q| !stale_brokers.contains(&q.tick_id.broker_id)),
            now_mono,
        );
        consensus.total_count = self.config.brokers.len();

        let (current_breadth, active_clusters) = if include_analytics {
            let current_breadth = Some(self.burst_detector.compute_breadth_with_stale_brokers(
                self.config.brokers.len(),
                stale_brokers,
                now_mono,
            ));
            let mut active_clusters = Vec::new();
            if let Some(c_up) = self.burst_detector.detect_cluster_at(
                MoveDirection::Up,
                self.config.brokers.len(),
                consensus.fresh_count,
                now_mono,
                stale_brokers,
            ) {
                active_clusters.push(c_up);
            }
            if let Some(c_down) = self.burst_detector.detect_cluster_at(
                MoveDirection::Down,
                self.config.brokers.len(),
                consensus.fresh_count,
                now_mono,
                stale_brokers,
            ) {
                active_clusters.push(c_down);
            }

            (current_breadth, active_clusters)
        } else {
            (None, Vec::new())
        };

        let (fingerprints, hypotheses) = if include_analytics {
            let mut fingerprints = HashMap::with_capacity(self.fingerprint_trackers.len());
            for (&bid, ft) in &self.fingerprint_trackers {
                fingerprints.insert(bid, ft.compile());
            }

            let mut hypotheses = Vec::new();
            for (&bid, fp) in &fingerprints {
                let repricing = self.repricing_persistence.get(&bid);
                let persistence = self.quote_persistence.get(&bid);
                let broker_hypotheses = self.hypothesis_engine.evaluate(fp, repricing, persistence);
                hypotheses.extend(broker_hypotheses);
            }
            (fingerprints, hypotheses)
        } else {
            (HashMap::new(), Vec::new())
        };

        // Detailed latency data is aggregated asynchronously only in -d mode.
        let latency_summary = crate::metrics::StageLatencySummary::default();

        // 5. Realtime Quote History
        let realtime_quote_points = if demand.all_views || demand.needs_quote_path {
            let mut pts = Vec::with_capacity(self.realtime_quote_history.len());
            pts.extend(self.realtime_quote_history.iter().cloned());
            pts
        } else {
            Vec::new()
        };

        // 6. Tick Candles
        let mut tick_candles = HashMap::new();
        if demand.all_views {
            tick_candles.reserve(self.tick_candle_trackers.len());
            for (&bid, tracker) in &self.tick_candle_trackers {
                let (front, back) = tracker.candles.as_slices();
                let mut bars = Vec::with_capacity(front.len() + back.len());
                bars.extend_from_slice(front);
                bars.extend_from_slice(back);
                tick_candles.insert(bid, bars);
            }
        } else if let Some(target_bid) = demand.tick_candle_broker {
            if let Some(tracker) = self.tick_candle_trackers.get(&target_bid) {
                let (front, back) = tracker.candles.as_slices();
                let mut bars = Vec::with_capacity(front.len() + back.len());
                bars.extend_from_slice(front);
                bars.extend_from_slice(back);
                tick_candles.insert(target_bid, bars);
            }
        }

        // Runtime 60Hz snapshots only render the latest 10 diagnostics in the Debug overlay;
        // cloning all 2,048 entries on every frame wastes thousands of String allocations per second.
        let global_diagnostics = if include_analytics {
            self.diagnostics.iter().cloned().collect()
        } else {
            let skip = self.diagnostics.len().saturating_sub(32);
            self.diagnostics.iter().skip(skip).cloned().collect()
        };

        EngineProjection {
            revision: self.projection_revision,
            watermark_ns: self.current_watermark,
            broker_overviews,
            active_pair: self.active_pair,
            active_pair_comparison,
            candle_views,
            mid_candle_views,
            global_diagnostics,
            consensus: Some(consensus),
            active_clusters,
            current_breadth,
            fingerprints,
            hypotheses,
            latency_summary,
            realtime_quote_points,
            tick_candles,
        }
    }
}
