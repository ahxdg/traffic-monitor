use anyhow::{Context, Result};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    path::PathBuf,
    sync::mpsc,
    time::Duration,
};
use traffic_common::RateTracker;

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

fn open_output(path: Option<PathBuf>) -> Result<Option<File>> {
    path.map(|path| {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("failed to open output file {}", path.display()))
    })
    .transpose()
}

fn write_snapshot(output: &mut Option<File>, json: &str) -> Result<()> {
    match output {
        Some(file) => {
            writeln!(file, "{json}")?;
            file.flush()?;
        }
        None => {
            let mut stdout = io::stdout().lock();
            writeln!(stdout, "{json}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let interval = parse_interval_ms(args.iter().cloned());
    let once = parse_once(args.iter().cloned());
    let mut output = open_output(parse_output_path(args.iter().cloned()))?;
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
    use super::{parse_interval_ms, parse_once, parse_output_path};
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
}
