use anyhow::{Context, Result};
use std::{
    fs::{File, OpenOptions},
    io::{self, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::mpsc,
    time::Duration,
};
use traffic_common::RateTracker;

struct JsonlOutput {
    file: File,
    bytes_written: u64,
    max_bytes: Option<u64>,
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
        let snapshot = traffic_windows::snapshot()?;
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
    use super::{parse_interval_ms, parse_max_output_bytes, parse_once, parse_output_path};
    use std::path::PathBuf;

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
