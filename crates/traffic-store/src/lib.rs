use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};

pub struct JsonlWriter {
    path: PathBuf,
    file: File,
    bytes_written: u64,
    max_bytes: Option<u64>,
}

impl JsonlWriter {
    pub fn open(path: impl AsRef<Path>, max_bytes: Option<u64>) -> Result<Self> {
        let path = path.as_ref().to_owned();
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("failed to open output file {}", path.display()))?;
        let bytes_written = file.metadata()?.len();
        Ok(Self {
            path,
            file,
            bytes_written,
            max_bytes,
        })
    }

    pub fn write_line(&mut self, line: &str) -> Result<()> {
        let line = format!("{line}\n");
        if let Some(max_bytes) = self.max_bytes {
            if self.bytes_written > 0 && self.bytes_written + line.len() as u64 > max_bytes {
                self.file = OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&self.path)?;
                self.bytes_written = 0;
            }
        }
        self.file.write_all(line.as_bytes())?;
        self.file.flush()?;
        self.bytes_written += line.len() as u64;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

pub fn read_jsonl<T: DeserializeOwned>(path: impl AsRef<Path>) -> Result<Vec<T>> {
    let path = path.as_ref();
    let file = File::open(path)
        .with_context(|| format!("failed to open input file {}", path.display()))?;
    let mut records = Vec::new();
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let record = serde_json::from_str(&line)
            .with_context(|| format!("failed to parse JSONL line {}", index + 1))?;
        records.push(record);
    }
    Ok(records)
}
#[cfg(test)]
mod tests {
    use super::{read_jsonl, JsonlWriter};
    use serde::{Deserialize, Serialize};
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[derive(Debug, Deserialize, Serialize, PartialEq)]
    struct Record {
        value: u32,
    }

    fn temp_path() -> std::path::PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("traffic-store-{suffix}.jsonl"))
    }

    #[test]
    fn reads_jsonl_records() {
        let path = temp_path();
        let mut writer = JsonlWriter::open(&path, None).unwrap();
        writer.write_line(r#"{"value": 7}"#).unwrap();
        drop(writer);
        let records: Vec<Record> = read_jsonl(&path).unwrap();
        assert_eq!(records, vec![Record { value: 7 }]);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn writes_jsonl_and_enforces_limit() {
        let path = temp_path();
        let mut writer = JsonlWriter::open(&path, Some(12)).unwrap();
        writer.write_line("1234567890").unwrap();
        writer.write_line("next").unwrap();
        drop(writer);
        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content, "next\n");
        fs::remove_file(path).unwrap();
    }
}
