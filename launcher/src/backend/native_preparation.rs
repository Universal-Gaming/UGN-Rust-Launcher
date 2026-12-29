//! Complete resource preparation for the bundled UGN client, inside this launcher.
use super::{account, mojang, prepare, sources};
use crate::i18n::{tr, trf};
use std::path::{Path, PathBuf};

pub(super) const LOCAL_PREVIEW_REFUSAL: &str =
    "Local preview uses existing prepared resources and cannot install or prepare game files.";

pub(super) fn authorize() -> Result<(), String> {
    if crate::preview_play::requested() {
        return Err(tr(LOCAL_PREVIEW_REFUSAL).into());
    }
    account::require_selected_owner_for_download()
}

/// Unlike upstream's any-owner download, this operation never falls back to a
/// different account or an offline cached ownership answer.
pub(super) fn download(
    pins: &sources::Pins,
    directory: &Path,
    fetch: sources::Fetch<'_>,
    log: &dyn Fn(String),
) -> Result<(), String> {
    authorize()?;
    log(trf(
        "Downloading Minecraft {version} from its official distribution.",
        &[("version", &pins.version)],
    ));
    let os = match sources::Os::current() {
        sources::Os::Linux => "linux",
        sources::Os::MacOs => "osx",
        sources::Os::Windows => "windows",
    };
    mojang::download_http(
        pins,
        directory,
        os,
        mojang::JOBS,
        fetch,
        &mojang::CANCEL,
        log,
    )
}

/// Called only after the bundled preparation's selected-owner authorization and verified
/// import reuse. Imported jars do not imply that their original asset/version store remains.
/// Keep imports intact and repair missing official inputs in UGN's own store instead.
pub(super) fn reused_inputs(
    resolved: Result<sources::Resolved, String>,
    pins: &sources::Pins,
    own: &Path,
    fetch: sources::Fetch<'_>,
    log: &dyn Fn(String),
) -> Result<PathBuf, String> {
    reused_inputs_with(resolved, pins, own, |directory| {
        download(pins, directory, fetch, log)
    })
}

fn reused_inputs_with(
    resolved: Result<sources::Resolved, String>,
    pins: &sources::Pins,
    own: &Path,
    acquire: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<PathBuf, String> {
    match resolved? {
        sources::Resolved::Folder(directory) if input_store_complete(&directory, pins)? => {
            return Ok(directory)
        }
        sources::Resolved::Folder(_) | sources::Resolved::NotFound(..) => {}
    }
    // Production acquisition retains its fresh selected-owner check and existing pinned
    // downloader. Resolver, permission and other I/O errors never become a download fallback.
    acquire(own)?;
    if !input_store_complete(own, pins)? {
        return Err(incomplete(own));
    }
    Ok(own.to_path_buf())
}

fn incomplete(path: &Path) -> String {
    trf(
        "Game resources are incomplete: {details}. Retry installation or repair.",
        &[("details", &path.display().to_string())],
    )
}

fn metadata(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let info = file
        .metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !info.is_file() || info.len() > limit {
        return Err(incomplete(path));
    }
    let mut bytes = Vec::new();
    file.by_ref()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(incomplete(path));
    }
    Ok(Some(bytes))
}

fn asset_matches(path: &Path, expected: &str, size: Option<u64>) -> Result<bool, String> {
    use sha1::{Digest, Sha1};
    use std::io::Read;
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let info = file
        .metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    const LIMIT: u64 = 2 * 1024 * 1024 * 1024;
    if !info.is_file() || info.len() > LIMIT {
        return Err(incomplete(path));
    }
    if size.is_some_and(|size| size != info.len()) {
        return Ok(false);
    }
    let mut hash = Sha1::new();
    let mut total = 0u64;
    let mut bytes = [0; 64 * 1024];
    loop {
        let read = file
            .read(&mut bytes)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > LIMIT {
            return Err(incomplete(path));
        }
        hash.update(&bytes[..read]);
    }
    Ok(format!("{:x}", hash.finalize()).eq_ignore_ascii_case(expected))
}

fn input_store_complete(directory: &Path, pins: &sources::Pins) -> Result<bool, String> {
    use serde_json::Value;
    use sha1::{Digest, Sha1};
    let manifest = directory
        .join("versions")
        .join(&pins.version)
        .join(format!("{}.json", pins.version));
    let Some(bytes) = metadata(&manifest, 8 * 1024 * 1024)? else {
        return Ok(false);
    };
    let digest = format!("{:x}", Sha1::digest(&bytes));
    if !pins
        .manifests
        .iter()
        .any(|expected| expected.eq_ignore_ascii_case(&digest))
    {
        return Ok(false);
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| incomplete(&manifest))?;
    let index = &value["assetIndex"];
    let valid_hash = |text: &str| text.len() == 40 && text.bytes().all(|b| b.is_ascii_hexdigit());
    let id = index["id"]
        .as_str()
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 128
                && *id != "."
                && *id != ".."
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
        .ok_or_else(|| incomplete(&manifest))?;
    let expected = index["sha1"]
        .as_str()
        .filter(|hash| valid_hash(hash))
        .ok_or_else(|| incomplete(&manifest))?;
    let index_path = directory.join("assets/indexes").join(format!("{id}.json"));
    let Some(bytes) = metadata(&index_path, 32 * 1024 * 1024)? else {
        return Ok(false);
    };
    if !format!("{:x}", Sha1::digest(&bytes)).eq_ignore_ascii_case(expected) {
        return Ok(false);
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| incomplete(&index_path))?;
    let objects = value["objects"]
        .as_object()
        .filter(|objects| objects.len() <= 100_000)
        .ok_or_else(|| incomplete(&index_path))?;
    for object in objects.values() {
        let hash = object["hash"]
            .as_str()
            .filter(|hash| valid_hash(hash))
            .ok_or_else(|| incomplete(&index_path))?;
        let path = directory.join("assets/objects").join(&hash[..2]).join(hash);
        if !asset_matches(&path, hash, object["size"].as_u64())? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn is_bundled_root(root: &Path) -> bool {
    crate::preview::root().is_some_and(|bundled| {
        root.canonicalize()
            .map(super::plain)
            .is_ok_and(|root| root == bundled)
    })
}

/// A partial preparation must not become playable just because it wrote a
/// nonempty JSON manifest. The preparer's check includes required ancillary assets.
pub(super) fn ready(resources: &Path) -> Option<bool> {
    let root = crate::preview::root()?;
    if !resources.starts_with(root.join(".local/horizon-client")) {
        return None;
    }
    Some(prepare::check(&root, resources).is_ok_and(|missing| missing.is_empty()))
}

pub(super) fn complete(
    options: &prepare::Options,
    log: &dyn Fn(String),
    progress: &dyn Fn(f32),
) -> Result<(), String> {
    if crate::preview_play::requested() {
        return Err(tr(LOCAL_PREVIEW_REFUSAL).into());
    }
    let say = |line: &str| log(line.to_string());
    let resources = prepare::prepare_with_progress(options, &say, &|fraction| {
        progress(fraction.clamp(0.0, 1.0) * 0.9);
    })?;
    for (index, kind) in ["packs", "panorama", "fonts", "languages", "sounds"]
        .into_iter()
        .enumerate()
    {
        prepare::add_assets(
            kind,
            &options.root,
            Some(&resources),
            options.minecraft_dir.as_deref(),
            &options.inputs,
            &say,
        )?;
        progress(0.9 + (index + 1) as f32 * 0.016);
    }
    let missing = prepare::check(&options.root, &resources)?;
    if !missing.is_empty() {
        return Err(trf(
            "Game resources are incomplete: {details}. Retry installation or repair.",
            &[("details", &missing.join("; "))],
        ));
    }
    progress(1.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    fn fixture_store(directory: &Path) -> sources::Pins {
        use sha1::{Digest, Sha1};
        let object = b"synthetic asset fixture";
        let hash = format!("{:x}", Sha1::digest(object));
        let index = serde_json::to_vec(&serde_json::json!({"objects":{"fixture/texture.png":{"hash":hash,"size":object.len()}}})).unwrap();
        let manifest = serde_json::to_vec(&serde_json::json!({
            "id":"26.3", "javaVersion":{"component":"fixture-runtime","majorVersion":25},
            "assetIndex":{"id":"fixture","sha1":format!("{:x}",Sha1::digest(&index))},
            "libraries":[],
        }))
        .unwrap();
        for (path, data) in [
            (
                directory.join("versions/26.3/26.3.json"),
                manifest.as_slice(),
            ),
            (
                directory.join("assets/indexes/fixture.json"),
                index.as_slice(),
            ),
            (
                directory.join("assets/objects").join(&hash[..2]).join(hash),
                object.as_slice(),
            ),
        ] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
        sources::Pins {
            version: "26.3".into(),
            client_sha1: "unused-verified-import".into(),
            manifests: vec![format!("{:x}", Sha1::digest(&manifest))],
        }
    }

    #[test]
    fn retained_imports_reacquire_missing_official_inputs_and_keep_their_bytes() {
        let root = tempfile::tempdir().unwrap();
        let seed = root.path().join("seed");
        let pins = fixture_store(&seed);
        let imported = root.path().join(".local/minecraft/26.3/jars/client.jar");
        fs::create_dir_all(imported.parent().unwrap()).unwrap();
        fs::write(&imported, b"verified imported jar sentinel").unwrap();
        let own = root.path().join("ugn-minecraft");
        let selected = reused_inputs_with(
            Ok(sources::Resolved::NotFound(vec![], None)),
            &pins,
            &own,
            |directory| {
                let acquired = fixture_store(directory);
                assert_eq!(acquired.manifests, pins.manifests);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(selected, own);
        assert!(input_store_complete(&selected, &pins).unwrap());
        assert_eq!(
            fs::read(&imported).unwrap(),
            b"verified imported jar sentinel"
        );
        assert_eq!(
            reused_inputs_with(
                Ok(sources::Resolved::Folder(selected.clone())),
                &pins,
                &own,
                |_| panic!("valid local inputs should be reused")
            )
            .unwrap(),
            selected
        );
    }

    #[test]
    fn incomplete_asset_store_repairs_into_ugn_without_altering_another_install() {
        let root = tempfile::tempdir().unwrap();
        let candidate = root.path().join("existing-minecraft");
        let pins = fixture_store(&candidate);
        let manifest = candidate.join("versions/26.3/26.3.json");
        let before = fs::read(&manifest).unwrap();
        let objects = candidate.join("assets/objects");
        let directory = fs::read_dir(&objects)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let object = fs::read_dir(directory)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        fs::write(&object, b"damaged fixture bytes").unwrap();
        let own = root.path().join("ugn-minecraft");
        let selected = reused_inputs_with(
            Ok(sources::Resolved::Folder(candidate)),
            &pins,
            &own,
            |directory| {
                fixture_store(directory);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(selected, own);
        assert!(input_store_complete(&own, &pins).unwrap());
        assert_eq!(fs::read(manifest).unwrap(), before);
        assert_eq!(fs::read(object).unwrap(), b"damaged fixture bytes");
    }

    #[test]
    fn resolver_io_and_malformed_metadata_errors_never_turn_into_acquisition() {
        let root = tempfile::tempdir().unwrap();
        let candidate = root.path().join("candidate");
        let mut pins = fixture_store(&candidate);
        let own = root.path().join("must-not-create");
        assert_eq!(
            reused_inputs_with(Err("resolver failure".into()), &pins, &own, |_| panic!(
                "resolver errors must be preserved"
            )),
            Err("resolver failure".into())
        );
        let path = candidate.join("versions/26.3/26.3.json");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(reused_inputs_with(
            Ok(sources::Resolved::Folder(candidate.clone())),
            &pins,
            &own,
            |_| panic!("I/O failure must not request downloads")
        )
        .is_err());
        fs::remove_dir(&path).unwrap();
        let malformed = b"not JSON";
        fs::write(&path, malformed).unwrap();
        use sha1::{Digest, Sha1};
        pins.manifests = vec![format!("{:x}", Sha1::digest(malformed))];
        assert!(reused_inputs_with(
            Ok(sources::Resolved::Folder(candidate)),
            &pins,
            &own,
            |_| panic!("invalid pinned metadata must not be hidden by acquisition")
        )
        .is_err());
        assert!(!own.exists());
    }

    #[test]
    #[cfg(feature = "ugn-dev-harness")]
    fn local_preview_preparation_is_refused_before_authentication_or_downloads() {
        const CHILD: &str = "UGN_NATIVE_PREPARATION_LOCAL_TEST";
        if std::env::var_os(CHILD).is_some() {
            crate::preview_play::enable();
            let minecraft = super::super::data_dir().join("must-not-create-minecraft");
            let error = super::super::preparer(
                crate::preview::TAG,
                &minecraft,
                super::super::MinecraftFrom::Mojang,
                &|_| {},
            )
            .err()
            .expect("local preview must not prepare");
            assert_eq!(error, tr(LOCAL_PREVIEW_REFUSAL));
            assert!(!minecraft.exists());
            assert!(!super::super::data_dir().join("minecraft").exists());
            return;
        }
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("research-lock.json"), "{}").unwrap();
        fs::write(root.path().join(super::super::CLIENT), b"not executable").unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "backend::native_preparation::tests::local_preview_preparation_is_refused_before_authentication_or_downloads", "--nocapture"])
            .env(CHILD, "1")
            .env("UGN_WORLDS_ROOT", root.path())
            .env("HORIZON_LAUNCHER_HOME", root.path().join("launcher"))
            .env("HORIZON_HOME", root.path().join("game"))
            .env("HORIZON_NO_KEYCHAIN", "1")
            .output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn a_nonempty_but_incomplete_native_manifest_is_not_playable() {
        const CHILD: &str = "UGN_NATIVE_PREPARATION_READY_TEST";
        if std::env::var_os(CHILD).is_some() {
            let resources = super::super::resources(crate::preview::TAG);
            fs::create_dir_all(&resources).unwrap();
            fs::write(resources.join("horizon-resources.json"), "{}").unwrap();
            assert!(!super::super::check_prepared(crate::preview::TAG));
            return;
        }
        let root = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("research-lock.json"),
            r#"{"minecraft":{"version":"26.3","java_major":25}}"#,
        )
        .unwrap();
        fs::write(root.path().join(super::super::CLIENT), b"not executable").unwrap();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "backend::native_preparation::tests::a_nonempty_but_incomplete_native_manifest_is_not_playable", "--nocapture"])
            .env(CHILD, "1")
            .env("UGN_WORLDS_ROOT", root.path())
            .env("HORIZON_LAUNCHER_HOME", root.path().join("launcher"))
            .env("HORIZON_HOME", root.path().join("game"))
            .env("HORIZON_NO_KEYCHAIN", "1")
            .output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
