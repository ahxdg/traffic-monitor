use anyhow::{Context, Result};
use std::{
    fs::{File, OpenOptions},
    io::{self, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::mpsc,
    time::Duration,
};
use traffic_common::{InterfaceCounters, RateTracker, TrafficScope};

struct JsonlOutput {
    file: File,
    bytes_written: u64,
    max_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScopeFilter {
    All,
    Physical,
    Virtual,
}

fn parse_scope(mut args: impl Iterator<Item = String>) -> ScopeFilter {
    args.find_map(|arg| match arg.strip_prefix("--scope=") {
        Some("physical") => Some(ScopeFilter::Physical),
        Some("virtual") => Some(ScopeFilter::Virtual),
        Some("all") => Some(ScopeFilter::All),
        _ => None,
    })
    .unwrap_or(ScopeFilter::All)
}

fn filter_snapshot(snapshot: Vec<InterfaceCounters>, scope: ScopeFilter) -> Vec<InterfaceCounters> {
    snapshot
        .into_iter()
        .filter(|interface| match scope {
            ScopeFilter::All => true,
            ScopeFilter::Physical => interface.scope == TrafficScope::PhysicalInterface,
            ScopeFilter::Virtual => interface.scope == TrafficScope::VirtualInterface,
        })
        .collect()
}
fn parse_interval_ms(args: impl Iterator<Item = String>) -> u64 {
    args.filter_map(|arg| {
        arg.strip_prefix("--interval-ms=")
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
    .next()
    .unwrap_or(1_000)
}

fn parse_once(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--once")
}

fn parse_output_path(mut args: impl Iterator<Item = String>) -> Option<PathBuf> {
    args.find_map(|arg| arg.strip_prefix("--output=").map(PathBuf::from))
        .filter(|path| !path.as_os_str().is_empty())
}

fn parse_max_output_bytes(args: impl Iterator<Item = String>) -> Option<u64> {
    args.filter_map(|arg| {
        arg.strip_prefix("--max-output-bytes=")
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
    .next()
}

fn open_output(path: Option<PathBuf>, max_bytes: Option<u64>) -> Result<Option<JsonlOutput>> {
    path.map(|path| {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("failed to open output file {}", path.display()))?;
        let bytes_written = file.metadata()?.len();
        Ok(JsonlOutput {
            file,
            bytes_written,
            max_bytes,
        })
    })
    .transpose()
}

fn write_snapshot(output: &mut Option<JsonlOutput>, json: &str) -> Result<()> {
    let line = format!("{json}\n");
    match output {
        Some(output) => {
            if let Some(max_bytes) = output.max_bytes {
                if output.bytes_written > 0 && output.bytes_written + line.len() as u64 > max_bytes
                {
                    output.file.set_len(0)?;
                    output.file.seek(SeekFrom::Start(0))?;
                    output.bytes_written = 0;
                }
            }
            output.file.write_all(line.as_bytes())?;
            output.file.flush()?;
            output.bytes_written += line.len() as u64;
        }
        None => {
            let mut stdout = io::stdout().lock();
            stdout.write_all(line.as_bytes())?;
            stdout.flush()?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let interval = parse_interval_ms(args.iter().cloned());
    let once = parse_once(args.iter().cloned());
    let scope = parse_scope(args.iter().cloned());
    let output_path = parse_output_path(args.iter().cloned());
    let max_output_bytes = parse_max_output_bytes(args.iter().cloned());
    let mut output = open_output(output_path, max_output_bytes)?;
    let (shutdown_tx, shutdown_rx) = mpsc::channel();
    ctrlc::set_handler(move || {
        let _ = shutdown_tx.send(());
    })?;

    eprintln!("traffic PoC-01: Windows interface counters (Ctrl+C to stop)");
    let mut tracker = RateTracker::new();
    loop {
        let snapshot = filter_snapshot(traffic_windows::snapshot()?, scope);
        let enriched = tracker.update(snapshot, std::time::Instant::now());
        let json = serde_json::to_string(&enriched)?;
        write_snapshot(&mut output, &json)?;
        if once
            || shutdown_rx
                .recv_timeout(Duration::from_millis(interval))
                .is_ok()
        {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod cli_tests {
    use super::{
        filter_snapshot, parse_interval_ms, parse_max_output_bytes, parse_once, parse_output_path,
        parse_scope, ScopeFilter,
    };
    use std::path::PathBuf;
    use traffic_common::{InterfaceCounters, TrafficScope};

    #[test]
    fn parses_scope_filter() {
        assert_eq!(
            parse_scope(vec!["--scope=physical".to_owned()].into_iter()),
            ScopeFilter::Physical
        );
        assert_eq!(
            parse_scope(vec!["--scope=virtual".to_owned()].into_iter()),
            ScopeFilter::Virtual
        );
        assert_eq!(
            parse_scope(vec!["--scope=unknown".to_owned()].into_iter()),
            ScopeFilter::All
        );
    }

    #[test]
    fn filters_interfaces_by_scope() {
        let physical = InterfaceCounters {
            interface_id: "physical".to_owned(),
            name: "physical".to_owned(),
            scope: TrafficScope::PhysicalInterface,
            is_up: true,
            rx_bytes: 1,
            tx_bytes: 2,
        };
        let virtual_interface = InterfaceCounters {
            interface_id: "virtual".to_owned(),
            name: "virtual".to_owned(),
            scope: TrafficScope::VirtualInterface,
            is_up: true,
            rx_bytes: 3,
            tx_bytes: 4,
        };
        let filtered = filter_snapshot(vec![physical, virtual_interface], ScopeFilter::Physical);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].interface_id, "physical");
    }

    #[test]
    fn accepts_positive_interval() {
        let args = vec!["--interval-ms=250".to_owned()].into_iter();
        assert_eq!(parse_interval_ms(args), 250);
    }

    #[test]
    fn rejects_non_positive_or_invalid_intervals() {
        let args = vec!["--interval-ms=0".to_owned(), "--interval-ms=bad".to_owned()].into_iter();
        assert_eq!(parse_interval_ms(args), 1_000);
    }

    #[test]
    fn recognizes_once_flag() {
        assert!(parse_once(vec!["--once".to_owned()].into_iter()));
        assert!(!parse_once(
            vec!["--interval-ms=100".to_owned()].into_iter()
        ));
    }

    #[test]
    fn parses_non_empty_output_path() {
        let args = vec!["--output=traffic.jsonl".to_owned()].into_iter();
        assert_eq!(
            parse_output_path(args),
            Some(PathBuf::from("traffic.jsonl"))
        );
    }

    #[test]
    fn ignores_empty_output_path() {
        let args = vec!["--output=".to_owned()].into_iter();
        assert_eq!(parse_output_path(args), None);
    }

    #[test]
    fn parses_positive_output_limit() {
        let args = vec!["--max-output-bytes=4096".to_owned()].into_iter();
        assert_eq!(parse_max_output_bytes(args), Some(4096));
    }

    #[test]
    fn ignores_invalid_output_limit() {
        let args = vec!["--max-output-bytes=0".to_owned()].into_iter();
        assert_eq!(parse_max_output_bytes(args), None);
    }
}
