//! Read-only access to the launcher's existing private Minecraft ownership cache.
//! No public account-list field, environment switch or newly supplied session proves ownership.
use crate::{Identity, normalize_uuid, valid_name};
use serde::Deserialize;
use std::{fmt, path::PathBuf};

const SERVICE: &str = "us.universalgaming.ugn-worlds.launcher";
const MAX_SECRET: usize = 64 * 1024;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
const MAX_FILE: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheError {
    Unavailable,
    Malformed,
}

impl fmt::Display for CacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "The private account cache is unavailable.",
            Self::Malformed => "The private account cache is damaged.",
        })
    }
}
impl std::error::Error for CacheError {}

/// Ownership is already established by the private record. An old public name is display
/// metadata only, and cannot change the private UUID or authorize another account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedOwner {
    pub uuid: String,
    pub name: Option<String>,
}

impl CachedOwner {
    pub fn identity(&self, legacy_display_name: &str) -> Identity {
        Identity {
            uuid: self.uuid.clone(),
            name: self
                .name
                .as_deref()
                .filter(|n| valid_name(n))
                .or_else(|| valid_name(legacy_display_name).then_some(legacy_display_name))
                .unwrap_or("Player")
                .to_owned(),
        }
    }
}

#[derive(Deserialize)]
struct Record {
    minecraft_token: String,
    // Same legacy private-schema rule as account::Secrets: sign-in already required ownership
    // before this remembered field existed. This default never applies to a public session.
    #[serde(default = "owned_at_sign_in")]
    owns: bool,
    #[serde(default)]
    sign_in_required: bool,
    #[serde(default)]
    verified_profile: Option<Identity>,
}
fn owned_at_sign_in() -> bool {
    true
}

/// Validate a record read through the existing private SecretStore. The caller supplies the
/// actual store key, not an ownership flag from accounts.json or the handoff.
pub fn identity_from_secret(
    expected_uuid: &str,
    access_token: &str,
    secret: &str,
) -> Result<Option<CachedOwner>, CacheError> {
    let uuid = normalize_uuid(expected_uuid).ok_or(CacheError::Malformed)?;
    if secret.len() > MAX_SECRET || access_token.is_empty() || access_token.len() > MAX_SECRET {
        return Err(CacheError::Malformed);
    }
    let record: Record = serde_json::from_str(secret).map_err(|_| CacheError::Malformed)?;
    if !record.owns || record.sign_in_required || record.minecraft_token != access_token {
        return Ok(None);
    }
    let name = match record.verified_profile {
        Some(profile) => {
            if normalize_uuid(&profile.uuid).as_deref() != Some(uuid.as_str())
                || !valid_name(&profile.name)
            {
                return Err(CacheError::Malformed);
            }
            Some(profile.name)
        }
        None => None,
    };
    Ok(Some(CachedOwner { uuid, name }))
}

fn data_dir() -> PathBuf {
    std::env::var_os("HORIZON_LAUNCHER_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::data_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("ugn-worlds-launcher")
        })
}

/// Only call after the official online verifier reports a genuinely transient outage.
/// Merely possessing a token or a public session file cannot create this private cache proof.
pub fn cached_owner(
    expected_uuid: &str,
    access_token: &str,
) -> Result<Option<CachedOwner>, CacheError> {
    if std::env::var_os("HORIZON_NO_KEYCHAIN").is_some() {
        return Ok(None);
    }
    let uuid = normalize_uuid(expected_uuid).ok_or(CacheError::Malformed)?;
    // Coordinate with an already-existing launcher operation lock; never create or migrate
    // credentials. Older stores without this advisory lock are still read atomically below.
    let lock_path = data_dir().join("account-session.lock");
    let _lock = match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_path)
    {
        Ok(file) => {
            file.try_lock().map_err(|_| CacheError::Unavailable)?;
            Some(file)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(CacheError::Unavailable),
    };
    let Some(secret) = read_secret(&uuid)? else {
        return Ok(None);
    };
    identity_from_secret(&uuid, access_token, &secret)
}

/// Record an authoritative native refusal only for the exact previously cached owner/token.
/// This can remove eligibility, never create it. A random invalid session cannot sign another
/// account out. The caller always refuses the current run, even if persistence fails here.
pub fn invalidate_matching_owner(uuid: &str, access_token: &str) -> Result<bool, CacheError> {
    if std::env::var_os("HORIZON_NO_KEYCHAIN").is_some() {
        return Ok(false);
    }
    let uuid = normalize_uuid(uuid).ok_or(CacheError::Malformed)?;
    let Some(before) = read_secret(&uuid)? else {
        return Ok(false);
    };
    if identity_from_secret(&uuid, access_token, &before)?.is_none() {
        return Ok(false);
    }
    // Create only an advisory lock after actual private proof matched, then re-read under it.
    // This is the same serialization boundary used by launcher sign-in/refresh/sign-out.
    let root = data_dir();
    std::fs::create_dir_all(&root).map_err(|_| CacheError::Unavailable)?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("account-session.lock"))
        .map_err(|_| CacheError::Unavailable)?;
    lock.try_lock().map_err(|_| CacheError::Unavailable)?;
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    let _keychain_lock = lock_file(&root.join("account-secrets.keychain.lock"))?;
    let Some(current) = read_secret(&uuid)? else {
        return Ok(false);
    };
    invalidate_record(
        &uuid,
        access_token,
        &current,
        |text| write_secret(&uuid, text),
        || delete_secret(&uuid),
    )
}

fn invalidate_record(
    uuid: &str,
    token: &str,
    current: &str,
    write: impl FnOnce(&str) -> Result<(), CacheError>,
    delete: impl FnOnce() -> Result<(), CacheError>,
) -> Result<bool, CacheError> {
    if identity_from_secret(uuid, token, current)?.is_none() {
        return Ok(false);
    }
    let mut value: serde_json::Value =
        serde_json::from_str(current).map_err(|_| CacheError::Malformed)?;
    let object = value.as_object_mut().ok_or(CacheError::Malformed)?;
    object.insert("owns".into(), false.into());
    object.insert("sign_in_required".into(), true.into());
    object.remove("verified_profile");
    let denied = serde_json::to_string(&value).map_err(|_| CacheError::Malformed)?;
    if denied.len() > MAX_SECRET || write(&denied).is_err() {
        delete()?;
    }
    Ok(true)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn keyring_delete(key: &str) -> Result<(), CacheError> {
    match keyring::Entry::new(SERVICE, key).and_then(|entry| entry.delete_credential()) {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err(CacheError::Unavailable),
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn delete_secret(uuid: &str) -> Result<(), CacheError> {
    // Once the base item is gone, no reader can assemble an ownership proof. Leftover chunks
    // are private fragments only; cleanup failure must not restore the deleted base item.
    keyring_delete(uuid)?;
    for n in 1..64 {
        let _ = keyring_delete(&format!("{uuid}.{n}"));
    }
    Ok(())
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn write_secret(uuid: &str, secret: &str) -> Result<(), CacheError> {
    #[cfg(windows)]
    {
        let mut rest = secret;
        let mut count = 0;
        while !rest.is_empty() {
            let mut cut = rest.len().min(1000);
            while !rest.is_char_boundary(cut) {
                cut -= 1;
            }
            let (piece, tail) = rest.split_at(cut);
            let key = if count == 0 {
                uuid.to_owned()
            } else {
                format!("{uuid}.{count}")
            };
            keyring::Entry::new(SERVICE, &key)
                .and_then(|e| e.set_password(piece))
                .map_err(|_| CacheError::Unavailable)?;
            rest = tail;
            count += 1;
        }
        for n in count..64 {
            keyring_delete(&format!("{uuid}.{n}"))?;
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        keyring::Entry::new(SERVICE, uuid)
            .and_then(|e| e.set_password(secret))
            .map_err(|_| CacheError::Unavailable)?;
        for n in 1..64 {
            keyring_delete(&format!("{uuid}.{n}"))?;
        }
        Ok(())
    }
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux",
    target_os = "freebsd"
)))]
fn write_secret(_: &str, _: &str) -> Result<(), CacheError> {
    Err(CacheError::Unavailable)
}
#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux",
    target_os = "freebsd"
)))]
fn delete_secret(_: &str) -> Result<(), CacheError> {
    Err(CacheError::Unavailable)
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn lock_file(path: &std::path::Path) -> Result<std::fs::File, CacheError> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(|_| CacheError::Unavailable)?;
    file.try_lock().map_err(|_| CacheError::Unavailable)?;
    Ok(file)
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn change_file_entry(uuid: &str, value: &str) -> Result<bool, CacheError> {
    let path = data_dir().join("account-secrets.json");
    let _file_lock = lock_file(&path.with_extension("lock"))?;
    let Some(mut records) = read_file_records(&path)? else {
        return Ok(false);
    };
    if !records.entries.contains_key(uuid) {
        return Ok(false);
    }
    records.entries.insert(uuid.into(), value.into());
    write_file_records(&path, records)?;
    Ok(true)
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn write_file_records(path: &std::path::Path, records: FileRecords) -> Result<(), CacheError> {
    use chacha20poly1305::{KeyInit, aead::Aead};
    use std::{io::Write, os::unix::fs::OpenOptionsExt};
    let json = serde_json::to_vec(&records.entries).map_err(|_| CacheError::Malformed)?;
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|_| CacheError::Unavailable)?;
    let sealed = chacha20poly1305::ChaCha20Poly1305::new(&records.key)
        .encrypt(&nonce.into(), json.as_slice())
        .map_err(|_| CacheError::Unavailable)?;
    let bytes = [records.prefix, nonce.as_slice(), sealed.as_slice()].concat();
    if bytes.len() as u64 > MAX_FILE {
        return Err(CacheError::Malformed);
    }
    let suffix: String = nonce.iter().map(|byte| format!("{byte:02x}")).collect();
    let temporary = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), suffix));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temporary)
            .map_err(|_| CacheError::Unavailable)?;
        file.write_all(&bytes)
            .map_err(|_| CacheError::Unavailable)?;
        file.sync_all().map_err(|_| CacheError::Unavailable)?;
        drop(file);
        std::fs::rename(&temporary, path).map_err(|_| CacheError::Unavailable)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn write_secret(uuid: &str, secret: &str) -> Result<(), CacheError> {
    if change_file_entry(uuid, secret)? {
        return Ok(());
    }
    futures_lite::future::block_on(async {
        let service = oo7::dbus::Service::new()
            .await
            .map_err(|_| CacheError::Unavailable)?;
        let keyring = oo7::Keyring::DBus(
            service
                .default_collection()
                .await
                .map_err(|_| CacheError::Unavailable)?,
        );
        let attributes = vec![("service", SERVICE), ("account", uuid)];
        keyring
            .create_item(
                "UGN Rust Launcher: Minecraft account",
                &attributes,
                secret.as_bytes(),
                true,
            )
            .await
            .map_err(|_| CacheError::Unavailable)
    })
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn delete_secret(uuid: &str) -> Result<(), CacheError> {
    // Layered sign-out uses this same empty-string tombstone: removing a file entry would
    // expose an older positive keyring copy again, whereas the tombstone masks it.
    if change_file_entry(uuid, "")? {
        return Ok(());
    }
    futures_lite::future::block_on(async {
        let service = oo7::dbus::Service::new()
            .await
            .map_err(|_| CacheError::Unavailable)?;
        let keyring = oo7::Keyring::DBus(
            service
                .default_collection()
                .await
                .map_err(|_| CacheError::Unavailable)?,
        );
        let attributes = vec![("service", SERVICE), ("account", uuid)];
        keyring
            .delete(&attributes)
            .await
            .map_err(|_| CacheError::Unavailable)
    })
}

#[cfg(any(target_os = "windows", target_os = "macos", test))]
fn join_pieces(
    key: &str,
    mut read: impl FnMut(&str) -> Result<Option<String>, CacheError>,
) -> Result<Option<String>, CacheError> {
    let Some(mut text) = read(key)? else {
        return Ok(None);
    };
    if text.len() > MAX_SECRET {
        return Err(CacheError::Malformed);
    }
    for n in 1..=64 {
        let Some(piece) = read(&format!("{key}.{n}"))? else {
            return Ok(Some(text));
        };
        if n == 64 || text.len().saturating_add(piece.len()) > MAX_SECRET {
            return Err(CacheError::Malformed);
        }
        text.push_str(&piece);
    }
    Err(CacheError::Malformed)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn read_secret(uuid: &str) -> Result<Option<String>, CacheError> {
    // These platforms' existing launcher store uses Credential Manager/Keychain only.
    // An account-secrets.json placed beside it is not an alternative ownership authority.
    join_pieces(uuid, |key| {
        match keyring::Entry::new(SERVICE, key).and_then(|entry| entry.get_password()) {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(CacheError::Unavailable),
        }
    })
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn read_secret(uuid: &str) -> Result<Option<String>, CacheError> {
    // Layered::get reads its private file first; a sign-out tombstone must mask the keyring.
    if let Some(record) = read_file(&data_dir().join("account-secrets.json"), uuid)? {
        return Ok((!record.is_empty()).then_some(record));
    }
    futures_lite::future::block_on(async {
        let service = oo7::dbus::Service::new()
            .await
            .map_err(|_| CacheError::Unavailable)?;
        let keyring = oo7::Keyring::DBus(
            service
                .default_collection()
                .await
                .map_err(|_| CacheError::Unavailable)?,
        );
        // Do not unlock or prompt from the game; failure to read is not an offline grant.
        let attributes = vec![("service", SERVICE), ("account", uuid)];
        let items = keyring
            .search_items(&attributes)
            .await
            .map_err(|_| CacheError::Unavailable)?;
        let Some(item) = items.into_iter().next() else {
            return Ok(None);
        };
        let secret = item.secret().await.map_err(|_| CacheError::Unavailable)?;
        if secret.len() > MAX_SECRET {
            return Err(CacheError::Malformed);
        }
        String::from_utf8(secret.to_vec())
            .map(Some)
            .map_err(|_| CacheError::Malformed)
    })
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux",
    target_os = "freebsd"
)))]
fn read_secret(_: &str) -> Result<Option<String>, CacheError> {
    Err(CacheError::Unavailable)
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn read_file(path: &std::path::Path, uuid: &str) -> Result<Option<String>, CacheError> {
    Ok(read_file_records(path)?.and_then(|mut records| records.entries.remove(uuid)))
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
struct FileRecords {
    entries: std::collections::BTreeMap<String, String>,
    key: chacha20poly1305::Key,
    prefix: &'static [u8],
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn read_file_records(path: &std::path::Path) -> Result<Option<FileRecords>, CacheError> {
    use chacha20poly1305::{KeyInit, aead::Aead};
    use sha2::Digest;
    use std::io::Read;
    let read_private = |path: &std::path::Path,
                        limit: u64|
     -> Result<Option<Vec<u8>>, CacheError> {
        let mut file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(CacheError::Unavailable),
        };
        let metadata = file.metadata().map_err(|_| CacheError::Unavailable)?;
        if !metadata.is_file() || metadata.len() > limit {
            return Err(CacheError::Malformed);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            // Existing FileStore writes mode 0600. Refuse a record another user can edit.
            if metadata.uid() != rustix::process::geteuid().as_raw() || metadata.mode() & 0o077 != 0
            {
                return Err(CacheError::Unavailable);
            }
        }
        let mut bytes = Vec::new();
        file.by_ref()
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CacheError::Unavailable)?;
        if bytes.len() as u64 > limit {
            return Err(CacheError::Malformed);
        }
        Ok(Some(bytes))
    };
    let Some(bytes) = read_private(path, MAX_FILE)? else {
        return Ok(None);
    };
    let mut hash = sha2::Sha256::new();
    let machine = ["/etc/machine-id", "/var/lib/dbus/machine-id", "/etc/hostid"]
        .iter()
        .find_map(|p| std::fs::read(p).ok())
        .map(|id| id.trim_ascii().to_vec());
    let (rest, prefix) = if let Some(rest) = bytes.strip_prefix(b"HZSECv2\n") {
        let key = read_private(&path.with_extension("key"), 32)?.ok_or(CacheError::Unavailable)?;
        if key.len() != 32 {
            return Err(CacheError::Malformed);
        }
        hash.update(b"horizon-launcher account-secrets v2");
        let machine = machine.unwrap_or_default();
        hash.update((machine.len() as u64).to_le_bytes());
        hash.update(machine);
        hash.update(key);
        (rest, b"HZSECv2\n".as_slice())
    } else if let Some(rest) = bytes.strip_prefix(b"HZSECv1\n") {
        hash.update(b"horizon-launcher account-secrets v1");
        if let Some(machine) = machine {
            hash.update(machine);
        }
        (rest, b"HZSECv1\n".as_slice())
    } else {
        return Err(CacheError::Malformed);
    };
    let Some((nonce, sealed)) = rest.split_at_checked(12) else {
        return Err(CacheError::Malformed);
    };
    let nonce: [u8; 12] = nonce.try_into().map_err(|_| CacheError::Malformed)?;
    let key = hash.finalize();
    let json = chacha20poly1305::ChaCha20Poly1305::new(&key)
        .decrypt(&nonce.into(), sealed)
        .map_err(|_| CacheError::Malformed)?;
    let entries = serde_json::from_slice(&json).map_err(|_| CacheError::Malformed)?;
    Ok(Some(FileRecords {
        entries,
        key,
        prefix,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    const UUID: &str = "069a79f444e94726a5befca90e38aaf5";
    fn record() -> serde_json::Value {
        serde_json::json!({"minecraft_token":"private-token", "owns":true, "sign_in_required":false})
    }
    #[test]
    fn authoritative_matching_denial_removes_only_that_private_eligibility() {
        use std::{cell::RefCell, collections::BTreeMap};
        const OTHER: &str = "11111111111111111111111111111111";
        let mut value = record();
        value["refresh_token"] = "keep-this-private-field".into();
        let original = value.to_string();
        let records = RefCell::new(BTreeMap::from([
            (UUID.to_owned(), original.clone()),
            (OTHER.to_owned(), original.clone()),
        ]));
        assert!(
            !invalidate_record(
                UUID,
                "fake-token",
                &original,
                |_| panic!("unrelated token wrote cache"),
                || panic!("unrelated token removed cache")
            )
            .unwrap()
        );
        assert_eq!(records.borrow()[UUID], original);
        assert!(
            invalidate_record(
                UUID,
                "private-token",
                &original,
                |text| {
                    records.borrow_mut().insert(UUID.into(), text.into());
                    Ok(())
                },
                || panic!("successful update must not delete")
            )
            .unwrap()
        );
        let after = records.borrow();
        assert!(
            identity_from_secret(UUID, "private-token", &after[UUID])
                .unwrap()
                .is_none(),
            "later outage cannot revive a successfully invalidated owner"
        );
        assert!(
            identity_from_secret(OTHER, "private-token", &after[OTHER])
                .unwrap()
                .is_some(),
            "another identity is unchanged"
        );
        let denied: serde_json::Value = serde_json::from_str(&after[UUID]).unwrap();
        assert_eq!(denied["refresh_token"], "keep-this-private-field");
        assert_eq!(denied["sign_in_required"], true);
    }
    #[test]
    fn refused_denial_write_deletes_only_matching_record_or_reports_failure() {
        use std::cell::RefCell;
        let original = record().to_string();
        let current = RefCell::new(Some(original.clone()));
        assert!(
            invalidate_record(
                UUID,
                "private-token",
                &original,
                |_| Err(CacheError::Unavailable),
                || {
                    current.borrow_mut().take();
                    Ok(())
                }
            )
            .unwrap()
        );
        assert!(current.borrow().is_none());
        assert_eq!(
            invalidate_record(
                UUID,
                "private-token",
                &original,
                |_| Err(CacheError::Unavailable),
                || Err(CacheError::Unavailable)
            ),
            Err(CacheError::Unavailable)
        );
        assert!(
            identity_from_secret(UUID, "private-token", &original)
                .unwrap()
                .is_some(),
            "both durable operations failing cannot promise cross-restart invalidation"
        );
    }
    #[test]
    fn cached_eligibility_requires_private_token_owner_and_matching_profile() {
        let mut value = record();
        let legacy = identity_from_secret(UUID, "private-token", &value.to_string())
            .unwrap()
            .unwrap();
        assert_eq!(
            legacy.identity("OldName"),
            Identity {
                uuid: UUID.into(),
                name: "OldName".into()
            }
        );
        assert_eq!(legacy.identity("invalid display name").name, "Player");
        assert_eq!(
            identity_from_secret(UUID, "another-token", &value.to_string()).unwrap(),
            None
        );
        value["sign_in_required"] = true.into();
        assert!(
            identity_from_secret(UUID, "private-token", &value.to_string())
                .unwrap()
                .is_none()
        );
        value["sign_in_required"] = false.into();
        value["owns"] = false.into();
        assert!(
            identity_from_secret(UUID, "private-token", &value.to_string())
                .unwrap()
                .is_none()
        );
        value["owns"] = true.into();
        value["verified_profile"] = serde_json::json!({"uuid":UUID,"name":"VerifiedName"});
        assert_eq!(
            identity_from_secret(UUID, "private-token", &value.to_string())
                .unwrap()
                .unwrap()
                .identity("ChangedName")
                .name,
            "VerifiedName"
        );
        value["verified_profile"]["uuid"] = "00000000000000000000000000000000".into();
        assert_eq!(
            identity_from_secret(UUID, "private-token", &value.to_string()),
            Err(CacheError::Malformed)
        );
        value.as_object_mut().unwrap().remove("owns");
        value.as_object_mut().unwrap().remove("verified_profile");
        assert!(
            identity_from_secret(UUID, "private-token", &value.to_string())
                .unwrap()
                .is_some()
        );
        assert!(
            identity_from_secret(UUID, "wrong-token", &value.to_string())
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn windows_chunks_are_complete_bounded_and_fail_closed() {
        let value = record().to_string();
        let split = value.len() / 2;
        let joined = join_pieces(UUID, |key| {
            Ok(if key == UUID {
                Some(value[..split].into())
            } else if key == format!("{UUID}.1") {
                Some(value[split..].into())
            } else {
                None
            })
        })
        .unwrap()
        .unwrap();
        assert!(
            identity_from_secret(UUID, "private-token", &joined)
                .unwrap()
                .is_some()
        );
        let partial = join_pieces(UUID, |key| Ok((key == UUID).then(|| value[..split].into())))
            .unwrap()
            .unwrap();
        assert_eq!(
            identity_from_secret(UUID, "private-token", &partial),
            Err(CacheError::Malformed)
        );
        assert_eq!(
            join_pieces(UUID, |_| Ok(Some("x".repeat(1024)))),
            Err(CacheError::Malformed)
        );
        assert_eq!(
            join_pieces(UUID, |_| Err(CacheError::Unavailable)),
            Err(CacheError::Unavailable)
        );
    }
}
