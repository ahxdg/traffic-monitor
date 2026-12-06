use anyhow::{Context, Result};
use std::{
    fs::{File, OpenOptions},
    io::Write,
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

#[cfg(test)]
mod tests {
    use super::JsonlWriter;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn temp_path() -> std::path::PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("traffic-store-{suffix}.jsonl"))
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
