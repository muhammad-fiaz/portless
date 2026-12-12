//! Filesystem helpers.

use crate::common::Result;
use std::path::{Path, PathBuf};
use tokio::fs;

/// Async wrapper around `tokio::fs::write` with parent directory creation.
pub async fn write(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    fs::write(path, data).await?;
    Ok(())
}

/// Async wrapper around `tokio::fs::read`.
pub async fn read(path: impl AsRef<Path>) -> Result<Vec<u8>> {
    Ok(fs::read(path).await?)
}

/// Read a file to a String (UTF-8).
pub async fn read_string(path: impl AsRef<Path>) -> Result<String> {
    let bytes = read(path).await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Write a string atomically: write to temp file, then rename.
///
/// On Windows a concurrent reader or writer can briefly hold the destination
/// open, which makes the rename fail with access denied. Retry briefly, then
/// fall back to an in-place write so callers still make progress.
pub async fn write_atomic(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    let path = path.as_ref();
    let bytes = data.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut tmp = tempfile::Builder::new()
        .prefix(".portless.")
        .suffix(".tmp")
        .tempfile_in(parent)?;
    fs::write(tmp.path(), bytes).await?;

    let mut delay_ms = 10u64;
    for attempt in 0..8 {
        match tmp.persist(path) {
            Ok(_) => return Ok(()),
            Err(err) if attempt < 7 => {
                tmp = err.file;
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                delay_ms = (delay_ms * 2).min(160);
            }
            Err(err) => {
                tracing::debug!("atomic rename failed after retries, writing in place: {err}");
                fs::write(path, bytes).await?;
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Ensure a directory exists, creating it if needed.
pub async fn ensure_dir(path: impl AsRef<Path>) -> Result<PathBuf> {
    let path = path.as_ref().to_path_buf();
    fs::create_dir_all(&path).await?;
    Ok(path)
}

/// Remove a file if it exists, ignoring `NotFound`.
pub async fn remove_if_exists(path: impl AsRef<Path>) -> Result<()> {
    match fs::remove_file(path.as_ref()).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Returns true if the path exists and is a file.
pub async fn is_file(path: impl AsRef<Path>) -> bool {
    fs::metadata(path.as_ref())
        .await
        .map(|m| m.is_file())
        .unwrap_or(false)
}

/// Returns true if the path exists and is a directory.
pub async fn is_dir(path: impl AsRef<Path>) -> bool {
    fs::metadata(path.as_ref())
        .await
        .map(|m| m.is_dir())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn write_atomic_overwrites_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        write_atomic(&path, b"first").await.unwrap();
        write_atomic(&path, b"second").await.unwrap();
        assert_eq!(tokio::fs::read(&path).await.unwrap(), b"second");
    }
}
