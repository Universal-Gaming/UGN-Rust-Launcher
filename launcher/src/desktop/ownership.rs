//! Only unchanged files recorded by this UGN installation may be replaced or removed.
use super::{files, GAME_ENTRY, LAUNCHER_ENTRY};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

const RECORD: &str = "ugn-rust-launcher/desktop-owned.json";
const MAX_FILE: u64 = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    schema: u32,
    files: BTreeMap<String, String>,
}

fn refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        crate::i18n::tr("Desktop entry ownership could not be verified").to_string(),
    )
}

fn guarded(data: &Path, path: &Path) -> io::Result<()> {
    if !path.starts_with(data) {
        return Err(refused());
    }
    for item in path.ancestors().take_while(|p| p.starts_with(data)) {
        match fs::symlink_metadata(item) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(refused());
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if metadata.file_attributes() & 0x400 != 0 {
                        return Err(refused());
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn read(data: &Path, path: &Path) -> io::Result<Option<Vec<u8>>> {
    guarded(data, path)?;
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && metadata.len() <= MAX_FILE => {
            fs::read(path).map(Some)
        }
        Ok(_) => Err(refused()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn key(data: &Path, path: &Path) -> io::Result<String> {
    path.strip_prefix(data)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .map_err(|_| refused())
}

fn load(data: &Path) -> io::Result<Inventory> {
    let Some(bytes) = read(data, &data.join(RECORD))? else {
        return Ok(Inventory {
            schema: 1,
            files: BTreeMap::new(),
        });
    };
    let inventory: Inventory = serde_json::from_slice(&bytes).map_err(|_| refused())?;
    let allowed: BTreeMap<_, _> = files(data, Path::new(""))
        .into_iter()
        .map(|(path, _)| key(data, &path).map(|key| (key, ())))
        .collect::<io::Result<_>>()?;
    if inventory.schema != 1
        || inventory.files.len() > allowed.len()
        || inventory.files.iter().any(|(name, pin)| {
            !allowed.contains_key(name)
                || pin.len() != 64
                || !pin.bytes().all(|b| b.is_ascii_hexdigit())
        })
    {
        return Err(refused());
    }
    Ok(inventory)
}

fn matches(inventory: &Inventory, data: &Path, path: &Path, bytes: &[u8]) -> bool {
    key(data, path)
        .ok()
        .and_then(|name| inventory.files.get(&name))
        == Some(&hash(bytes))
}

fn write(data: &Path, path: &Path, bytes: &[u8], previous: Option<&[u8]>) -> io::Result<()> {
    guarded(data, path)?;
    fs::create_dir_all(path.parent().ok_or_else(refused)?)?;
    guarded(data, path)?;
    let mut temporary = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(refused)?)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    if read(data, path)?.as_deref() != previous {
        return Err(refused());
    }
    if previous.is_some() {
        temporary.persist(path).map_err(|e| e.error)?;
    } else {
        temporary.persist_noclobber(path).map_err(|e| e.error)?;
    }
    Ok(())
}

pub(super) fn owned_entry(data: &Path) -> io::Result<bool> {
    let inventory = load(data)?;
    let path = data.join("applications").join(LAUNCHER_ENTRY);
    Ok(read(data, &path)?.is_some_and(|bytes| matches(&inventory, data, &path, &bytes)))
}

pub(super) fn install(data: &Path, exe: &Path) -> io::Result<bool> {
    let mut inventory = load(data)?;
    let launcher = data.join("applications").join(LAUNCHER_ENTRY);
    if let Some(bytes) = read(data, &launcher)? {
        // A shared filename, a familiar product name, or even identical artwork
        // does not make another application's entry ours.
        if !matches(&inventory, data, &launcher, &bytes) {
            return Ok(false);
        }
    }
    // Refuse links and special files before publishing any entry or icon.
    let pending = files(data, exe)
        .into_iter()
        .map(|(path, bytes)| read(data, &path).map(|previous| (path, bytes, previous)))
        .collect::<io::Result<Vec<_>>>()?;
    let mut changed = false;
    for (path, bytes, previous) in pending {
        if previous
            .as_ref()
            .is_some_and(|old| !matches(&inventory, data, &path, old))
        {
            continue;
        }
        if previous.as_deref() != Some(bytes.as_slice()) {
            write(data, &path, &bytes, previous.as_deref())?;
            changed = true;
        }
        inventory.files.insert(key(data, &path)?, hash(&bytes));
    }
    if changed {
        let path = data.join(RECORD);
        let previous = read(data, &path)?;
        let bytes = serde_json::to_vec(&inventory).map_err(io::Error::other)?;
        write(data, &path, &bytes, previous.as_deref())?;
    }
    Ok(changed)
}

pub(super) fn remove(data: &Path) -> io::Result<()> {
    let inventory = load(data)?;
    let launcher = data.join("applications").join(LAUNCHER_ENTRY);
    if let Some(bytes) = read(data, &launcher)? {
        // A retargeted/custom menu may still refer to these icons. Preserve the
        // whole set when that menu no longer belongs to this installation.
        if !matches(&inventory, data, &launcher, &bytes) {
            return Ok(());
        }
    }
    let game = data.join("applications").join(GAME_ENTRY);
    let game_was_owned = inventory.files.contains_key(&key(data, &game)?);
    let keep_icons = game_was_owned
        && read(data, &game)?.is_some_and(|bytes| !matches(&inventory, data, &game, &bytes));
    for (path, _) in files(data, Path::new("")) {
        if keep_icons && path.starts_with(data.join("icons")) {
            continue;
        }
        if let Some(bytes) = read(data, &path)? {
            if matches(&inventory, data, &path, &bytes) {
                fs::remove_file(&path)?;
            }
        }
    }
    let record = data.join(RECORD);
    if read(data, &record)?.is_some() {
        fs::remove_file(record)?;
    }
    Ok(())
}
