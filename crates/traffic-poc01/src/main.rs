use anyhow::Result;
use serde::Serialize;
use std::{
    collections::HashMap,
    thread,
    time::{Duration, Instant},
};
use traffic_common::InterfaceCounters;

#[derive(Debug, Serialize)]
struct InterfaceSample {
    #[serde(flatten)]
    counters: InterfaceCounters,
    rx_bytes_per_sec: Option<f64>,
    tx_bytes_per_sec: Option<f64>,
    rx_counter_rollback: bool,
    tx_counter_rollback: bool,
    counter_rollback: bool,
}

#[derive(Debug)]
struct PreviousSample {
    counters: InterfaceCounters,
    observed_at: Instant,
}

fn enrich_snapshot(
    snapshot: Vec<InterfaceCounters>,
    previous: &mut HashMap<String, PreviousSample>,
    observed_at: Instant,
) -> Vec<InterfaceSample> {
    snapshot
        .into_iter()
        .map(|counters| {
            let previous_sample = previous.get(&counters.interface_id);
            let rx_counter_rollback =
                previous_sample.is_some_and(|sample| counters.rx_bytes < sample.counters.rx_bytes);
            let tx_counter_rollback =
                previous_sample.is_some_and(|sample| counters.tx_bytes < sample.counters.tx_bytes);
            let counter_rollback = rx_counter_rollback || tx_counter_rollback;

            let (rx_bytes_per_sec, tx_bytes_per_sec) = match previous_sample {
                Some(sample) if !counter_rollback => {
                    let elapsed = observed_at.duration_since(sample.observed_at).as_secs_f64();
                    if elapsed > 0.0 {
                        (
                            Some((counters.rx_bytes - sample.counters.rx_bytes) as f64 / elapsed),
                            Some((counters.tx_bytes - sample.counters.tx_bytes) as f64 / elapsed),
                        )
                    } else {
                        (None, None)
                    }
                }
                _ => (None, None),
            };

            previous.insert(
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
        .collect()
}

fn main() -> Result<()> {
    let interval = std::env::args()
        .skip(1)
        .find_map(|arg| {
            arg.strip_prefix("--interval-ms=")
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(1_000_u64);

    println!("traffic PoC-01: Windows interface counters (Ctrl+C to stop)");
    let mut previous = HashMap::new();
    loop {
        let snapshot = traffic_windows::snapshot()?;
        let enriched = enrich_snapshot(snapshot, &mut previous, Instant::now());
        let json = serde_json::to_string_pretty(&enriched)?;
        println!("{json}");
        thread::sleep(Duration::from_millis(interval));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use traffic_common::TrafficScope;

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
        let mut previous = HashMap::new();
        let start = Instant::now();
        enrich_snapshot(vec![counters(1_000, 2_000)], &mut previous, start);

        let samples = enrich_snapshot(
            vec![counters(1_100, 2_200)],
            &mut previous,
            start + Duration::from_secs(2),
        );

        assert_eq!(samples[0].rx_bytes_per_sec, Some(50.0));
        assert_eq!(samples[0].tx_bytes_per_sec, Some(100.0));
        assert!(!samples[0].counter_rollback);
    }

    #[test]
    fn suppresses_rates_and_flags_counter_rollback() {
        let mut previous = HashMap::new();
        let start = Instant::now();
        enrich_snapshot(vec![counters(1_000, 2_000)], &mut previous, start);

        let samples = enrich_snapshot(
            vec![counters(900, 1_900)],
            &mut previous,
            start + Duration::from_secs(1),
        );

        assert_eq!(samples[0].rx_bytes_per_sec, None);
        assert_eq!(samples[0].tx_bytes_per_sec, None);
        assert!(samples[0].rx_counter_rollback);
        assert!(samples[0].tx_counter_rollback);
        assert!(samples[0].counter_rollback);
    }
}
