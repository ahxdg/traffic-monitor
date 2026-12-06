use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TrafficScope {
    PhysicalInterface,
    VirtualInterface,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterfaceCounters {
    pub interface_id: String,
    pub name: String,
    pub scope: TrafficScope,
    pub is_up: bool,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InterfaceSample {
    #[serde(flatten)]
    pub counters: InterfaceCounters,
    pub rx_bytes_per_sec: Option<f64>,
    pub tx_bytes_per_sec: Option<f64>,
    pub rx_counter_rollback: bool,
    pub tx_counter_rollback: bool,
    pub counter_rollback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficSnapshot {
    pub observed_at_unix_ms: u64,
    pub interfaces: Vec<InterfaceSample>,
    pub total_rx_bytes_per_sec: Option<f64>,
    pub total_tx_bytes_per_sec: Option<f64>,
    pub counter_rollback: bool,
}

#[derive(Debug)]
struct PreviousSample {
    counters: InterfaceCounters,
    observed_at: Instant,
}

#[derive(Debug, Default)]
pub struct RateTracker {
    previous: HashMap<String, PreviousSample>,
}

impl RateTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(
        &mut self,
        snapshot: Vec<InterfaceCounters>,
        observed_at: Instant,
    ) -> TrafficSnapshot {
        let observed_at_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.update_with_timestamp(snapshot, observed_at, observed_at_unix_ms)
    }

    pub fn update_with_timestamp(
        &mut self,
        snapshot: Vec<InterfaceCounters>,
        observed_at: Instant,
        observed_at_unix_ms: u64,
    ) -> TrafficSnapshot {
        let interfaces: Vec<InterfaceSample> = snapshot
            .into_iter()
            .map(|counters| {
                let previous_sample = self.previous.get(&counters.interface_id);
                let rx_counter_rollback = previous_sample
                    .is_some_and(|sample| counters.rx_bytes < sample.counters.rx_bytes);
                let tx_counter_rollback = previous_sample
                    .is_some_and(|sample| counters.tx_bytes < sample.counters.tx_bytes);
                let counter_rollback = rx_counter_rollback || tx_counter_rollback;

                let (rx_bytes_per_sec, tx_bytes_per_sec) = match previous_sample {
                    Some(sample) if !counter_rollback => {
                        let elapsed = observed_at.duration_since(sample.observed_at).as_secs_f64();
                        if elapsed > 0.0 {
                            (
                                Some(
                                    (counters.rx_bytes - sample.counters.rx_bytes) as f64 / elapsed,
                                ),
                                Some(
                                    (counters.tx_bytes - sample.counters.tx_bytes) as f64 / elapsed,
                                ),
                            )
                        } else {
                            (None, None)
                        }
                    }
                    _ => (None, None),
                };

                self.previous.insert(
                    counters.interface_id.clone(),
                    PreviousSample {
                        counters: counters.clone(),
                        observed_at,
                    },
                );

                InterfaceSample {
                    counters,
                    rx_bytes_per_sec,
                    tx_bytes_per_sec,
                    rx_counter_rollback,
                    tx_counter_rollback,
                    counter_rollback,
                }
            })
            .collect();

        let total_rx_bytes_per_sec = interfaces
            .iter()
            .filter_map(|sample| sample.rx_bytes_per_sec)
            .reduce(|total, rate| total + rate);
        let total_tx_bytes_per_sec = interfaces
            .iter()
            .filter_map(|sample| sample.tx_bytes_per_sec)
            .reduce(|total, rate| total + rate);
        let counter_rollback = interfaces.iter().any(|sample| sample.counter_rollback);

        TrafficSnapshot {
            observed_at_unix_ms,
            interfaces,
            total_rx_bytes_per_sec,
            total_tx_bytes_per_sec,
            counter_rollback,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn counters(rx_bytes: u64, tx_bytes: u64) -> InterfaceCounters {
        InterfaceCounters {
            interface_id: "luid:1".to_owned(),
            name: "test".to_owned(),
            scope: TrafficScope::PhysicalInterface,
            is_up: true,
            rx_bytes,
            tx_bytes,
        }
    }

    #[test]
    fn calculates_rates_using_elapsed_time() {
        let mut tracker = RateTracker::new();
        let start = Instant::now();
        tracker.update(vec![counters(1_000, 2_000)], start);
        let samples = tracker.update_with_timestamp(
            vec![counters(1_100, 2_200)],
            start + Duration::from_secs(2),
            0,
        );

        assert_eq!(samples.observed_at_unix_ms, 0);
        assert_eq!(samples.interfaces[0].rx_bytes_per_sec, Some(50.0));
        assert_eq!(samples.interfaces[0].tx_bytes_per_sec, Some(100.0));
        assert!(!samples.interfaces[0].counter_rollback);
        assert_eq!(samples.total_rx_bytes_per_sec, Some(50.0));
        assert_eq!(samples.total_tx_bytes_per_sec, Some(100.0));
        assert!(!samples.counter_rollback);
    }

    #[test]
    fn suppresses_rates_and_flags_counter_rollback() {
        let mut tracker = RateTracker::new();
        let start = Instant::now();
        tracker.update(vec![counters(1_000, 2_000)], start);
        let samples = tracker.update_with_timestamp(
            vec![counters(900, 1_900)],
            start + Duration::from_secs(1),
            1_000,
        );

        assert_eq!(samples.observed_at_unix_ms, 1_000);
        assert_eq!(samples.interfaces[0].rx_bytes_per_sec, None);
        assert_eq!(samples.interfaces[0].tx_bytes_per_sec, None);
        assert!(samples.interfaces[0].rx_counter_rollback);
        assert!(samples.interfaces[0].tx_counter_rollback);
        assert!(samples.interfaces[0].counter_rollback);
        assert!(samples.counter_rollback);
    }
}
