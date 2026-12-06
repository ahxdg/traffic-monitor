use anyhow::Result;
use serde::Serialize;
use traffic_common::TrafficSnapshot;

#[derive(Debug, Serialize, PartialEq)]
struct HistorySummary {
    snapshot_count: usize,
    first_observed_at_unix_ms: Option<u64>,
    last_observed_at_unix_ms: Option<u64>,
    max_total_rx_bytes_per_sec: Option<f64>,
    max_total_tx_bytes_per_sec: Option<f64>,
    rollback_snapshot_count: usize,
}

fn parse_summary(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--summary")
}

fn parse_input(args: impl Iterator<Item = String>) -> Option<String> {
    args.filter_map(|arg| arg.strip_prefix("--input=").map(str::to_owned))
        .find(|path| !path.is_empty())
}

fn parse_limit(args: impl Iterator<Item = String>) -> Option<usize> {
    args.filter_map(|arg| {
        arg.strip_prefix("--limit=")
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
    })
    .next()
}

fn parse_timestamp(args: impl Iterator<Item = String>, prefix: &str) -> Option<u64> {
    args.filter_map(|arg| {
        arg.strip_prefix(prefix)
            .and_then(|value| value.parse::<u64>().ok())
    })
    .next()
}

fn summarize(snapshots: &[TrafficSnapshot]) -> HistorySummary {
    HistorySummary {
        snapshot_count: snapshots.len(),
        first_observed_at_unix_ms: snapshots
            .first()
            .map(|snapshot| snapshot.observed_at_unix_ms),
        last_observed_at_unix_ms: snapshots
            .last()
            .map(|snapshot| snapshot.observed_at_unix_ms),
        max_total_rx_bytes_per_sec: snapshots
            .iter()
            .filter_map(|snapshot| snapshot.total_rx_bytes_per_sec)
            .reduce(f64::max),
        max_total_tx_bytes_per_sec: snapshots
            .iter()
            .filter_map(|snapshot| snapshot.total_tx_bytes_per_sec)
            .reduce(f64::max),
        rollback_snapshot_count: snapshots
            .iter()
            .filter(|snapshot| snapshot.counter_rollback)
            .count(),
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let input = parse_input(args.iter().cloned())
        .ok_or_else(|| anyhow::anyhow!("missing required --input=PATH argument"))?;
    let limit = parse_limit(args.iter().cloned());
    let from_unix_ms = parse_timestamp(args.iter().cloned(), "--from-unix-ms=");
    let to_unix_ms = parse_timestamp(args.iter().cloned(), "--to-unix-ms=");
    if let (Some(from), Some(to)) = (from_unix_ms, to_unix_ms) {
        if from > to {
            return Err(anyhow::anyhow!(
                "--from-unix-ms must not be greater than --to-unix-ms"
            ));
        }
    }
    let summary = parse_summary(args.iter().cloned());
    let mut snapshots: Vec<TrafficSnapshot> = traffic_store::read_jsonl(input)?;
    snapshots.retain(|snapshot| {
        from_unix_ms.is_none_or(|from| snapshot.observed_at_unix_ms >= from)
            && to_unix_ms.is_none_or(|to| snapshot.observed_at_unix_ms <= to)
    });
    if let Some(limit) = limit {
        let start = snapshots.len().saturating_sub(limit);
        snapshots = snapshots.split_off(start);
    }
    if summary {
        println!("{}", serde_json::to_string_pretty(&summarize(&snapshots))?);
    } else {
        println!("{}", serde_json::to_string_pretty(&snapshots)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        parse_input, parse_limit, parse_summary, parse_timestamp, summarize, TrafficSnapshot,
    };
    use traffic_common::{InterfaceCounters, InterfaceSample, TrafficScope};

    #[test]
    fn parses_summary_flag() {
        assert!(parse_summary(vec!["--summary".to_owned()].into_iter()));
        assert!(!parse_summary(vec!["--limit=2".to_owned()].into_iter()));
    }

    #[test]
    fn parses_timestamp_bounds() {
        let args = vec![
            "--from-unix-ms=100".to_owned(),
            "--to-unix-ms=200".to_owned(),
        ];
        assert_eq!(
            parse_timestamp(args.clone().into_iter(), "--from-unix-ms="),
            Some(100)
        );
        assert_eq!(
            parse_timestamp(args.into_iter(), "--to-unix-ms="),
            Some(200)
        );
        assert_eq!(
            parse_timestamp(
                vec!["--from-unix-ms=-1".to_owned()].into_iter(),
                "--from-unix-ms="
            ),
            None
        );
    }

    #[test]
    fn summarizes_snapshots() {
        let snapshot = TrafficSnapshot {
            observed_at_unix_ms: 10,
            interfaces: vec![InterfaceSample {
                counters: InterfaceCounters {
                    interface_id: "id".to_owned(),
                    name: "name".to_owned(),
                    scope: TrafficScope::PhysicalInterface,
                    is_up: true,
                    rx_bytes: 1,
                    tx_bytes: 2,
                },
                rx_bytes_per_sec: Some(1.0),
                tx_bytes_per_sec: Some(2.0),
                rx_counter_rollback: false,
                tx_counter_rollback: false,
                counter_rollback: false,
            }],
            total_rx_bytes_per_sec: Some(1.0),
            total_tx_bytes_per_sec: Some(2.0),
            counter_rollback: false,
        };
        assert_eq!(
            summarize(&[snapshot.clone(), snapshot]),
            super::HistorySummary {
                snapshot_count: 2,
                first_observed_at_unix_ms: Some(10),
                last_observed_at_unix_ms: Some(10),
                max_total_rx_bytes_per_sec: Some(1.0),
                max_total_tx_bytes_per_sec: Some(2.0),
                rollback_snapshot_count: 0,
            }
        );
    }

    #[test]
    fn parses_input_path() {
        assert_eq!(
            parse_input(vec!["--input=traffic.jsonl".to_owned()].into_iter()),
            Some("traffic.jsonl".to_owned())
        );
    }

    #[test]
    fn parses_positive_limit_only() {
        assert_eq!(
            parse_limit(vec!["--limit=5".to_owned()].into_iter()),
            Some(5)
        );
        assert_eq!(parse_limit(vec!["--limit=0".to_owned()].into_iter()), None);
    }
}
