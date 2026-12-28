//! Deletes hourly TSV files once all their data is over a year old.

use std::{fs, io, path::Path, path::PathBuf};

use jiff::{SignedDuration, Timestamp, civil, tz::TimeZone};

use crate::tsv_writer;

const HOUR: SignedDuration = SignedDuration::from_hours(1);
const MAX_AGE: SignedDuration = SignedDuration::from_hours(365 * 24);

/// Deletes expired files below `data_dir`, plus the date folders that leaves empty.
///
/// Age comes from the file name, so it is the age of the data, not of the file.
pub fn delete_expired(data_dir: &Path, now: Timestamp) -> io::Result<()> {
    let cutoff = now - MAX_AGE;
    for (path, hour) in hourly_files(data_dir)? {
        if hour + HOUR <= cutoff {
            fs::remove_file(&path)?;
            println!("Deleted expired {}", path.display());
            remove_empty_date_folders(&path);
        }
    }
    Ok(())
}

/// The files the TSV writer created, each with the start of the hour it covers.
fn hourly_files(data_dir: &Path) -> io::Result<Vec<(PathBuf, Timestamp)>> {
    let mut files = Vec::new();
    let mut folders = vec![data_dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                folders.push(path);
            } else if let Some(hour) = hour_of(data_dir, &path) {
                files.push((path, hour));
            }
        }
    }
    Ok(files)
}

/// The hour a file covers, or `None` unless it is exactly where the TSV writer puts that hour.
/// This keeps the cleanup away from anything else in the data dir.
fn hour_of(data_dir: &Path, path: &Path) -> Option<Timestamp> {
    let name = path.file_name()?.to_str()?;
    let hour = civil::DateTime::strptime("%Y-%m-%dT%H", name.strip_suffix("Z.tsv")?)
        .ok()?
        .to_zoned(TimeZone::UTC)
        .ok()?
        .timestamp();
    (tsv_writer::path_for_hour(data_dir, hour) == path).then_some(hour)
}

/// Removes the day, month and year folder of a deleted file, as far as they are empty.
fn remove_empty_date_folders(file: &Path) {
    for folder in file.ancestors().skip(1).take(3) {
        // `remove_dir` refuses folders that still have content, which is where to stop.
        if fs::remove_dir(folder).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-28T13:30:00Z";

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(test: &str) -> Self {
            let name = format!("plain-metrics-retention-{test}-{}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn add(&self, file: &str) -> PathBuf {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().expect("has parent")).expect("create parent");
            fs::write(&path, "cpu\t1\t0\n").expect("write file");
            path
        }

        fn delete_expired(&self) {
            delete_expired(&self.0, NOW.parse().expect("valid now")).expect("cleanup works");
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn deletes_only_files_whose_whole_hour_is_over_a_year_old() {
        let dir = TempDir::new("boundary");
        let expired = dir.add("2025/12/28/2025-12-28T12Z.tsv");
        let partly_expired = dir.add("2025/12/28/2025-12-28T13Z.tsv");
        let recent = dir.add("2026/12/28/2026-12-28T13Z.tsv");

        dir.delete_expired();

        assert!(!expired.exists());
        assert!(partly_expired.exists());
        assert!(recent.exists());
    }

    #[test]
    fn removes_date_folders_it_empties_but_keeps_the_data_dir() {
        let dir = TempDir::new("folders");
        dir.add("2024/01/01/2024-01-01T00Z.tsv");
        dir.add("2024/02/01/2024-02-01T00Z.tsv");
        let other = dir.add("2024/02/notes.txt");

        dir.delete_expired();

        assert!(!dir.0.join("2024/01").exists());
        assert!(!dir.0.join("2024/02/01").exists());
        assert!(other.exists());

        fs::remove_file(other).expect("remove other file");
        dir.add("2024/02/01/2024-02-01T00Z.tsv");
        dir.delete_expired();

        assert!(!dir.0.join("2024").exists());
        assert!(dir.0.exists());
    }

    #[test]
    fn keeps_files_the_server_did_not_write() {
        let dir = TempDir::new("foreign");
        let files = [
            "2020-01-01T00Z.tsv",
            "2020/01/01/notes.tsv",
            "2020/01/01/2020-01-01T00Z.tsv.bak",
            "2020/01/02/2020-01-01T00Z.tsv",
            "backup/2020/01/01/2020-01-01T00Z.tsv",
        ]
        .map(|file| dir.add(file));

        dir.delete_expired();

        for file in files {
            assert!(file.exists(), "{}", file.display());
        }
    }
}
