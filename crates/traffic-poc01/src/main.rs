use anyhow::Result;
use serde::Deserialize;
use std::{
    io::{self, Write},
    path::PathBuf,
    sync::mpsc,
    time::Duration,
};
use traffic_common::{InterfaceCounters, RateTracker, TrafficScope};
use traffic_store::JsonlWriter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScopeFilter {
    All,
    Physical,
    Virtual,
}

#[derive(Debug, Default, Deserialize)]
struct PocConfig {
    interval_ms: Option<u64>,
    once: Option<bool>,
    output: Option<PathBuf>,
    max_output_bytes: Option<u64>,
    max_output_backups: Option<usize>,
    scope: Option<String>,
    up_only: Option<bool>,
}

fn parse_up_only(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--up-only")
}

fn parse_help(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--help" || arg == "-h")
}

fn parse_version(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--version" || arg == "-V")
}

fn parse_validate_config(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--validate-config")
}

fn print_help() {
    println!("traffic-poc01 {}", env!("CARGO_PKG_VERSION"));
    println!("Collect Windows interface traffic counters as JSONL.");
    println!();
    println!("Usage: traffic-poc01 [OPTIONS]");
    println!();
    println!("Options:");
    println!("  --config=PATH                       Load JSON configuration");
    println!("  --interval-ms=MS                    Sampling interval (default: 1000)");
    println!("  --once                              Collect one snapshot and exit");
    println!("  --output=PATH                       Write JSONL to a file");
    println!("  --max-output-bytes=N                Rotate or truncate before exceeding N bytes");
    println!("  --max-output-backups=N              Keep N rotated JSONL backups");
    println!("  --scope=all|physical|virtual        Select interface scope");
    println!("  --up-only                           Exclude disconnected interfaces");
    println!("  --validate-config                   Validate --config and exit");
    println!("  -h, --help                          Show this help");
    println!("  -V, --version                       Show version");
}

fn parse_config_path(mut args: impl Iterator<Item = String>) -> Option<PathBuf> {
    args.find_map(|arg| arg.strip_prefix("--config=").map(PathBuf::from))
        .filter(|path| !path.as_os_str().is_empty())
}

fn validate_config(config: PocConfig) -> Result<PocConfig> {
    if config.interval_ms.is_some_and(|value| value == 0) {
        anyhow::bail!("config interval_ms must be greater than zero");
    }
    if config.max_output_bytes.is_some_and(|value| value == 0) {
        anyhow::bail!("config max_output_bytes must be greater than zero");
    }
    if let Some(scope) = config.scope.as_deref() {
        if parse_scope_value(scope).is_none() {
            anyhow::bail!("config scope must be all, physical, or virtual");
        }
    }
    if config
        .output
        .as_ref()
        .is_some_and(|path| path.as_os_str().is_empty())
    {
        anyhow::bail!("config output must not be empty");
    }
    Ok(config)
}

fn parse_config_content(content: &str) -> Result<PocConfig> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    validate_config(serde_json::from_str(content)?)
}

fn load_config(path: &PathBuf) -> Result<PocConfig> {
    parse_config_content(&std::fs::read_to_string(path)?)
}

fn parse_scope_value(value: &str) -> Option<ScopeFilter> {
    match value {
        "physical" => Some(ScopeFilter::Physical),
        "virtual" => Some(ScopeFilter::Virtual),
        "all" => Some(ScopeFilter::All),
        _ => None,
    }
}

fn parse_scope_override(mut args: impl Iterator<Item = String>) -> Option<ScopeFilter> {
    args.find_map(|arg| arg.strip_prefix("--scope=").and_then(parse_scope_value))
}

fn parse_interval_override(args: impl Iterator<Item = String>) -> Option<u64> {
    args.filter_map(|arg| {
        arg.strip_prefix("--interval-ms=")
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
    })
    .next()
}

fn validate_args(args: &[String]) -> Result<()> {
    for arg in args {
        let valid = match arg.as_str() {
            "--once" | "--up-only" | "--help" | "-h" | "--version" | "-V" | "--validate-config" => {
                true
            }
            value if value.starts_with("--config=") => !value[9..].is_empty(),
            value if value.starts_with("--output=") => !value[9..].is_empty(),
            value if value.starts_with("--interval-ms=") => {
                value[14..].parse::<u64>().is_ok_and(|number| number > 0)
            }
            value if value.starts_with("--max-output-bytes=") => {
                value[19..].parse::<u64>().is_ok_and(|number| number > 0)
            }
            value if value.starts_with("--max-output-backups=") => {
                value[21..].parse::<usize>().is_ok()
            }
            value if value.starts_with("--scope=") => parse_scope_value(&value[8..]).is_some(),
            _ => false,
        };
        if !valid {
            anyhow::bail!("invalid or unknown argument: {arg}");
        }
    }
    Ok(())
}

fn filter_snapshot(
    snapshot: Vec<InterfaceCounters>,
    scope: ScopeFilter,
    up_only: bool,
) -> Vec<InterfaceCounters> {
    snapshot
        .into_iter()
        .filter(|interface| (up_only && interface.is_up) || !up_only)
        .filter(|interface| match scope {
            ScopeFilter::All => true,
            ScopeFilter::Physical => interface.scope == TrafficScope::PhysicalInterface,
            ScopeFilter::Virtual => interface.scope == TrafficScope::VirtualInterface,
        })
        .collect()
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
fn parse_max_output_backups(mut args: impl Iterator<Item = String>) -> Option<usize> {
    args.find_map(|arg| {
        arg.strip_prefix("--max-output-backups=")
            .and_then(|value| value.parse::<usize>().ok())
    })
}

fn write_snapshot(output: &mut Option<JsonlWriter>, json: &str) -> Result<()> {
    match output {
        Some(writer) => writer.write_line(json),
        None => {
            let mut stdout = io::stdout().lock();
            writeln!(stdout, "{json}")?;
            stdout.flush()?;
            Ok(())
        }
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
    let config_path = parse_config_path(args.iter().cloned());
    let config = config_path
        .as_ref()
        .map(load_config)
        .transpose()?
        .unwrap_or_default();
    if parse_validate_config(args.iter().cloned()) {
        let path = config_path
            .ok_or_else(|| anyhow::anyhow!("--validate-config requires --config=PATH"))?;
        println!("configuration is valid: {}", path.display());
        return Ok(());
    }
    let interval = parse_interval_override(args.iter().cloned())
        .or(config.interval_ms)
        .unwrap_or(1_000);
    let once = parse_once(args.iter().cloned()) || config.once.unwrap_or(false);
    let scope = parse_scope_override(args.iter().cloned())
        .or_else(|| config.scope.as_deref().and_then(parse_scope_value))
        .unwrap_or(ScopeFilter::All);
    let up_only = parse_up_only(args.iter().cloned()) || config.up_only.unwrap_or(false);
    let output_path = parse_output_path(args.iter().cloned()).or(config.output);
    let max_output_bytes = parse_max_output_bytes(args.iter().cloned()).or(config.max_output_bytes);
    let max_output_backups = parse_max_output_backups(args.iter().cloned())
        .or(config.max_output_backups)
        .unwrap_or(0);
    let mut output = output_path
        .map(|path| JsonlWriter::open_with_rotation(path, max_output_bytes, max_output_backups))
        .transpose()?;
    let (shutdown_tx, shutdown_rx) = mpsc::channel();
    ctrlc::set_handler(move || {
        let _ = shutdown_tx.send(());
    })?;

    eprintln!("traffic PoC-01: Windows interface counters (Ctrl+C to stop)");
    let mut tracker = RateTracker::new();
    loop {
        let snapshot = filter_snapshot(traffic_windows::snapshot()?, scope, up_only);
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
        filter_snapshot, parse_config_path, parse_help, parse_interval_override,
        parse_max_output_backups, parse_max_output_bytes, parse_once, parse_output_path,
        parse_scope_override, parse_up_only, parse_validate_config, parse_version, validate_args,
        validate_config, ScopeFilter,
    };
    use std::path::PathBuf;
    use traffic_common::{InterfaceCounters, TrafficScope};

    #[test]
    fn validates_config_values() {
        let valid = super::PocConfig {
            interval_ms: Some(1000),
            max_output_bytes: Some(1024),
            scope: Some("physical".to_owned()),
            ..Default::default()
        };
        assert!(validate_config(valid).is_ok());
        assert!(validate_config(super::PocConfig {
            interval_ms: Some(0),
            ..Default::default()
        })
        .is_err());
        assert!(validate_config(super::PocConfig {
            scope: Some("invalid".to_owned()),
            ..Default::default()
        })
        .is_err());
    }

    #[test]
    fn accepts_utf8_bom_in_config() {
        let config =
            super::parse_config_content("\u{feff}{\"interval_ms\":1000,\"scope\":\"all\"}")
                .expect("UTF-8 BOM should be ignored before JSON parsing");
        assert_eq!(config.interval_ms, Some(1000));
        assert_eq!(config.scope.as_deref(), Some("all"));
    }

    #[test]
    fn parses_config_path() {
        assert_eq!(
            parse_config_path(vec!["--config=settings.json".to_owned()].into_iter()),
            Some(PathBuf::from("settings.json"))
        );
    }

    #[test]
    fn parses_scope_override() {
        assert_eq!(
            parse_scope_override(vec!["--scope=physical".to_owned()].into_iter()),
            Some(ScopeFilter::Physical)
        );
    }

    #[test]
    fn validates_cli_arguments() {
        assert!(validate_args(&[
            "--once".to_owned(),
            "--interval-ms=250".to_owned(),
            "--scope=physical".to_owned(),
        ])
        .is_ok());
        assert!(validate_args(&["--interval-ms=0".to_owned()]).is_err());
        assert!(validate_args(&["--unknown".to_owned()]).is_err());
    }

    #[test]
    fn parses_validate_config_flag() {
        assert!(parse_validate_config(
            vec!["--validate-config".to_owned()].into_iter()
        ));
        assert!(!parse_validate_config(
            vec!["--once".to_owned()].into_iter()
        ));
    }

    #[test]
    fn parses_help_and_version_flags() {
        assert!(parse_help(vec!["--help".to_owned()].into_iter()));
        assert!(parse_help(vec!["-h".to_owned()].into_iter()));
        assert!(parse_version(vec!["--version".to_owned()].into_iter()));
        assert!(parse_version(vec!["-V".to_owned()].into_iter()));
    }

    #[test]
    fn parses_up_only_flag() {
        assert!(parse_up_only(vec!["--up-only".to_owned()].into_iter()));
        assert!(!parse_up_only(
            vec!["--scope=physical".to_owned()].into_iter()
        ));
    }

    #[test]
    fn parses_scope_filter() {
        assert_eq!(
            parse_scope_override(vec!["--scope=physical".to_owned()].into_iter()),
            Some(ScopeFilter::Physical)
        );
        assert_eq!(
            parse_scope_override(vec!["--scope=virtual".to_owned()].into_iter()),
            Some(ScopeFilter::Virtual)
        );
        assert_eq!(
            parse_scope_override(vec!["--scope=unknown".to_owned()].into_iter()),
            None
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
        let filtered = filter_snapshot(
            vec![physical, virtual_interface],
            ScopeFilter::Physical,
            false,
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].interface_id, "physical");
    }

    #[test]
    fn accepts_positive_interval() {
        let args = vec!["--interval-ms=250".to_owned()].into_iter();
        assert_eq!(parse_interval_override(args), Some(250));
    }

    #[test]
    fn rejects_non_positive_or_invalid_intervals() {
        let args = vec!["--interval-ms=0".to_owned(), "--interval-ms=bad".to_owned()].into_iter();
        assert_eq!(parse_interval_override(args), None);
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
    fn parses_output_backups() {
        assert_eq!(
            parse_max_output_backups(vec!["--max-output-backups=2".to_owned()].into_iter()),
            Some(2)
        );
    }

    #[test]
    fn ignores_invalid_output_limit() {
        let args = vec!["--max-output-bytes=0".to_owned()].into_iter();
        assert_eq!(parse_max_output_bytes(args), None);
    }
}
