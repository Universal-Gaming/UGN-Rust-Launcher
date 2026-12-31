//! Standalone owner-gated official-input acquisition and embedded preparation.
use crate::official_inputs::{self, Download, DownloadKind, MetadataRequest};
use crate::preparation_files::{Runtime, check, private_path};
use horizon_prepare::CancellationToken;
use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;
use zeroize::Zeroize;

#[cfg(target_os = "android")]
pub(crate) const READY: i32 = 0;
pub(crate) const CANCELED: i32 = 1;
pub(crate) const OWNER_REQUIRED: i32 = 2;
#[cfg(target_os = "android")]
pub(crate) const RUNTIME_UNAVAILABLE: i32 = 3;
#[cfg(target_os = "android")]
pub(crate) const FAILED: i32 = 4;
pub(crate) const NETWORK_UNAVAILABLE: i32 = 5;
#[cfg(target_os = "android")]
pub(crate) const NO_SPACE: i32 = 6;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Session {
    name: String,
    uuid: String,
    access_token: String,
    user_type: String,
    xuid: Option<String>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.access_token.zeroize();
    }
}

pub(crate) fn authorize(bytes: &[u8], token: &CancellationToken) -> Result<(), i32> {
    authorize_with(bytes, token, ugn_auth::verify_online)
}

fn authorize_with(
    bytes: &[u8],
    token: &CancellationToken,
    verify: impl FnOnce(&str, &str) -> ugn_auth::OnlineOutcome,
) -> Result<(), i32> {
    check(token).map_err(|_| CANCELED)?;
    if bytes.is_empty() || bytes.len() > 24 * 1024 {
        return Err(OWNER_REQUIRED);
    }
    let session: Session = serde_json::from_slice(bytes).map_err(|_| OWNER_REQUIRED)?;
    if session.user_type != "msa"
        || !ugn_auth::valid_name(&session.name)
        || session.access_token.len() < 8
        || session.access_token.len() > 16 * 1024
        || session
            .access_token
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        || ugn_auth::normalize_uuid(&session.uuid)
            .is_none_or(|uuid| uuid.bytes().all(|b| b == b'0'))
        || session.xuid.as_ref().is_some_and(|value| {
            value.is_empty() || value.len() > 32 || !value.bytes().all(|b| b.is_ascii_digit())
        })
    {
        return Err(OWNER_REQUIRED);
    }
    // No offline-cache fallback and no bearer is ever passed to the CDN fetcher/JVM.
    let outcome = verify(&session.access_token, &session.uuid);
    check(token).map_err(|_| CANCELED)?;
    match outcome {
        ugn_auth::OnlineOutcome::Verified(identity)
            if ugn_auth::normalize_uuid(&session.uuid).as_deref()
                == Some(identity.uuid.as_str())
                && ugn_auth::valid_name(&identity.name) =>
        {
            Ok(())
        }
        ugn_auth::OnlineOutcome::Verified(_) => Err(OWNER_REQUIRED),
        ugn_auth::OnlineOutcome::Denied(_) => Err(OWNER_REQUIRED),
        ugn_auth::OnlineOutcome::Unavailable(_) => Err(NETWORK_UNAVAILABLE),
    }
}

fn cached(
    path: &Path,
    expected: &str,
    size: Option<u64>,
    token: &CancellationToken,
) -> Result<bool, String> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err("Input cache metadata unavailable".into()),
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("Input cache entry is not a regular file".into());
    }
    if size.is_some_and(|size| metadata.len() != size) {
        return Ok(false);
    }
    let mut file = std::fs::File::open(path).map_err(|_| "Input cache unreadable")?;
    let mut hash = Sha1::new();
    let mut block = [0; 64 * 1024];
    loop {
        check(token)?;
        let n = file
            .read(&mut block)
            .map_err(|_| "Input cache read failed")?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    Ok(format!("{:x}", hash.finalize()) == expected)
}

fn checkpoint(token: &CancellationToken, current: &dyn Fn() -> bool) -> Result<(), String> {
    check(token)?;
    if !current() {
        token.cancel();
        return Err("Selected preparation account changed".into());
    }
    Ok(())
}

fn fetch(
    agent: &ureq::Agent,
    root: &Path,
    descriptor: &Download,
    token: &CancellationToken,
    current: &dyn Fn() -> bool,
) -> Result<(), String> {
    checkpoint(token, current)?;
    let destination = private_path(root, &descriptor.relative_path, true)?;
    if cached(&destination, &descriptor.sha1, Some(descriptor.size), token)? {
        return Ok(());
    }
    checkpoint(token, current)?;
    let response = agent
        .get(&descriptor.url)
        .set("Accept-Encoding", "identity")
        .call()
        .map_err(|_| "Official input request failed")?;
    if response.status() != 200 {
        return Err("Official input service refused the request".into());
    }
    let mut reader = response.into_reader();
    install_response(&mut reader, &destination, descriptor, token)
}

fn install_response(
    reader: &mut dyn Read,
    destination: &Path,
    descriptor: &Download,
    token: &CancellationToken,
) -> Result<(), String> {
    check(token)?;
    let mut output =
        tempfile::NamedTempFile::new_in(destination.parent().ok_or("Input parent unavailable")?)
            .map_err(|_| "Input staging unavailable")?;
    let mut hash = Sha1::new();
    let mut total = 0u64;
    let mut block = [0; 64 * 1024];
    loop {
        check(token)?;
        let n = reader
            .read(&mut block)
            .map_err(|_| "Official input read failed")?;
        if n == 0 {
            break;
        }
        total = total
            .checked_add(n as u64)
            .ok_or("Official input size overflow")?;
        if total > descriptor.size {
            return Err("Official input exceeded its pinned size".into());
        }
        hash.update(&block[..n]);
        output
            .write_all(&block[..n])
            .map_err(|_| "Input staging write failed")?;
    }
    if total != descriptor.size || format!("{:x}", hash.finalize()) != descriptor.sha1 {
        return Err("Official input integrity check failed".into());
    }
    check(token)?;
    output
        .as_file()
        .sync_all()
        .map_err(|_| "Input sync failed")?;
    output
        .persist(destination)
        .map_err(|_| "Input publication failed")?;
    Ok(())
}

fn metadata(
    agent: &ureq::Agent,
    root: &Path,
    request: &MetadataRequest,
    token: &CancellationToken,
    current: &dyn Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let MetadataRequest {
        relative_path: path,
        url,
        sha1: sha,
        max_bytes: limit,
    } = request;
    let limit = *limit;
    let sha = sha.as_str();
    checkpoint(token, current)?;
    let destination = private_path(root, path, true)?;
    match std::fs::symlink_metadata(&destination) {
        Ok(value) if value.len() > limit as u64 => {
            return Err("Metadata cache exceeds its bound".into());
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("Metadata cache unavailable".into()),
    }
    if cached(&destination, sha, None, token)? {
        let mut bytes = Vec::new();
        std::fs::File::open(&destination)
            .map_err(|_| "Metadata cache unavailable")?
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Metadata cache read failed")?;
        if bytes.is_empty() || bytes.len() > limit || format!("{:x}", Sha1::digest(&bytes)) != sha {
            return Err("Metadata cache changed during read".into());
        }
        return Ok(bytes);
    }
    checkpoint(token, current)?;
    let response = agent
        .get(url)
        .set("Accept-Encoding", "identity")
        .call()
        .map_err(|_| "Official metadata unavailable")?;
    if response.status() != 200 {
        return Err("Official metadata request refused".into());
    }
    let mut bytes = Vec::new();
    let mut reader = response.into_reader().take(limit as u64 + 1);
    let mut block = [0; 64 * 1024];
    loop {
        check(token)?;
        let n = reader
            .read(&mut block)
            .map_err(|_| "Official metadata read failed")?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&block[..n]);
    }
    if bytes.is_empty() || bytes.len() > limit || format!("{:x}", Sha1::digest(&bytes)) != sha {
        return Err("Official metadata integrity check failed".into());
    }
    let mut output =
        tempfile::NamedTempFile::new_in(destination.parent().ok_or("Metadata parent unavailable")?)
            .map_err(|_| "Metadata staging unavailable")?;
    output
        .write_all(&bytes)
        .map_err(|_| "Metadata staging write failed")?;
    output
        .as_file()
        .sync_all()
        .map_err(|_| "Metadata sync failed")?;
    check(token)?;
    output
        .persist(destination)
        .map_err(|_| "Metadata publication failed")?;
    Ok(bytes)
}

pub(crate) fn prepare(
    runtime: &Runtime,
    stage: &Path,
    token: &CancellationToken,
    current: &dyn Fn() -> bool,
    progress: &dyn Fn(i32, i64, i64),
) -> Result<(), String> {
    checkpoint(token, current)?;
    if runtime.embedded.is_none() {
        return Err("Verified embedded runtime unavailable".into());
    }
    if std::fs::read_dir(&runtime.empty_minecraft)
        .map_err(|_| "Private empty game directory unavailable")?
        .next()
        .is_some()
    {
        return Err("Preparation must not discover an ambient game install".into());
    }
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(10))
        .timeout_write(Duration::from_secs(10))
        .build();
    progress(1, 0, 0);
    let request = official_inputs::manifest_request()?;
    let manifest = metadata(&agent, &runtime.cache, &request, token, current)?;
    let plan = official_inputs::plan_manifest(&manifest)?;
    let descriptor = plan.asset_index();
    fetch(&agent, &runtime.cache, descriptor, token, current)?;
    let index = std::fs::read(private_path(
        &runtime.cache,
        &descriptor.relative_path,
        false,
    )?)
    .map_err(|_| "Verified asset index unavailable")?;
    let plan = plan.finish(&index)?;
    let count = plan.downloads.len() as i64;
    for (i, descriptor) in plan.downloads.iter().enumerate() {
        fetch(&agent, &runtime.cache, descriptor, token, current)?;
        progress(1, i as i64 + 1, count);
    }
    let inputs = horizon_prepare::artifacts::Inputs {
        version_json: Some(private_path(
            &runtime.cache,
            &plan.inputs.version_json,
            false,
        )?),
        client_jar: Some(private_path(
            &runtime.cache,
            &plan.inputs.client_jar,
            false,
        )?),
        libraries_dir: Some(runtime.cache.join(&plan.inputs.libraries_dir)),
        assets_dir: Some(runtime.cache.join(&plan.inputs.assets_dir)),
        prism_dir: None,
    };
    let options = horizon_prepare::Options {
        root: runtime.root.clone(),
        import: true,
        minecraft_dir: Some(runtime.empty_minecraft.clone()),
        server_jar: Some(private_path(
            &runtime.cache,
            &plan.inputs.server_jar,
            false,
        )?),
        java_home: None,
        embedded_runtime: runtime.embedded.clone(),
        cancellation: Some(token.clone()),
        inputs: inputs.clone(),
        output: Some(stage.to_path_buf()),
    };
    progress(2, 0, 10_000);
    checkpoint(token, current)?;
    horizon_prepare::prepare_with_progress(&options, &|_| {}, &|fraction| {
        if fraction.is_finite() {
            progress(2, (fraction.clamp(0.0, 1.0) * 10_000.0) as i64, 10_000);
        }
    })?;
    for kind in ["fonts", "panorama", "languages", "packs"] {
        checkpoint(token, current)?;
        horizon_prepare::add_assets_with_cancellation(
            kind,
            &runtime.root,
            Some(stage),
            Some(&runtime.empty_minecraft),
            &inputs,
            &|_| {},
            Some(token),
        )?;
    }
    // The registry JSON is metadata, not sound/music audio. Copy only this exact
    // verified index object; never invoke the broad sounds import/download path.
    let index: serde_json::Value =
        serde_json::from_slice(&index).map_err(|_| "Verified asset index invalid")?;
    let hash = index["objects"]["minecraft/sounds.json"]["hash"]
        .as_str()
        .ok_or("Required sound registry metadata missing")?;
    let relative = format!(
        "assets/objects/{}/{hash}",
        hash.get(..2).ok_or("Invalid registry metadata hash")?
    );
    let descriptor = plan
        .downloads
        .iter()
        .find(|item| item.kind == DownloadKind::AssetObject && item.relative_path == relative)
        .ok_or("Sound registry metadata was not in the closed safe plan")?;
    let source = private_path(&runtime.cache, &relative, false)?;
    if !cached(&source, &descriptor.sha1, Some(descriptor.size), token)? {
        return Err("Registry metadata integrity changed".into());
    }
    let destination = private_path(stage, "assets/minecraft/sounds.json", true)?;
    horizon_prepare::clone_or_copy(&source, &destination).map_err(|error| error.to_string())?;
    checkpoint(token, current)?;
    progress(3, 0, 1);
    if !horizon_prepare::check(&runtime.root, stage)?.is_empty() {
        return Err("Prepared resource integrity check failed".into());
    }
    progress(3, 1, 1);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_or_canceled_sessions_never_reach_the_official_verifier() {
        let token = CancellationToken::new();
        for bytes in [b"{}".as_slice(), br#"{"name":"Fixture","uuid":"00000000000000000000000000000000","access_token":"original_fixture","user_type":"msa"}"#,
            br#"{"name":"Fixture","uuid":"1234567890abcdef1234567890abcdef","access_token":"original_fixture","user_type":"msa","owns":true}"#] {
            assert_eq!(authorize_with(bytes, &token, |_, _| panic!("Invalid input contacted ownership service")), Err(OWNER_REQUIRED));
        }
        token.cancel();
        assert_eq!(authorize(b"{}", &token), Err(CANCELED));
        assert_eq!(
            authorize_with(b"{}", &token, |_, _| panic!(
                "Canceled input contacted service"
            )),
            Err(CANCELED)
        );
    }

    #[test]
    fn authoritative_denial_and_service_outage_never_allow_acquisition() {
        let session = br#"{"name":"Fixture","uuid":"1234567890abcdef1234567890abcdef","access_token":"original_fixture_token","user_type":"msa"}"#;
        let token = CancellationToken::new();
        assert_eq!(
            authorize_with(session, &token, |_, _| ugn_auth::OnlineOutcome::Denied(
                ugn_auth::Denial::DoesNotOwn
            )),
            Err(OWNER_REQUIRED)
        );
        assert_eq!(
            authorize_with(
                session,
                &token,
                |_, _| ugn_auth::OnlineOutcome::Unavailable(ugn_auth::Unavailability::Transport)
            ),
            Err(NETWORK_UNAVAILABLE)
        );
        assert_eq!(
            authorize_with(session, &token, |_, _| ugn_auth::OnlineOutcome::Verified(
                ugn_auth::Identity {
                    uuid: "ffffffffffffffffffffffffffffffff".into(),
                    name: "OtherFixture".into()
                }
            )),
            Err(OWNER_REQUIRED)
        );
        assert_eq!(
            authorize_with(session, &token, |_, _| ugn_auth::OnlineOutcome::Verified(
                ugn_auth::Identity {
                    uuid: "1234567890abcdef1234567890abcdef".into(),
                    name: "Fixture".into()
                }
            )),
            Ok(())
        );
    }

    #[test]
    fn original_stream_integrity_failure_preserves_verified_predecessor_and_discards_partial() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("original.fixture");
        std::fs::write(&target, b"retained original predecessor").unwrap();
        let data = b"new original fixture";
        let descriptor = Download {
            kind: DownloadKind::Library,
            relative_path: "original.fixture".into(),
            url: "https://libraries.minecraft.net/original.fixture".into(),
            sha1: format!("{:x}", Sha1::digest(data)),
            size: data.len() as u64,
        };
        let token = CancellationToken::new();
        assert!(install_response(&mut &b"damaged"[..], &target, &descriptor, &token).is_err());
        assert_eq!(
            std::fs::read(&target).unwrap(),
            b"retained original predecessor"
        );
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
        install_response(&mut &data[..], &target, &descriptor, &token).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), data);
        token.cancel();
        assert!(
            install_response(&mut &b"must not replace"[..], &target, &descriptor, &token).is_err()
        );
        assert_eq!(std::fs::read(&target).unwrap(), data);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn missing_runtime_or_precancel_cannot_touch_inputs_or_start_a_child() {
        let directory = tempfile::tempdir().unwrap();
        let runtime = Runtime {
            root: directory.path().join("unread"),
            cache: directory.path().join("uncached"),
            empty_minecraft: directory.path().join("not-created"),
            embedded: None,
        };
        let token = CancellationToken::new();
        assert!(
            prepare(
                &runtime,
                &directory.path().join("output"),
                &token,
                &|| true,
                &|_, _, _| panic!("Missing runtime reported work")
            )
            .is_err()
        );
        token.cancel();
        assert!(
            prepare(
                &runtime,
                &directory.path().join("output"),
                &token,
                &|| true,
                &|_, _, _| panic!("Canceled request reported work")
            )
            .unwrap_err()
            .contains("canceled")
        );
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}
