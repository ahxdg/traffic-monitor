use anyhow::Result;
use serde::Serialize;
use traffic_common::{TrafficScope, TrafficSnapshot};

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

fn parse_help(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--help" || arg == "-h")
}

fn parse_version(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--version" || arg == "-V")
}

fn print_help() {
    println!("traffic-query {}", env!("CARGO_PKG_VERSION"));
    println!("Query traffic snapshots stored as JSONL.");
    println!();
    println!("Usage: traffic-query --input=PATH [OPTIONS]");
    println!();
    println!("Options:");
    println!("  --input=PATH                         JSONL input file (required)");
    println!("  --from-unix-ms=MS                    Inclusive start timestamp");
    println!("  --to-unix-ms=MS                      Inclusive end timestamp");
    println!("  --interface-id=ID                    Keep one interface");
    println!("  --interface-name=NAME                Keep interfaces by name");
    println!("  --scope=all|physical|virtual         Filter interface scope");
    println!("  --limit=N                            Keep the most recent N snapshots");
    println!("  --backups=N                          Read N rotated JSONL backups");
    println!("  --summary                            Output aggregate statistics");
    println!("  -h, --help                           Show this help");
    println!("  -V, --version                        Show version");
}

fn parse_input(args: impl Iterator<Item = String>) -> Option<String> {
    args.filter_map(|arg| arg.strip_prefix("--input=").map(str::to_owned))
        .find(|path| !path.is_empty())
}

fn parse_backups(args: impl Iterator<Item = String>) -> Option<usize> {
    args.filter_map(|arg| {
        arg.strip_prefix("--backups=")
            .and_then(|value| value.parse::<usize>().ok())
    })
    .next()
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

fn parse_interface_id(args: impl Iterator<Item = String>) -> Option<String> {
    args.filter_map(|arg| {
        arg.strip_prefix("--interface-id=")
            .map(str::to_owned)
            .filter(|value| !value.is_empty())
    })
    .next()
}

fn parse_interface_name(args: impl Iterator<Item = String>) -> Option<String> {
    args.filter_map(|arg| {
        arg.strip_prefix("--interface-name=")
            .map(str::to_owned)
            .filter(|value| !value.is_empty())
    })
    .next()
}

fn parse_scope(args: impl Iterator<Item = String>) -> Option<String> {
    args.filter_map(|arg| arg.strip_prefix("--scope=").map(str::to_owned))
        .find(|value| !value.is_empty())
}

fn validate_args(args: &[String]) -> Result<()> {
    for arg in args {
        let valid = match arg.as_str() {
            "--summary" | "--help" | "-h" | "--version" | "-V" => true,
            value
                if value
                    .strip_prefix("--input=")
                    .is_some_and(|path| !path.is_empty()) =>
            {
                true
            }
            value
                if value
                    .strip_prefix("--from-unix-ms=")
                    .is_some_and(|number| number.parse::<u64>().is_ok()) =>
            {
                true
            }
            value
                if value
                    .strip_prefix("--to-unix-ms=")
                    .is_some_and(|number| number.parse::<u64>().is_ok()) =>
            {
                true
            }
            value
                if value
                    .strip_prefix("--limit=")
                    .and_then(|number| number.parse::<usize>().ok())
                    .is_some_and(|number| number > 0) =>
            {
                true
            }
            value
                if value
                    .strip_prefix("--backups=")
                    .and_then(|number| number.parse::<usize>().ok())
                    .is_some() =>
            {
                true
            }
            value
                if value
                    .strip_prefix("--interface-id=")
                    .is_some_and(|id| !id.is_empty()) =>
            {
                true
            }
            value
                if value
                    .strip_prefix("--interface-name=")
                    .is_some_and(|name| !name.is_empty()) =>
            {
                true
            }
            value
                if value
                    .strip_prefix("--scope=")
                    .is_some_and(|scope| matches!(scope, "all" | "physical" | "virtual")) =>
            {
                true
            }
            _ => false,
        };
        if !valid {
            anyhow::bail!("invalid or unknown argument: {arg}");
        }
    }
    Ok(())
}

fn filter_interface(snapshot: TrafficSnapshot, interface_id: &str) -> TrafficSnapshot {
    filter_samples(snapshot, |sample| {
        sample.counters.interface_id == interface_id
    })
}

fn filter_interface_name(snapshot: TrafficSnapshot, interface_name: &str) -> TrafficSnapshot {
    filter_samples(snapshot, |sample| sample.counters.name == interface_name)
}

fn filter_scope_snapshot(snapshot: TrafficSnapshot, scope: TrafficScope) -> TrafficSnapshot {
    filter_samples(snapshot, |sample| sample.counters.scope == scope)
}

fn filter_samples<F>(snapshot: TrafficSnapshot, predicate: F) -> TrafficSnapshot
where
    F: Fn(&traffic_common::InterfaceSample) -> bool,
{
    let interfaces: Vec<_> = snapshot.interfaces.into_iter().filter(predicate).collect();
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
        observed_at_unix_ms: snapshot.observed_at_unix_ms,
        interfaces,
        total_rx_bytes_per_sec,
        total_tx_bytes_per_sec,
        counter_rollback,
    }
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
    if parse_help(args.iter().cloned()) {
        print_help();
        return Ok(());
    }
    if parse_version(args.iter().cloned()) {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    validate_args(&args)?;
    let input = parse_input(args.iter().cloned())
        .ok_or_else(|| anyhow::anyhow!("missing required --input=PATH argument"))?;
    let limit = parse_limit(args.iter().cloned());
    let backups = parse_backups(args.iter().cloned()).unwrap_or(0);
    let from_unix_ms = parse_timestamp(args.iter().cloned(), "--from-unix-ms=");
    let to_unix_ms = parse_timestamp(args.iter().cloned(), "--to-unix-ms=");
    let interface_id = parse_interface_id(args.iter().cloned());
    let interface_name = parse_interface_name(args.iter().cloned());
    let scope = parse_scope(args.iter().cloned());
    if let (Some(from), Some(to)) = (from_unix_ms, to_unix_ms) {
        if from > to {
            return Err(anyhow::anyhow!(
                "--from-unix-ms must not be greater than --to-unix-ms"
            ));
        }
    }
    let summary = parse_summary(args.iter().cloned());
    let mut snapshots: Vec<TrafficSnapshot> =
        traffic_store::read_jsonl_with_backups(input, backups)?;
    snapshots.retain(|snapshot| {
        from_unix_ms.is_none_or(|from| snapshot.observed_at_unix_ms >= from)
            && to_unix_ms.is_none_or(|to| snapshot.observed_at_unix_ms <= to)
    });
    if let Some(scope) = scope {
        let scope = match scope.as_str() {
            "all" => None,
            "physical" => Some(TrafficScope::PhysicalInterface),
            "virtual" => Some(TrafficScope::VirtualInterface),
            value => return Err(anyhow::anyhow!("invalid --scope value: {value}")),
        };
        if let Some(scope) = scope {
            snapshots = snapshots
                .into_iter()
                .map(|snapshot| filter_scope_snapshot(snapshot, scope))
                .collect();
        }
    }
    if let Some(interface_id) = interface_id {
        snapshots = snapshots
            .into_iter()
            .map(|snapshot| filter_interface(snapshot, &interface_id))
            .collect();
    }
    if let Some(interface_name) = interface_name {
        snapshots = snapshots
            .into_iter()
            .map(|snapshot| filter_interface_name(snapshot, &interface_name))
            .collect();
    }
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
        parse_backups, parse_help, parse_input, parse_interface_id, parse_interface_name,
        parse_limit, parse_scope, parse_summary, parse_timestamp, parse_version, summarize,
        validate_args, TrafficSnapshot,
    };
    use traffic_common::{InterfaceCounters, InterfaceSample, TrafficScope};

    #[test]
    fn validates_query_arguments() {
        assert!(validate_args(&[
            "--input=traffic.jsonl".to_owned(),
            "--scope=physical".to_owned(),
            "--limit=2".to_owned(),
        ])
        .is_ok());
        assert!(validate_args(&["--limit=0".to_owned()]).is_err());
        assert!(validate_args(&["--unknown".to_owned()]).is_err());
    }

    #[test]
    fn parses_help_and_version_flags() {
        assert!(parse_help(vec!["--help".to_owned()].into_iter()));
        assert!(parse_help(vec!["-h".to_owned()].into_iter()));
        assert!(parse_version(vec!["--version".to_owned()].into_iter()));
        assert!(parse_version(vec!["-V".to_owned()].into_iter()));
    }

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
    fn parses_scope() {
        assert_eq!(
            parse_scope(vec!["--scope=physical".to_owned()].into_iter()),
            Some("physical".to_owned())
        );
        assert_eq!(parse_scope(vec!["--scope=".to_owned()].into_iter()), None);
    }

    #[test]
    fn parses_interface_name() {
        assert_eq!(
            parse_interface_name(vec!["--interface-name=WLAN".to_owned()].into_iter()),
            Some("WLAN".to_owned())
        );
        assert_eq!(
            parse_interface_name(vec!["--interface-name=".to_owned()].into_iter()),
            None
        );
    }

    #[test]
    fn parses_interface_id() {
        assert_eq!(
            parse_interface_id(vec!["--interface-id=ethernet-1".to_owned()].into_iter()),
            Some("ethernet-1".to_owned())
        );
        assert_eq!(
            parse_interface_id(vec!["--interface-id=".to_owned()].into_iter()),
            None
        );
    }

    #[test]
    fn filters_interface_and_recomputes_totals() {
        let mut snapshot = TrafficSnapshot {
            observed_at_unix_ms: 10,
            interfaces: Vec::new(),
            total_rx_bytes_per_sec: Some(99.0),
            total_tx_bytes_per_sec: Some(99.0),
            counter_rollback: true,
        };
        for (id, rx, tx) in [("keep", 3.0, 4.0), ("drop", 5.0, 6.0)] {
            snapshot.interfaces.push(InterfaceSample {
                counters: InterfaceCounters {
                    interface_id: id.to_owned(),
                    name: id.to_owned(),
                    scope: TrafficScope::PhysicalInterface,
                    is_up: true,
                    rx_bytes: 1,
                    tx_bytes: 2,
                },
                rx_bytes_per_sec: Some(rx),
                tx_bytes_per_sec: Some(tx),
                rx_counter_rollback: false,
                tx_counter_rollback: false,
                counter_rollback: false,
            });
        }
        let filtered = super::filter_interface(snapshot, "keep");
        assert_eq!(filtered.interfaces.len(), 1);
        assert_eq!(filtered.total_rx_bytes_per_sec, Some(3.0));
        assert_eq!(filtered.total_tx_bytes_per_sec, Some(4.0));
        assert!(!filtered.counter_rollback);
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
    fn parses_backups() {
        assert_eq!(
            parse_backups(vec!["--backups=3".to_owned()].into_iter()),
            Some(3)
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
