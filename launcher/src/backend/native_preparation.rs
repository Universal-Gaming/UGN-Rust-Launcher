//! Complete resource preparation for the bundled UGN client, inside this launcher.
use super::{account, mojang, prepare, sources};
use crate::i18n::{tr, trf};
use std::path::Path;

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

    #[test]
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
