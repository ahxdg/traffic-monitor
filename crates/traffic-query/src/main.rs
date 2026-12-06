use anyhow::Result;
use traffic_common::TrafficSnapshot;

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

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let input = parse_input(args.iter().cloned())
        .ok_or_else(|| anyhow::anyhow!("missing required --input=PATH argument"))?;
    let limit = parse_limit(args.iter().cloned());
    let mut snapshots: Vec<TrafficSnapshot> = traffic_store::read_jsonl(input)?;
    if let Some(limit) = limit {
        let start = snapshots.len().saturating_sub(limit);
        snapshots = snapshots.split_off(start);
    }
    println!("{}", serde_json::to_string_pretty(&snapshots)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse_input, parse_limit};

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
