// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! Writing files so that a failed attempt never harms what was there, and explaining failures.

use anyhow::{Context, Result};
use std::{io::Write, path::Path};

/// Say that a file is gone, if that is what is wrong with it.
pub(crate) fn missing(path: &Path) -> Option<String> {
    if path.exists() {
        return None;
    }
    let name = path.file_name().unwrap_or(path.as_os_str());
    Some(format!(
        "Cannot find {}. It was moved, or its drive is not connected.",
        name.to_string_lossy()
    ))
}

/// Explain why something with a file failed better than the system does.
pub(crate) fn explained<T>(path: &Path, result: Result<T>) -> Result<T> {
    result.map_err(|error| missing(path).map_or(error, anyhow::Error::msg))
}

/// Publish a fully written sibling file, so a failed operation never truncates its destination.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = temporary.as_file().set_permissions(meta.permissions());
    }
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary
        .persist(path)
        .map_err(|error| error.error)
        .with_context(|| format!("Could not save {}", path.display()))?;
    Ok(())
}
