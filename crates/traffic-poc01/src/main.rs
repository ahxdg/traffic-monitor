use anyhow::Result;
use std::{thread, time::Duration};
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

fn main() -> Result<()> {
    let interval = parse_interval_ms(std::env::args().skip(1));
    println!("traffic PoC-01: Windows interface counters (Ctrl+C to stop)");
    let mut tracker = RateTracker::new();
    loop {
        let snapshot = traffic_windows::snapshot()?;
        let enriched = tracker.update(snapshot, std::time::Instant::now());
        let json = serde_json::to_string_pretty(&enriched)?;
        println!("{json}");
        thread::sleep(Duration::from_millis(interval));
    }
}

#[cfg(test)]
mod cli_tests {
    use super::parse_interval_ms;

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
}
