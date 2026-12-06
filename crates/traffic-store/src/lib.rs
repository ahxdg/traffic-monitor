use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};

pub struct JsonlWriter {
    path: PathBuf,
    file: Option<File>,
    bytes_written: u64,
    max_bytes: Option<u64>,
    max_backups: usize,
}

impl JsonlWriter {
    pub fn open(path: impl AsRef<Path>, max_bytes: Option<u64>) -> Result<Self> {
        Self::open_with_rotation(path, max_bytes, 0)
    }

    pub fn open_with_rotation(
        path: impl AsRef<Path>,
        max_bytes: Option<u64>,
        max_backups: usize,
    ) -> Result<Self> {
        let path = path.as_ref().to_owned();
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("failed to open output file {}", path.display()))?;
        let bytes_written = file.metadata()?.len();
        Ok(Self {
            path,
            file: Some(file),
            bytes_written,
            max_bytes,
            max_backups,
        })
    }

    pub fn write_line(&mut self, line: &str) -> Result<()> {
        let line = format!("{line}\n");
        if let Some(max_bytes) = self.max_bytes {
            if self.bytes_written > 0 && self.bytes_written + line.len() as u64 > max_bytes {
                self.rotate_or_truncate()?;
            }
        }
        self.file
            .as_mut()
            .expect("JSONL writer file must be open")
            .write_all(line.as_bytes())?;
        self.file
            .as_mut()
            .expect("JSONL writer file must be open")
            .flush()?;
        self.bytes_written += line.len() as u64;
        Ok(())
    }

    fn rotate_or_truncate(&mut self) -> Result<()> {
        let file = self.file.take().expect("JSONL writer file must be open");
        file.sync_all()?;
        drop(file);

        if self.max_backups > 0 {
            for index in (1..=self.max_backups).rev() {
                let source = backup_path(&self.path, index);
                if index == self.max_backups {
                    if source.exists() {
                        fs::remove_file(&source)?;
                    }
                } else if source.exists() {
                    fs::rename(&source, backup_path(&self.path, index + 1))?;
                }
            }
            fs::rename(&self.path, backup_path(&self.path, 1))?;
        }

        self.file = Some(
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&self.path)?,
        );
        self.bytes_written = 0;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn backup_path(path: &Path, index: usize) -> PathBuf {
    PathBuf::from(format!("{}.{}", path.display(), index))
}

pub fn read_jsonl_with_backups<T: DeserializeOwned>(
    path: impl AsRef<Path>,
    max_backups: usize,
) -> Result<Vec<T>> {
    let path = path.as_ref();
    let mut records = Vec::new();
    for index in (1..=max_backups).rev() {
        let backup = backup_path(path, index);
        if backup.exists() {
            records.extend(read_jsonl(&backup)?);
        }
    }
    records.extend(read_jsonl(path)?);
    Ok(records)
}

pub fn read_jsonl<T: DeserializeOwned>(path: impl AsRef<Path>) -> Result<Vec<T>> {
    let path = path.as_ref();
    let file = File::open(path)
        .with_context(|| format!("failed to open input file {}", path.display()))?;
    let mut records = Vec::new();
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line?;
        let line = line.strip_prefix('\u{feff}').unwrap_or(&line);
        if line.trim().is_empty() {
            continue;
        }
        let record = serde_json::from_str(line)
            .with_context(|| format!("failed to parse JSONL line {}", index + 1))?;
        records.push(record);
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::{read_jsonl, read_jsonl_with_backups, JsonlWriter};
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

    fn remove_files(path: &std::path::Path) {
        let _ = fs::remove_file(path);
        let _ = fs::remove_file(format!("{}.1", path.display()));
        let _ = fs::remove_file(format!("{}.2", path.display()));
    }

    #[test]
    fn reads_jsonl_records() {
        let path = temp_path();
        let mut writer = JsonlWriter::open(&path, None).unwrap();
        writer.write_line(r#"{"value": 7}"#).unwrap();
        drop(writer);
        let records: Vec<Record> = read_jsonl(&path).unwrap();
        assert_eq!(records, vec![Record { value: 7 }]);
        remove_files(&path);
    }

    #[test]
    fn reads_jsonl_with_utf8_bom() {
        let path = temp_path();
        fs::write(&path, b"\xEF\xBB\xBF{\"value\": 7}\n").unwrap();
        let records: Vec<Record> = read_jsonl(&path).unwrap();
        assert_eq!(records, vec![Record { value: 7 }]);
        remove_files(&path);
    }

    #[test]
    fn reads_rotated_jsonl_backups() {
        let path = temp_path();
        let mut writer = JsonlWriter::open_with_rotation(&path, Some(8), 1).unwrap();
        writer.write_line(r#"{"value": 1}"#).unwrap();
        writer.write_line(r#"{"value": 2}"#).unwrap();
        drop(writer);
        let records: Vec<Record> = read_jsonl_with_backups(&path, 1).unwrap();
        assert_eq!(records, vec![Record { value: 1 }, Record { value: 2 }]);
        remove_files(&path);
    }

    #[test]
    fn writes_jsonl_and_enforces_limit() {
        let path = temp_path();
        let mut writer = JsonlWriter::open(&path, Some(12)).unwrap();
        writer.write_line("1234567890").unwrap();
        writer.write_line("next").unwrap();
        drop(writer);
        assert_eq!(fs::read_to_string(&path).unwrap(), "next\n");
        remove_files(&path);
    }

    #[test]
    fn rotates_jsonl_backups() {
        let path = temp_path();
        let mut writer = JsonlWriter::open_with_rotation(&path, Some(8), 2).unwrap();
        writer.write_line("first").unwrap();
        writer.write_line("second").unwrap();
        writer.write_line("third").unwrap();
        drop(writer);
        assert_eq!(fs::read_to_string(&path).unwrap(), "third\n");
        assert_eq!(
            fs::read_to_string(format!("{}.1", path.display())).unwrap(),
            "second\n"
        );
        assert_eq!(
            fs::read_to_string(format!("{}.2", path.display())).unwrap(),
            "first\n"
        );
        remove_files(&path);
    }
}
