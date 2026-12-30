//! Read-only installation budgets, before HTTP, directory creation or partial cleanup.
use super::{valid, Artifact};
use crate::i18n::trf;
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

// Unknown lengths get a minimum working reserve, never a purported complete estimate.
// A response's length is checked again before writing; chunked streams renew this reserve.
pub(super) const UNKNOWN_BYTES: u64 = 32 * 1024 * 1024;
pub(super) const STREAM_CHECK_BYTES: u64 = UNKNOWN_BYTES / 2;
type Availability = dyn Fn(&Path) -> io::Result<u64> + Send + Sync;

#[derive(Clone)]
pub(super) struct Check {
    available: Arc<Availability>,
}

impl Default for Check {
    fn default() -> Self {
        Self {
            available: Arc::new(|path| fs4::available_space(path)),
        }
    }
}

fn inspection(path: &Path, details: impl std::fmt::Display) -> String {
    trf(
        "Could not check installation storage at {path}: {details}. Choose a writable drive and retry.",
        &[
            ("path", &path.display().to_string()),
            ("details", &details.to_string()),
        ],
    )
}

fn overflow() -> String {
    trf(
        "The installation storage estimate is too large. Check the download metadata and retry.",
        &[],
    )
}

/// Resolve only existing parents. A replacement belongs to its parent's filesystem,
/// even if the old destination itself is a symlink. No missing directory is created.
fn destination(path: &Path) -> io::Result<(PathBuf, PathBuf)> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let name = absolute
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let parent = absolute
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut ancestor = parent;
    loop {
        match std::fs::metadata(ancestor) {
            Ok(metadata) if metadata.is_dir() => break,
            Ok(_) => return Err(io::Error::from(io::ErrorKind::NotADirectory)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                ancestor = ancestor.parent().ok_or(error)?;
            }
            Err(error) => return Err(error),
        }
    }
    let existing = ancestor.canonicalize()?;
    let mut resolved = existing.clone();
    for component in parent
        .strip_prefix(ancestor)
        .map_err(io::Error::other)?
        .components()
    {
        match component {
            Component::Normal(name) => resolved.push(name),
            Component::CurDir => {}
            Component::ParentDir if resolved.pop() => {}
            _ => return Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }
    }
    resolved.push(name);
    Ok((resolved, existing))
}

fn identity(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let mut key = path.as_os_str().to_os_string();
        key.make_ascii_lowercase();
        PathBuf::from(key)
    }
    #[cfg(not(windows))]
    path.to_path_buf()
}

impl Check {
    #[cfg(test)]
    pub(super) fn with_available(
        available: impl Fn(&Path) -> io::Result<u64> + Send + Sync + 'static,
    ) -> Self {
        Self {
            available: Arc::new(available),
        }
    }

    pub(super) async fn artifacts(&self, artifacts: &[Artifact]) -> Result<(), String> {
        let mut unique: HashMap<PathBuf, (Artifact, PathBuf)> = HashMap::new();
        for artifact in artifacts {
            let (path, ancestor) =
                destination(&artifact.path).map_err(|e| inspection(&artifact.path, e))?;
            let key = identity(&path);
            if let Some((kept, _)) = unique.get_mut(&key) {
                if !kept.sha1.eq_ignore_ascii_case(&artifact.sha1)
                    || kept.size.zip(artifact.size).is_some_and(|(a, b)| a != b)
                {
                    return Err(trf(
                        "Conflicting installation files target {path}. Check the download metadata and retry.",
                        &[("path", &path.display().to_string())],
                    ));
                }
                kept.size = kept.size.or(artifact.size);
            } else {
                let mut artifact = artifact.clone();
                artifact.path = path;
                unique.insert(key, (artifact, ancestor));
            }
        }
        let mut bytes = 0u64;
        let mut targets = BTreeSet::new();
        for (artifact, ancestor) in unique.values() {
            if valid(artifact, &artifact.path, 64 * 1024)
                .await
                .map_err(|e| inspection(&artifact.path, e.message))?
            {
                continue;
            }
            // Existing damaged files/partials are already charged against available
            // space by the OS. The new atomic replacement needs its full allocation.
            bytes = bytes
                .checked_add(artifact.size.unwrap_or(UNKNOWN_BYTES))
                .ok_or_else(overflow)?;
            targets.insert(ancestor.clone());
        }
        if targets.is_empty() {
            return Ok(());
        }
        // Compare the global total at EVERY actual target ancestor. This deliberately
        // over-reserves for split volumes, rather than undercounting same-volume dirs.
        for target in targets {
            self.available_at(&target, bytes)?;
        }
        Ok(())
    }

    pub(super) fn remaining(&self, path: &Path, bytes: u64) -> Result<(), String> {
        let (_, ancestor) = destination(path).map_err(|e| inspection(path, e))?;
        self.available_at(&ancestor, bytes)
    }

    fn available_at(&self, ancestor: &Path, bytes: u64) -> Result<(), String> {
        let headroom = (bytes / 20).clamp(16 * 1024 * 1024, 256 * 1024 * 1024);
        let required = bytes.checked_add(headroom).ok_or_else(overflow)?;
        let available = (self.available)(ancestor).map_err(|e| inspection(ancestor, e))?;
        if available < required {
            return Err(trf(
                "Installation needs at least {required} bytes free at {path}; {available} bytes are available. Free space or choose another drive.",
                &[
                    ("required", &required.to_string()),
                    ("path", &ancestor.display().to_string()),
                    ("available", &available.to_string()),
                ],
            ));
        }
        Ok(())
    }
}
