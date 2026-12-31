//! The signed APK's closed runtime/exporter inventory. This is code/data
//! integrity, never Minecraft ownership; the native online check is separate.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const JDK_SOURCE: &str = "d748fac9683a445a8d76c40f132a83604df82efb";
const RECIPE_SHA: &str = "152517c54856ae5ae4f9e625ae926c554bc68336a73b0e7a5a09f0a945a33952";
const PATCH_SHA: &str = "873ad6a796aef90e3df453bece5b4a327736dce11b6aaf9feb9c1b6970c3492d";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceBuild {
    completed: bool,
    jdk_source: String,
    producer_recipe_sha256: String,
    adapted_patch_sha256: String,
    ndk_revision: String,
    public_receipt_sha256: String,
    runtime_archive_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Smoke {
    abi: String,
    runtime_archive_sha256: String,
    public_receipt_sha256: String,
    java25_fixture_passed: bool,
    readonly_apk_code: bool,
    authentication_requested: bool,
    game_assets_used: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProofFile {
    path: String,
    sha256: String,
    bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BuildProof {
    schema_version: u32,
    abi: String,
    completed: bool,
    jdk_source: String,
    producer_recipe_sha256: String,
    adapted_patch_sha256: String,
    ndk_revision: String,
    runtime_archive_sha256: String,
    files: Vec<ProofFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SmokeProof {
    schema_version: u32,
    abi: String,
    runtime_archive_sha256: String,
    java25_fixture_passed: bool,
    readonly_apk_code: bool,
    authentication_requested: bool,
    game_assets_used: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NativeFile {
    pub path: String,
    pub installed_name: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DataFile {
    pub path: String,
    pub asset: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    schema_version: u32,
    abi: String,
    java_major: u32,
    source_build: SourceBuild,
    smoke: Smoke,
    launcher: String,
    native_files: Vec<NativeFile>,
    data_files: Vec<DataFile>,
    preparer_files: Vec<DataFile>,
}

pub(crate) fn hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn relative(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && value.split('/').count() <= 32
        && value.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.ends_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-+=@".contains(&b))
        })
}

fn original_preparer(value: &str) -> bool {
    value == "research-lock.json"
        || value == "crates/horizon-prepare/src/exporters.rs"
        || value == "exporters/manifest.json"
        || (value.starts_with("mods/horizon/src/test/java/dev/horizonlab/parity/")
            && value.ends_with(".java"))
        || ([
            "exporters/server/dev/horizonlab/parity/",
            "exporters/client/dev/horizonlab/parity/",
        ]
        .iter()
        .any(|prefix| value.starts_with(prefix))
            && value.ends_with(".class"))
}

fn insert_path(paths: &mut BTreeSet<String>, path: String) -> bool {
    // Every inventory entry is a file. A file can never also be the parent of
    // another entry, including when case differs across a packaging host.
    let path = path.to_ascii_lowercase();
    if paths.contains(&path) {
        return false;
    }
    let mut ancestor = path.as_str();
    while let Some((parent, _)) = ancestor.rsplit_once('/') {
        if paths.contains(parent) {
            return false;
        }
        ancestor = parent;
    }
    let prefix = format!("{path}/");
    if paths
        .range(prefix.clone()..)
        .next()
        .is_some_and(|next| next.starts_with(&prefix))
    {
        return false;
    }
    paths.insert(path)
}

impl Manifest {
    pub(crate) fn parse(bytes: &[u8], abi: &str) -> Result<Self, String> {
        if bytes.is_empty() || bytes.len() > 4 * 1024 * 1024 {
            return Err("Preparation runtime inventory unavailable".into());
        }
        let value: Self =
            serde_json::from_slice(bytes).map_err(|_| "Invalid preparation runtime inventory")?;
        let source = &value.source_build;
        let smoke = &value.smoke;
        if value.schema_version != 1
            || value.abi != abi
            || value.java_major != 25
            || !matches!(abi, "arm64-v8a" | "x86_64")
            || !source.completed
            || source.jdk_source != JDK_SOURCE
            || source.producer_recipe_sha256 != RECIPE_SHA
            || source.adapted_patch_sha256 != PATCH_SHA
            || source.ndk_revision != "28.2.13676358"
            || !hex(&source.public_receipt_sha256)
            || !hex(&source.runtime_archive_sha256)
            || smoke.abi != abi
            || smoke.runtime_archive_sha256 != source.runtime_archive_sha256
            || !hex(&smoke.public_receipt_sha256)
            || !smoke.java25_fixture_passed
            || !smoke.readonly_apk_code
            || smoke.authentication_requested
            || smoke.game_assets_used
        {
            return Err("The runtime needs completed source-build and matching offline Android smoke evidence".into());
        }
        if value.native_files.is_empty()
            || value.native_files.len() > 128
            || value.data_files.is_empty()
            || value.preparer_files.is_empty()
            || value.data_files.len() + value.preparer_files.len() > 20_000
        {
            return Err("Preparation runtime inventory exceeds its bounds".into());
        }
        let mut paths = BTreeSet::new();
        let mut installed = std::collections::BTreeMap::new();
        let mut total = 0u64;
        for item in &value.native_files {
            if !relative(&item.path)
                || !insert_path(&mut paths, format!("runtime/{}", item.path))
                || !hex(&item.sha256)
                || item.bytes == 0
                || item.bytes > 256 * 1024 * 1024
                || !item.installed_name.starts_with("lib")
                || !item.installed_name.ends_with(".so")
                || !relative(&item.installed_name)
                || item.installed_name.contains('/')
                || [
                    "libc.so",
                    "libdl.so",
                    "libm.so",
                    "liblog.so",
                    "libandroid.so",
                    "libz.so",
                    "libvulkan.so",
                    "libEGL.so",
                    "libGLESv2.so",
                    "libGLESv3.so",
                    "libaaudio.so",
                    "libOpenSLES.so",
                    "libmediandk.so",
                    "libnativewindow.so",
                    "libjnigraphics.so",
                    "libugn_worlds.so",
                ]
                .contains(&item.installed_name.as_str())
            {
                return Err("Unsafe preparation native inventory".into());
            }
            if installed
                .insert(item.installed_name.clone(), (&item.sha256, item.bytes))
                .is_some_and(|previous| previous != (&item.sha256, item.bytes))
            {
                return Err("Conflicting installed runtime libraries".into());
            }
            total = total
                .checked_add(item.bytes)
                .ok_or("Runtime inventory overflow")?;
        }
        if !value
            .native_files
            .iter()
            .any(|item| item.path == "bin/java" && item.installed_name == value.launcher)
        {
            return Err("Actual installed Java executable unavailable".into());
        }
        for (preparer, entries) in [(false, &value.data_files), (true, &value.preparer_files)] {
            for item in entries {
                let prefix = format!(
                    "ugn-preparation/{abi}/{}/",
                    if preparer { "preparer" } else { "runtime-data" }
                );
                let key = format!(
                    "{}/{}",
                    if preparer { "preparer" } else { "runtime" },
                    item.path
                );
                if !relative(&item.path)
                    || !hex(&item.sha256)
                    || item.bytes > 256 * 1024 * 1024
                    || item.asset != format!("{prefix}{}", item.path)
                    || !insert_path(
                        &mut paths,
                        if preparer {
                            key
                        } else {
                            format!("runtime/{}", item.path)
                        },
                    )
                    || (preparer && !original_preparer(&item.path))
                {
                    return Err("Unsafe preparation data inventory".into());
                }
                total = total
                    .checked_add(item.bytes)
                    .ok_or("Runtime inventory overflow")?;
            }
        }
        if total > 544 * 1024 * 1024
            || !["release", "lib/modules"]
                .iter()
                .all(|required| value.data_files.iter().any(|item| item.path == *required))
            || ![
                "research-lock.json",
                "crates/horizon-prepare/src/exporters.rs",
                "exporters/manifest.json",
            ]
            .iter()
            .all(|required| {
                value
                    .preparer_files
                    .iter()
                    .any(|item| item.path == *required)
            })
        {
            return Err("Complete bounded runtime and original exporter bundle required".into());
        }
        Ok(value)
    }

    pub(crate) fn native(&self) -> &[NativeFile] {
        &self.native_files
    }
    pub(crate) fn data(&self) -> &[DataFile] {
        &self.data_files
    }
    pub(crate) fn preparer(&self) -> &[DataFile] {
        &self.preparer_files
    }
    pub(crate) fn launcher(&self) -> &str {
        &self.launcher
    }

    pub(crate) fn verify_receipts(&self, source: &[u8], smoke: &[u8]) -> Result<(), String> {
        if source.is_empty()
            || source.len() > 4 * 1024 * 1024
            || smoke.is_empty()
            || smoke.len() > 16 * 1024
            || format!("{:x}", Sha256::digest(source)) != self.source_build.public_receipt_sha256
            || format!("{:x}", Sha256::digest(smoke)) != self.smoke.public_receipt_sha256
        {
            return Err("Matching public runtime build/smoke receipts unavailable".into());
        }
        let proof: BuildProof =
            serde_json::from_slice(source).map_err(|_| "Invalid runtime build receipt")?;
        let observed: SmokeProof =
            serde_json::from_slice(smoke).map_err(|_| "Invalid runtime smoke receipt")?;
        if proof.schema_version != 1
            || proof.abi != self.abi
            || !proof.completed
            || proof.jdk_source != self.source_build.jdk_source
            || proof.producer_recipe_sha256 != self.source_build.producer_recipe_sha256
            || proof.adapted_patch_sha256 != self.source_build.adapted_patch_sha256
            || proof.ndk_revision != self.source_build.ndk_revision
            || proof.runtime_archive_sha256 != self.source_build.runtime_archive_sha256
            || observed.schema_version != 1
            || observed.abi != self.abi
            || observed.runtime_archive_sha256 != self.source_build.runtime_archive_sha256
            || !observed.java25_fixture_passed
            || !observed.readonly_apk_code
            || observed.authentication_requested
            || observed.game_assets_used
            || proof.files.len() > 20_000
        {
            return Err("Runtime source-build/same-ABI smoke receipt binding differs".into());
        }
        let mut expected = std::collections::BTreeMap::new();
        for item in &proof.files {
            if !relative(&item.path)
                || !hex(&item.sha256)
                || item.bytes > 256 * 1024 * 1024
                || expected
                    .insert(item.path.as_str(), (item.sha256.as_str(), item.bytes))
                    .is_some()
            {
                return Err("Invalid closed runtime build-file receipt".into());
            }
        }
        let mut actual = std::collections::BTreeMap::new();
        for item in &self.native_files {
            actual.insert(item.path.as_str(), (item.sha256.as_str(), item.bytes));
        }
        for item in &self.data_files {
            actual.insert(item.path.as_str(), (item.sha256.as_str(), item.bytes));
        }
        if expected != actual
            || !self
                .data_files
                .iter()
                .any(|item| item.path.starts_with("legal/"))
        {
            return Err("Runtime inventory differs from its completed source-build receipt".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Synthetic in-memory schema fixtures only; these are never runtime assets,
    // build attestations, device acceptance records, or account ownership proof.
    fn fixture() -> (serde_json::Value, Vec<u8>, Vec<u8>) {
        let hash = "a".repeat(64);
        let archive = "b".repeat(64);
        let files = [
            "bin/java",
            "release",
            "lib/modules",
            "legal/java.base/LICENSE",
        ];
        let source = serde_json::to_vec(&json!({"schema_version":1,"abi":"x86_64","completed":true,
            "jdk_source":"d748fac9683a445a8d76c40f132a83604df82efb",
            "producer_recipe_sha256":"152517c54856ae5ae4f9e625ae926c554bc68336a73b0e7a5a09f0a945a33952",
            "adapted_patch_sha256":"873ad6a796aef90e3df453bece5b4a327736dce11b6aaf9feb9c1b6970c3492d",
            "ndk_revision":"28.2.13676358","runtime_archive_sha256":archive,
            "files":files.iter().map(|path| json!({"path":path,"sha256":hash,"bytes":8})).collect::<Vec<_>>() })).unwrap();
        let smoke = serde_json::to_vec(&json!({"schema_version":1,"abi":"x86_64","runtime_archive_sha256":archive,
            "java25_fixture_passed":true,"readonly_apk_code":true,"authentication_requested":false,"game_assets_used":false})).unwrap();
        let data = |path: &str, kind: &str| json!({"path":path,"asset":format!("ugn-preparation/x86_64/{kind}/{path}"),"sha256":hash,"bytes":8});
        let preparer_files = [
            "research-lock.json",
            "crates/horizon-prepare/src/exporters.rs",
            "exporters/manifest.json",
        ]
        .iter()
        .map(|path| data(path, "preparer"))
        .collect::<Vec<_>>();
        let manifest = json!({"schema_version":1,"abi":"x86_64","java_major":25,
            "source_build":{"completed":true,"jdk_source":"d748fac9683a445a8d76c40f132a83604df82efb",
                "producer_recipe_sha256":"152517c54856ae5ae4f9e625ae926c554bc68336a73b0e7a5a09f0a945a33952",
                "adapted_patch_sha256":"873ad6a796aef90e3df453bece5b4a327736dce11b6aaf9feb9c1b6970c3492d",
                "ndk_revision":"28.2.13676358","public_receipt_sha256":format!("{:x}",Sha256::digest(&source)),"runtime_archive_sha256":archive},
            "smoke":{"abi":"x86_64","runtime_archive_sha256":archive,"public_receipt_sha256":format!("{:x}",Sha256::digest(&smoke)),
                "java25_fixture_passed":true,"readonly_apk_code":true,"authentication_requested":false,"game_assets_used":false},
            "launcher":"libugn_jre_bin_java.so",
            "native_files":[{"path":"bin/java","installed_name":"libugn_jre_bin_java.so","sha256":hash,"bytes":8}],
            "data_files":files[1..].iter().map(|path| data(path,"runtime-data")).collect::<Vec<_>>(),
            "preparer_files":preparer_files});
        (manifest, source, smoke)
    }

    #[test]
    fn runtime_inventory_requires_matching_receipts_and_closed_source_files() {
        let (mut value, source, smoke) = fixture();
        let manifest = Manifest::parse(&serde_json::to_vec(&value).unwrap(), "x86_64").unwrap();
        manifest.verify_receipts(&source, &smoke).unwrap();
        assert_eq!(manifest.native().len(), 1);
        assert_eq!(manifest.data().len(), 3);
        assert_eq!(manifest.preparer().len(), 3);
        assert_eq!(manifest.launcher(), "libugn_jre_bin_java.so");
        assert!(
            manifest
                .verify_receipts(b"different original receipt", &smoke)
                .is_err()
        );
        value["data_files"][0]["sha256"] = json!("c".repeat(64));
        let changed = Manifest::parse(&serde_json::to_vec(&value).unwrap(), "x86_64").unwrap();
        assert!(changed.verify_receipts(&source, &smoke).is_err());
    }

    #[test]
    fn missing_cross_abi_private_and_system_shadow_runtime_inputs_are_refused() {
        let (base, _, _) = fixture();
        for mutate in 0..5 {
            let mut value = base.clone();
            match mutate {
                0 => value["source_build"]["completed"] = json!(false),
                1 => value["smoke"]["abi"] = json!("arm64-v8a"),
                2 => value["native_files"][0]["installed_name"] = json!("libc.so"),
                3 => value["preparer_files"][0]["path"] = json!("../accounts.json"),
                _ => value["owns"] = json!(true),
            }
            assert!(Manifest::parse(&serde_json::to_vec(&value).unwrap(), "x86_64").is_err());
        }
        assert!(Manifest::parse(b"{}", "x86_64").is_err());
    }

    #[test]
    fn runtime_file_ancestors_and_other_abi_build_receipts_are_refused() {
        let (mut value, source, smoke) = fixture();
        value["data_files"].as_array_mut().unwrap().push(json!({
            "path":"lib", "asset":"ugn-preparation/x86_64/runtime-data/lib",
            "sha256":"a".repeat(64), "bytes":8
        }));
        assert!(Manifest::parse(&serde_json::to_vec(&value).unwrap(), "x86_64").is_err());

        let (mut value, _, _) = fixture();
        let mut proof: serde_json::Value = serde_json::from_slice(&source).unwrap();
        proof["abi"] = json!("arm64-v8a");
        let other_abi = serde_json::to_vec(&proof).unwrap();
        value["source_build"]["public_receipt_sha256"] =
            json!(format!("{:x}", Sha256::digest(&other_abi)));
        let manifest = Manifest::parse(&serde_json::to_vec(&value).unwrap(), "x86_64").unwrap();
        assert!(manifest.verify_receipts(&other_abi, &smoke).is_err());
    }
}
