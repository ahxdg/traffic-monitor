# traffic-monitor

Rust workspace for local Windows/WSL traffic monitoring.

## PoC-01: Windows interface counters

`traffic-poc01` reads physical and virtual interface counters through the Windows IP Helper API (`GetIfTable2`). It does not intercept or modify packets.

```powershell
cargo run -p traffic-poc01 --release
cargo run -p traffic-poc01 --release -- --interval-ms=2000
cargo run -p traffic-poc01 --release -- --output=traffic.jsonl
cargo run -p traffic-poc01 --release -- --once
cargo run -p traffic-poc01 --release -- --output=traffic.jsonl --max-output-bytes=10485760
cargo run -p traffic-poc01 --release -- --scope=physical
```

With `--once`, the program collects one snapshot and exits; otherwise it continues until Ctrl+C. When `--max-output-bytes=N` is set, the JSONL file is truncated before it exceeds the limit. Use `--scope=physical`, `--scope=virtual`, or `--scope=all` to select interfaces; add `--up-only` to exclude disconnected interfaces. Each output is a traffic snapshot containing an `observed_at_unix_ms` timestamp, per-interface cumulative `rx_bytes` and `tx_bytes` counters, calculated `rx_bytes_per_sec` and `tx_bytes_per_sec` rates, cross-interface total rates, and counter rollback flags. The first sample has no rate; a rate is also omitted when either counter moves backwards.

Filter-module interfaces are excluded using the Windows `FilterInterface` flag, preventing WFP layers from duplicating traffic counters. The program is expected to run on Windows; on other hosts the crate compiles but returns a clear unsupported-platform error.

## History query

Query the most recent snapshots from a JSONL file:

```powershell
cargo run -p traffic-query -- --input=traffic.jsonl --limit=10
```

Use `--summary` to return aggregate statistics instead of the selected snapshot array:

```powershell
cargo run -p traffic-query -- --input=traffic.jsonl --limit=100 --summary
```

Filter by an inclusive Unix millisecond timestamp range before applying `--limit`:

```powershell
cargo run -p traffic-query -- --input=traffic.jsonl --from-unix-ms=1700000000000 --to-unix-ms=1700003600000 --limit=100 --summary
```

Filter snapshots to one interface and recompute its rates:

```powershell
cargo run -p traffic-query -- --input=traffic.jsonl --interface-id=ethernet-1 --summary
```

Read rotated JSONL backups as one history:

```powershell
cargo run -p traffic-query -- --input=traffic.jsonl --backups=3 --summary
```

Filter history by interface scope:

```powershell
cargo run -p traffic-query -- --input=traffic.jsonl --scope=physical --summary
```

Show all query options:

```powershell
cargo run -p traffic-query -- --help
```

Show PoC-01 options:

```powershell
cargo run -p traffic-poc01 -- --help
```

Load PoC-01 defaults from a JSON configuration file:

```json
{
  "interval_ms": 1000,
  "once": false,
  "output": "traffic.jsonl",
  "max_output_bytes": 10485760,
  "max_output_backups": 3,
  "scope": "physical",
  "up_only": true
}
```

```powershell
cargo run -p traffic-poc01 -- --config=traffic-monitor.json
```

When `max_output_backups` is greater than zero, rollover files are written as `.1`, `.2`, and so on. Command-line options override values loaded from the configuration file.

Validate configuration without starting collection:

```powershell
cargo run -p traffic-poc01 -- --validate-config --config=traffic-monitor.json
```

Filter history by the readable interface name:

```powershell
cargo run -p traffic-query -- --input=traffic.jsonl --interface-name=WLAN --summary
```

## Release build

Build optimized workspace binaries:

```powershell
cargo build --workspace --release
```

Package Windows release binaries:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/package-release.ps1
powershell -ExecutionPolicy Bypass -File scripts/verify-release.ps1 -ArchivePath dist/traffic-monitor-0.1.0-windows-x64.zip
```

## CI

The Windows CI workflow runs formatting, tests, release build, and packaging checks.
CI also runs Windows collection-to-query and rotated-history query smoke tests.
Copy `traffic-monitor.example.json` to `traffic-monitor.json` and run `--validate-config` before collection.
Push a `v*` tag to produce a downloadable tagged build artifact.
The release package includes the MIT `LICENSE` file.
Install a package directory and register the collector task:

```powershell
powershell -ExecutionPolicy Bypass -File .\install-release.ps1 -Action install -TaskName TrafficMonitor
powershell -ExecutionPolicy Bypass -File .\install-release.ps1 -Action uninstall
powershell -ExecutionPolicy Bypass -File .\install-release.ps1 -Action uninstall -RemoveData
```

The installer validates the copied configuration before creating the task. Add `-NoStart` to defer the first task run, or choose another `-TaskName` for a second instance. Uninstall preserves `traffic-monitor.json` and JSONL history unless `-RemoveData` is specified.

## Windows startup deployment

The packaged collector can be launched at user logon through Task Scheduler. First copy `traffic-monitor.example.json` to an absolute path such as `C:\ProgramData\traffic-monitor\traffic-monitor.json` and adjust its output path. Run PowerShell as the target user:

```powershell
powershell -ExecutionPolicy Bypass -File .\manage-task.ps1 -Action install -ExecutablePath C:\ProgramData\traffic-monitor\traffic-poc01.exe -ConfigPath C:\ProgramData\traffic-monitor\traffic-monitor.json
powershell -ExecutionPolicy Bypass -File .\manage-task.ps1 -Action status
powershell -ExecutionPolicy Bypass -File .\manage-task.ps1 -Action stop
powershell -ExecutionPolicy Bypass -File .\manage-task.ps1 -Action uninstall
```

Installation starts the task immediately; add `-NoStart` to defer the first run. The script only changes the scheduled task named `TrafficMonitor`; it does not install a Windows service. Run `-Action install -WhatIf` to preview the change.
