//! App-private file helpers shared by JNI staging and original host fixtures.
use crate::preparation_manifest::relative;
use horizon_prepare::CancellationToken;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

pub(crate) fn check(token: &CancellationToken) -> Result<(), String> {
    if token.is_cancelled() {
        Err("Preparation canceled".into())
    } else {
        Ok(())
    }
}

pub(crate) fn private_path(root: &Path, name: &str, parents: bool) -> Result<PathBuf, String> {
    if !relative(name) || std::fs::canonicalize(root).ok().as_deref() != Some(root) {
        return Err("Unsafe preparation root/path".into());
    }
    let path = root.join(name);
    let parent = path.parent().ok_or("Preparation path has no parent")?;
    let relative_parent = parent
        .strip_prefix(root)
        .map_err(|_| "Preparation parent escaped")?;
    let mut current = root.to_path_buf();
    for part in relative_parent.components() {
        current.push(part);
        if !current.exists() && parents {
            std::fs::create_dir(&current).map_err(|_| "Preparation directory unavailable")?;
        }
        if !current.is_dir()
            || std::fs::canonicalize(&current).ok().as_deref() != Some(current.as_path())
        {
            return Err("Linked preparation directory refused".into());
        }
    }
    if std::fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err("Linked preparation file refused".into());
    }
    Ok(path)
}

pub(crate) fn digest(path: &Path, token: &CancellationToken) -> Result<(String, u64), String> {
    let mut input = std::fs::File::open(path).map_err(|_| "Preparation file unavailable")?;
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut block = [0; 64 * 1024];
    loop {
        check(token)?;
        let n = input
            .read(&mut block)
            .map_err(|_| "Preparation file unreadable")?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hash.update(&block[..n]);
    }
    Ok((format!("{:x}", hash.finalize()), total))
}

pub(crate) struct Runtime {
    pub root: PathBuf,
    pub cache: PathBuf,
    pub empty_minecraft: PathBuf,
    pub embedded: Option<horizon_prepare::java::EmbeddedRuntime>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_cache_paths_stay_inside_root_and_canceled_reads_stop() {
        let directory = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(directory.path()).unwrap();
        assert!(private_path(&root, "../outside", true).is_err());
        let file = private_path(&root, "original/data.fixture", true).unwrap();
        std::fs::write(&file, b"original bounded file fixture").unwrap();
        let token = CancellationToken::new();
        assert_eq!(digest(&file, &token).unwrap().1, 29);
        token.cancel();
        assert!(digest(&file, &token).unwrap_err().contains("canceled"));
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"original bounded file fixture"
        );
    }
}
