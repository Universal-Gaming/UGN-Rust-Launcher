//! Pure, bounded plans for the pinned game's private preparation inputs.
//!
//! No account, bearer, filesystem, HTTP or ownership grant belongs here. The
//! caller must verify the selected online owner before requesting metadata, then
//! verify every descriptor's length/digest before committing it under a private
//! cache root without following links. These paths never name installed code.

use serde_json::Value;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const RESEARCH_LOCK: &str = include_str!("../../../research-lock.json");
pub(crate) const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const MAX_INDEX_BYTES: usize = 16 * 1024 * 1024;
const MAX_LIBRARIES: usize = 2048;
const MAX_OBJECTS: usize = 100_000;
const MAX_DOWNLOADS: usize = 10_000;
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const REQUIRED_ASSETS: &[&str] = &[
    "pack.mcmeta",
    // Structural JSON required by the prepared-layout validator, never audio.
    "minecraft/sounds.json",
    "minecraft/font/include/unifont.json",
    "minecraft/font/unifont.zip",
    "minecraft/resourcepacks/programmer_art.zip",
    "minecraft/resourcepacks/high_contrast.zip",
    "minecraft/textures/gui/title/background/panorama_0.png",
    "minecraft/textures/gui/title/background/panorama_1.png",
    "minecraft/textures/gui/title/background/panorama_2.png",
    "minecraft/textures/gui/title/background/panorama_3.png",
    "minecraft/textures/gui/title/background/panorama_4.png",
    "minecraft/textures/gui/title/background/panorama_5.png",
    "minecraft/textures/gui/title/background/panorama_overlay.png",
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum DownloadKind {
    VersionManifest,
    Client,
    Server,
    Library,
    AssetIndex,
    AssetObject,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Download {
    pub kind: DownloadKind,
    pub relative_path: String,
    pub url: String,
    pub sha1: String,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct MetadataRequest {
    pub relative_path: String,
    pub url: String,
    pub sha1: String,
    pub max_bytes: usize,
}

/// Relative counterparts of prepare::artifacts::Inputs, plus Options::server_jar.
/// The caller supplies its own app-private cache root, never a metadata path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CacheInputs {
    pub version_json: String,
    pub client_jar: String,
    pub server_jar: String,
    pub libraries_dir: String,
    pub assets_dir: String,
}

#[derive(Debug)]
pub(crate) struct OfficialInputs {
    pub downloads: Vec<Download>,
    pub inputs: CacheInputs,
    pub total_bytes: u64,
    pub manifest_sha256: String,
    pub asset_index_sha256: String,
}

/// Its private state binds finish() to this exact verified manifest/index pair.
pub(crate) struct ManifestPlan {
    downloads: Vec<Download>,
    index: Download,
    inputs: CacheInputs,
    manifest_sha256: String,
}

struct Pins {
    version: String,
    java_major: u64,
    primary_manifest: String,
    manifests: BTreeSet<String>,
    client: String,
    server: String,
}

impl Pins {
    fn embedded() -> Result<Self, String> {
        let lock = json(RESEARCH_LOCK.as_bytes(), 256 * 1024)?;
        let mc = &lock["minecraft"];
        let version = text(mc, "version")?.to_owned();
        relative(&version)?;
        if version.contains('/') {
            return Err("The pinned version must be one cache component".into());
        }
        let primary_manifest = hash(text(mc, "manifest_sha1")?)?;
        let mut manifests = BTreeSet::from([primary_manifest.clone()]);
        if let Some(accepted) = mc.get("accepted_manifest_sha1") {
            let accepted = accepted
                .as_array()
                .ok_or("Invalid accepted manifest pins")?;
            if accepted.len() > 64 {
                return Err("Too many accepted manifest pins".into());
            }
            for value in accepted {
                manifests.insert(hash(value.as_str().ok_or("Invalid manifest pin")?)?);
            }
        }
        Ok(Self {
            version,
            java_major: number(mc, "java_major")?,
            primary_manifest,
            manifests,
            client: hash(text(mc, "client_sha1")?)?,
            server: hash(text(mc, "server_sha1")?)?,
        })
    }
}

fn layout(version: &str) -> CacheInputs {
    CacheInputs {
        version_json: format!("versions/{version}/{version}.json"),
        client_jar: format!("versions/{version}/{version}.jar"),
        server_jar: format!("server/{version}/server.jar"),
        libraries_dir: "libraries".into(),
        assets_dir: "assets".into(),
    }
}

/// This request has no caller URL/pin override. It is not authorization to fetch.
pub(crate) fn manifest_request() -> Result<MetadataRequest, String> {
    let pins = Pins::embedded()?;
    Ok(MetadataRequest {
        relative_path: layout(&pins.version).version_json,
        url: metadata_url(&pins.primary_manifest, &pins.version),
        sha1: pins.primary_manifest,
        max_bytes: MAX_MANIFEST_BYTES,
    })
}

pub(crate) fn plan_manifest(bytes: &[u8]) -> Result<ManifestPlan, String> {
    manifest_with_pins(bytes, &Pins::embedded()?)
}

fn manifest_with_pins(bytes: &[u8], pins: &Pins) -> Result<ManifestPlan, String> {
    if bytes.is_empty() || bytes.len() > MAX_MANIFEST_BYTES {
        return Err("Version metadata exceeds its bounded size".into());
    }
    let checksum = sha1(bytes);
    if !pins.manifests.contains(&checksum) {
        return Err("Version metadata is not an embedded research-lock manifest".into());
    }
    let manifest = json(bytes, MAX_MANIFEST_BYTES)?;
    if text(&manifest, "id")? != pins.version
        || number(&manifest["javaVersion"], "majorVersion")? != pins.java_major
    {
        return Err("Version metadata differs from the pinned game/Java version".into());
    }
    let inputs = layout(&pins.version);
    let mut downloads = vec![Download {
        kind: DownloadKind::VersionManifest,
        relative_path: inputs.version_json.clone(),
        url: metadata_url(&checksum, &pins.version),
        sha1: checksum,
        size: bytes.len() as u64,
    }];
    for (name, kind, pin, path) in [
        (
            "client",
            DownloadKind::Client,
            &pins.client,
            &inputs.client_jar,
        ),
        (
            "server",
            DownloadKind::Server,
            &pins.server,
            &inputs.server_jar,
        ),
    ] {
        let artifact = &manifest["downloads"][name];
        let expected_url = format!("https://piston-data.mojang.com/v1/objects/{pin}/{name}.jar");
        downloads.push(descriptor(
            artifact,
            kind,
            path.clone(),
            &expected_url,
            Some(pin),
        )?);
    }
    let libraries = manifest["libraries"]
        .as_array()
        .ok_or("Missing main library metadata")?;
    if libraries.is_empty() || libraries.len() > MAX_LIBRARIES {
        return Err("Library count exceeds its bound".into());
    }
    let mut names = BTreeSet::new();
    let before = downloads.len();
    for library in libraries {
        let name = text(library, "name")?;
        if name.len() > 512 || !names.insert(name.to_owned()) {
            return Err("Duplicate or oversized library coordinate".into());
        }
        let parts: Vec<_> = name.split(':').collect();
        if parts.len() > 3 {
            // All classifiers, including legacy natives, are intentionally absent.
            continue;
        }
        if parts.len() != 3 || !parts.iter().all(|part| component(part)) {
            return Err("Invalid portable library coordinate".into());
        }
        if parts[1].contains("-natives-")
            || parts[1].ends_with("-natives")
            || parts[1].starts_with("natives-")
            || !portable_rules(library)?
        {
            continue;
        }
        let path = format!(
            "{}/{}/{}/{}-{}.jar",
            parts[0].replace('.', "/"),
            parts[1],
            parts[2],
            parts[1],
            parts[2]
        );
        relative(&path)?;
        let artifact = &library["downloads"]["artifact"];
        if text(artifact, "path")? != path {
            return Err("Main library path differs from its portable coordinate".into());
        }
        let url = format!("https://libraries.minecraft.net/{path}");
        downloads.push(descriptor(
            artifact,
            DownloadKind::Library,
            format!("libraries/{path}"),
            &url,
            None,
        )?);
    }
    if downloads.len() == before {
        return Err("The version has no portable common JAR libraries".into());
    }
    let info = &manifest["assetIndex"];
    let id = text(info, "id")?;
    if !component(id) || id.len() > 64 {
        return Err("Unsafe asset index identifier".into());
    }
    let index_hash = hash(text(info, "sha1")?)?;
    let index = descriptor(
        info,
        DownloadKind::AssetIndex,
        format!("assets/indexes/{id}.json"),
        &metadata_url(&index_hash, id),
        Some(&index_hash),
    )?;
    if index.size > MAX_INDEX_BYTES as u64 {
        return Err("Asset index exceeds its bounded size".into());
    }
    // Reject conflicting/common-library paths before any second metadata request.
    checked_downloads(downloads.clone())?;
    Ok(ManifestPlan {
        downloads,
        index,
        inputs,
        manifest_sha256: sha256(bytes),
    })
}

impl ManifestPlan {
    pub(crate) fn asset_index(&self) -> &Download {
        &self.index
    }

    pub(crate) fn finish(mut self, bytes: &[u8]) -> Result<OfficialInputs, String> {
        if bytes.is_empty()
            || bytes.len() > MAX_INDEX_BYTES
            || bytes.len() as u64 != self.index.size
            || sha1(bytes) != self.index.sha1
        {
            return Err("Asset index bytes differ from the verified manifest's SHA1/size".into());
        }
        let index = json(bytes, MAX_INDEX_BYTES)?;
        if index
            .get("virtual")
            .is_some_and(|v| v != &Value::Bool(false))
            || index
                .get("map_to_resources")
                .is_some_and(|v| v != &Value::Bool(false))
        {
            return Err("Only the private content-addressed asset layout is supported".into());
        }
        let objects = index["objects"]
            .as_object()
            .ok_or("Missing asset objects")?;
        if objects.len() > MAX_OBJECTS {
            return Err("Asset object count exceeds its bound".into());
        }
        let mut logical_names = BTreeSet::new();
        let mut sizes = BTreeMap::new();
        let mut audio = BTreeSet::new();
        for (name, value) in objects {
            relative(name)?;
            if !logical_names.insert(name.to_ascii_lowercase()) {
                return Err("Case-colliding logical asset paths".into());
            }
            let fields = value.as_object().ok_or("Invalid asset descriptor")?;
            if fields.len() != 2 || !fields.contains_key("hash") || !fields.contains_key("size") {
                return Err("Asset descriptors may contain only hash and size".into());
            }
            let checksum = hash(text(value, "hash")?)?;
            let size = size(value)?;
            if sizes
                .insert(checksum.clone(), size)
                .is_some_and(|old| old != size)
            {
                return Err("One asset object hash has conflicting sizes".into());
            }
            if is_audio(name) {
                audio.insert(checksum);
            }
        }
        for required in REQUIRED_ASSETS {
            if !objects.contains_key(*required) {
                return Err(format!("Missing required non-audio asset: {required}"));
            }
        }
        let mut selected = BTreeSet::new();
        for (name, value) in objects {
            if !non_audio_asset(name) {
                continue;
            }
            let checksum = hash(text(value, "hash")?)?;
            if audio.contains(&checksum) {
                return Err("A selected asset object is also listed as audio".into());
            }
            if selected.insert(checksum.clone()) {
                self.downloads.push(Download {
                    kind: DownloadKind::AssetObject,
                    relative_path: format!("assets/objects/{}/{checksum}", &checksum[..2]),
                    url: format!(
                        "https://resources.download.minecraft.net/{}/{checksum}",
                        &checksum[..2]
                    ),
                    sha1: checksum,
                    size: size(value)?,
                });
            }
        }
        self.downloads.push(self.index);
        let (downloads, total_bytes) = checked_downloads(self.downloads)?;
        Ok(OfficialInputs {
            downloads,
            inputs: self.inputs,
            total_bytes,
            manifest_sha256: self.manifest_sha256,
            asset_index_sha256: sha256(bytes),
        })
    }
}

fn portable_rules(library: &Value) -> Result<bool, String> {
    let Some(rules) = library.get("rules") else {
        return Ok(true);
    };
    let rules = rules.as_array().ok_or("Invalid library rules")?;
    if rules.len() > 64 {
        return Err("Too many library rules".into());
    }
    let mut allowed = rules.is_empty();
    for rule in rules {
        if rule.get("os").is_some() || rule.get("features").is_some() {
            // Desktop-specific or feature-gated entries are not portable inputs.
            return Ok(false);
        }
        allowed = match text(rule, "action")? {
            "allow" => true,
            "disallow" => false,
            _ => return Err("Invalid library rule action".into()),
        };
    }
    Ok(allowed)
}

fn descriptor(
    value: &Value,
    kind: DownloadKind,
    path: String,
    expected_url: &str,
    pin: Option<&str>,
) -> Result<Download, String> {
    relative(&path)?;
    if ["link", "symlink", "target"]
        .iter()
        .any(|key| value.get(*key).is_some())
        || value
            .get("type")
            .is_some_and(|v| v.as_str() != Some("file"))
        || value
            .get("executable")
            .is_some_and(|v| v != &Value::Bool(false))
    {
        return Err("Links and executable download descriptors are forbidden".into());
    }
    let checksum = hash(text(value, "sha1")?)?;
    if pin.is_some_and(|pin| pin != checksum) {
        return Err("Game artifact differs from its embedded pin".into());
    }
    let url = text(value, "url")?;
    if url != expected_url {
        return Err("Artifact URL differs from its exact official CDN path".into());
    }
    official_url(url)?;
    Ok(Download {
        kind,
        relative_path: path,
        url: url.to_owned(),
        sha1: checksum,
        size: size(value)?,
    })
}

fn checked_downloads(mut downloads: Vec<Download>) -> Result<(Vec<Download>, u64), String> {
    if downloads.len() > MAX_DOWNLOADS {
        return Err("Download count exceeds its bound".into());
    }
    let mut paths = BTreeSet::new();
    let mut total = 0_u64;
    for file in &downloads {
        relative(&file.relative_path)?;
        official_url(&file.url)?;
        if !paths.insert(file.relative_path.to_ascii_lowercase()) {
            return Err("Duplicate or colliding download paths".into());
        }
        total = total
            .checked_add(file.size)
            .ok_or("Download byte total overflow")?;
        if total > MAX_TOTAL_BYTES {
            return Err("Download byte total exceeds its bound".into());
        }
    }
    for path in &paths {
        let mut ancestor = path.as_str();
        while let Some((parent, _)) = ancestor.rsplit_once('/') {
            if paths.contains(parent) {
                return Err("A download file collides with another download's directory".into());
            }
            ancestor = parent;
        }
    }
    downloads.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok((downloads, total))
}

fn non_audio_asset(name: &str) -> bool {
    if is_audio(name) {
        return false;
    }
    if REQUIRED_ASSETS.contains(&name) {
        return true;
    }
    if let Some(rest) = name.strip_prefix("minecraft/lang/") {
        return rest.ends_with(".json") && !rest.contains('/');
    }
    if let Some(rest) = name.strip_prefix("minecraft/font/") {
        return rest.ends_with(".json")
            || rest.starts_with("unifont") && rest.ends_with(".zip") && !rest.contains('/');
    }
    false
}

fn is_audio(name: &str) -> bool {
    if name == "minecraft/sounds.json" {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    lower
        .split('/')
        .any(|part| matches!(part, "sounds" | "music" | "audio") || part == "sounds.json")
        || [
            ".ogg", ".oga", ".opus", ".mp3", ".mp4", ".m4a", ".aac", ".wav", ".flac", ".aif",
            ".aiff", ".mid", ".midi", ".wma", ".webm", ".mka",
        ]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

fn component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value != "."
        && value != ".."
        && !value.ends_with('.')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
}

fn relative(value: &str) -> Result<(), String> {
    if value.is_empty()
        || value.len() > 512
        || value.split('/').count() > 32
        || !value.split('/').all(component)
    {
        return Err("Unsafe relative cache or asset path".into());
    }
    Ok(())
}

fn official_url(value: &str) -> Result<(), String> {
    let suffix = value
        .strip_prefix("https://")
        .ok_or("Only HTTPS CDN URLs are permitted")?;
    let (host, path) = suffix.split_once('/').ok_or("Missing CDN path")?;
    if !matches!(
        host,
        "piston-meta.mojang.com"
            | "piston-data.mojang.com"
            | "libraries.minecraft.net"
            | "resources.download.minecraft.net"
    ) || value.len() > 2048
    {
        return Err("Unapproved official CDN host".into());
    }
    relative(path)
}

fn metadata_url(checksum: &str, id: &str) -> String {
    format!("https://piston-meta.mojang.com/v1/packages/{checksum}/{id}.json")
}

fn hash(value: &str) -> Result<String, String> {
    if value.len() != 40
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("Invalid lowercase SHA1 pin".into());
    }
    Ok(value.to_owned())
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Missing metadata string: {key}"))
}

fn number(value: &Value, key: &str) -> Result<u64, String> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("Missing metadata integer: {key}"))
}

fn size(value: &Value) -> Result<u64, String> {
    let size = number(value, "size")?;
    if size == 0 || size > MAX_FILE_BYTES {
        return Err("Artifact size exceeds its positive bound".into());
    }
    Ok(size)
}

fn sha1(bytes: &[u8]) -> String {
    format!("{:x}", Sha1::digest(bytes))
}
fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// serde_json validates syntax; this second bounded pass prevents silent key replacement.
fn json(bytes: &[u8], limit: usize) -> Result<Value, String> {
    if bytes.is_empty() || bytes.len() > limit {
        return Err("Metadata JSON exceeds its bounded size".into());
    }
    let value = serde_json::from_slice(bytes).map_err(|e| format!("Invalid metadata JSON: {e}"))?;
    let mut scan = UniqueJson {
        bytes,
        at: 0,
        nodes: 0,
    };
    scan.value(0)?;
    scan.space();
    if scan.at != bytes.len() {
        return Err("Trailing metadata JSON".into());
    }
    Ok(value)
}

struct UniqueJson<'a> {
    bytes: &'a [u8],
    at: usize,
    nodes: usize,
}
impl UniqueJson<'_> {
    fn space(&mut self) {
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }
    fn string(&mut self) -> Result<(usize, usize), String> {
        let start = self.at;
        if self.bytes.get(self.at) != Some(&b'"') {
            return Err("Invalid metadata JSON string".into());
        }
        self.at += 1;
        while let Some(byte) = self.bytes.get(self.at) {
            self.at += 1;
            if *byte == b'"' {
                return Ok((start, self.at));
            }
            if *byte == b'\\' {
                self.at += 1;
            }
        }
        Err("Unterminated metadata JSON string".into())
    }
    fn value(&mut self, depth: usize) -> Result<(), String> {
        self.nodes += 1;
        if depth > 32 || self.nodes > 1_000_000 {
            return Err("Metadata JSON structure exceeds its bound".into());
        }
        self.space();
        match self.bytes.get(self.at).copied() {
            Some(b'{') => {
                self.at += 1;
                self.space();
                let mut keys = BTreeSet::new();
                while self.bytes.get(self.at) != Some(&b'}') {
                    self.space();
                    let (start, end) = self.string()?;
                    let key: String = serde_json::from_slice(&self.bytes[start..end])
                        .map_err(|e| e.to_string())?;
                    if key.len() > 512 || !keys.insert(key) {
                        return Err("Duplicate or oversized metadata JSON key".into());
                    }
                    self.space();
                    if self.bytes.get(self.at) != Some(&b':') {
                        return Err("Invalid metadata JSON object".into());
                    }
                    self.at += 1;
                    self.value(depth + 1)?;
                    self.space();
                    if self.bytes.get(self.at) == Some(&b',') {
                        self.at += 1;
                    } else {
                        break;
                    }
                }
                if self.bytes.get(self.at) != Some(&b'}') {
                    return Err("Invalid metadata JSON object end".into());
                }
                self.at += 1;
            }
            Some(b'[') => {
                self.at += 1;
                self.space();
                while self.bytes.get(self.at) != Some(&b']') {
                    self.value(depth + 1)?;
                    self.space();
                    if self.bytes.get(self.at) == Some(&b',') {
                        self.at += 1;
                    } else {
                        break;
                    }
                }
                if self.bytes.get(self.at) != Some(&b']') {
                    return Err("Invalid metadata JSON array end".into());
                }
                self.at += 1;
            }
            Some(b'"') => {
                self.string()?;
            }
            Some(_) => {
                while self
                    .bytes
                    .get(self.at)
                    .is_some_and(|b| !b.is_ascii_whitespace() && !b",]}".contains(b))
                {
                    self.at += 1;
                }
            }
            None => return Err("Incomplete metadata JSON".into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> (Pins, Value, Vec<u8>) {
        let mut objects = serde_json::Map::new();
        for name in REQUIRED_ASSETS.iter().copied().chain([
            "minecraft/lang/original_fixture.json",
            "minecraft/sounds/music/original_fixture.ogg",
        ]) {
            let original = format!("original synthetic metadata fixture: {name}");
            objects.insert(
                name.into(),
                json!({"hash": sha1(original.as_bytes()), "size": original.len()}),
            );
        }
        let index = serde_json::to_vec(&json!({"objects": objects})).unwrap();
        let client = sha1(b"original client descriptor fixture");
        let server = sha1(b"original server descriptor fixture");
        let mut libraries = Vec::new();
        for n in 0..5 {
            let path = format!("org/ugnstudios/fixture/common{n}/1.0/common{n}-1.0.jar");
            libraries.push(json!({"name": format!("org.ugnstudios.fixture:common{n}:1.0"), "downloads": {"artifact": {
                "path": path, "url": format!("https://libraries.minecraft.net/{path}"), "sha1": sha1(format!("original common fixture {n}").as_bytes()), "size": 17
            }}}));
        }
        libraries.push(json!({"name":"org.original:fixture:1.0:natives-linux", "downloads":{"artifact":{"path":"never-download-native.jar"}}}));
        libraries.push(json!({"name":"org.original:fixture-linux:1.0", "rules":[{"action":"allow","os":{"name":"linux"}}]}));
        libraries.push(json!({"name":"org.original:fixture-natives-linux:1.0"}));
        let manifest = json!({"id":"26.3","javaVersion":{"majorVersion":25}, "downloads":{
            "client":{"sha1":client,"size":41,"url":format!("https://piston-data.mojang.com/v1/objects/{client}/client.jar")},
            "server":{"sha1":server,"size":43,"url":format!("https://piston-data.mojang.com/v1/objects/{server}/server.jar")}},
            "libraries":libraries,"assetIndex":{"id":"34","sha1":sha1(&index),"size":index.len(),"url":metadata_url(&sha1(&index),"34")}});
        let checksum = sha1(&serde_json::to_vec(&manifest).unwrap());
        let pins = Pins {
            version: "26.3".into(),
            java_major: 25,
            primary_manifest: checksum.clone(),
            manifests: BTreeSet::from([checksum]),
            client,
            server,
        };
        (pins, manifest, index)
    }

    fn accepted(pins: &mut Pins, manifest: &Value) -> Vec<u8> {
        let bytes = serde_json::to_vec(manifest).unwrap();
        pins.manifests.insert(sha1(&bytes));
        bytes
    }

    fn replace_index(manifest: &mut Value, index: &Value) -> Vec<u8> {
        let bytes = serde_json::to_vec(index).unwrap();
        manifest["assetIndex"]["sha1"] = json!(sha1(&bytes));
        manifest["assetIndex"]["size"] = json!(bytes.len());
        manifest["assetIndex"]["url"] = json!(metadata_url(&sha1(&bytes), "34"));
        bytes
    }

    #[test]
    fn complete_plan_keeps_every_common_library_and_only_non_audio_inputs() {
        let (pins, manifest, index) = fixture();
        let bytes = serde_json::to_vec(&manifest).unwrap();
        let plan = manifest_with_pins(&bytes, &pins).unwrap();
        assert_eq!(plan.asset_index().relative_path, "assets/indexes/34.json");
        let plan = plan.finish(&index).unwrap();
        assert_eq!(
            plan.downloads
                .iter()
                .filter(|d| d.kind == DownloadKind::Library)
                .count(),
            5
        );
        assert_eq!(
            plan.downloads
                .iter()
                .filter(|d| d.kind == DownloadKind::AssetObject)
                .count(),
            REQUIRED_ASSETS.len() + 1
        );
        assert_eq!(plan.inputs.version_json, "versions/26.3/26.3.json");
        assert_eq!(plan.inputs.client_jar, "versions/26.3/26.3.jar");
        assert_eq!(plan.inputs.server_jar, "server/26.3/server.jar");
        assert_eq!(plan.inputs.libraries_dir, "libraries");
        assert_eq!(plan.inputs.assets_dir, "assets");
        assert_eq!(
            plan.total_bytes,
            plan.downloads.iter().map(|d| d.size).sum::<u64>()
        );
        assert_eq!(plan.manifest_sha256, sha256(&bytes));
        assert_eq!(plan.asset_index_sha256, sha256(&index));
        let audio_hash = sha1(
            b"original synthetic metadata fixture: minecraft/sounds/music/original_fixture.ogg",
        );
        assert!(
            plan.downloads
                .iter()
                .all(|d| d.sha1 != audio_hash && !d.relative_path.contains("native"))
        );
        let structural = sha1(b"original synthetic metadata fixture: minecraft/sounds.json");
        assert!(plan.downloads.iter().any(|d| d.sha1 == structural));
    }

    #[test]
    fn known_republished_metadata_is_byte_pinned_and_index_pair_is_exact() {
        let (mut pins, mut manifest, index) = fixture();
        let original = serde_json::to_vec(&manifest).unwrap();
        manifest["original_fixture_republication"] = json!(2);
        let republished = accepted(&mut pins, &manifest);
        assert!(
            manifest_with_pins(&original, &pins)
                .unwrap()
                .finish(&index)
                .is_ok()
        );
        assert!(
            manifest_with_pins(&republished, &pins)
                .unwrap()
                .finish(&index)
                .is_ok()
        );
        let mut changed = republished.clone();
        changed.push(b' ');
        assert!(manifest_with_pins(&changed, &pins).is_err());
        let mut changed_index = index.clone();
        changed_index.push(b' ');
        assert!(
            manifest_with_pins(&republished, &pins)
                .unwrap()
                .finish(&changed_index)
                .is_err()
        );
        for key in ["client", "server"] {
            let mut changed = manifest.clone();
            changed["downloads"][key]["sha1"] = json!(sha1(b"another original descriptor"));
            let bytes = accepted(&mut pins, &changed);
            assert!(manifest_with_pins(&bytes, &pins).is_err());
        }
        manifest["id"] = json!("not-the-pinned-version");
        let bytes = accepted(&mut pins, &manifest);
        assert!(manifest_with_pins(&bytes, &pins).is_err());
    }

    #[test]
    fn hostile_urls_paths_links_duplicates_and_sizes_never_form_a_plan() {
        for url in [
            "http://libraries.minecraft.net/x",
            "https://libraries.minecraft.net.evil.invalid/x",
            "https://user@libraries.minecraft.net/x",
            "https://libraries.minecraft.net:443/x",
            "https://libraries.minecraft.net/x?token=fixture",
            "https://libraries.minecraft.net/%2e%2e/x",
        ] {
            let (mut pins, mut manifest, _) = fixture();
            manifest["libraries"][0]["downloads"]["artifact"]["url"] = json!(url);
            let bytes = accepted(&mut pins, &manifest);
            assert!(manifest_with_pins(&bytes, &pins).is_err(), "{url}");
        }
        for bad in [
            "../outside.jar",
            "/absolute.jar",
            "x\\escape.jar",
            "x:drive.jar",
        ] {
            let (mut pins, mut manifest, _) = fixture();
            manifest["libraries"][0]["downloads"]["artifact"]["path"] = json!(bad);
            let bytes = accepted(&mut pins, &manifest);
            assert!(manifest_with_pins(&bytes, &pins).is_err(), "{bad}");
        }
        for key in ["link", "target", "symlink"] {
            let (mut pins, mut manifest, _) = fixture();
            manifest["libraries"][0]["downloads"]["artifact"][key] = json!("private-account-store");
            let bytes = accepted(&mut pins, &manifest);
            assert!(manifest_with_pins(&bytes, &pins).is_err());
        }
        let (mut pins, mut manifest, _) = fixture();
        manifest["downloads"]["client"]["size"] = json!(u64::MAX);
        let bytes = accepted(&mut pins, &manifest);
        assert!(manifest_with_pins(&bytes, &pins).is_err());
        let (mut pins, mut manifest, _) = fixture();
        let duplicate = manifest["libraries"][0].clone();
        manifest["libraries"]
            .as_array_mut()
            .unwrap()
            .push(duplicate);
        let bytes = accepted(&mut pins, &manifest);
        assert!(manifest_with_pins(&bytes, &pins).is_err());
    }

    #[test]
    fn audio_aliases_private_layout_and_conflicting_objects_are_refused() {
        for attack in [
            "audio-alias",
            "metadata-audio-alias",
            "size-conflict",
            "traversal",
            "link",
            "virtual",
        ] {
            let (mut pins, mut manifest, bytes) = fixture();
            let mut index: Value = serde_json::from_slice(&bytes).unwrap();
            let font = index["objects"]["minecraft/font/unifont.zip"].clone();
            match attack {
                "audio-alias" => {
                    index["objects"]["minecraft/music/original_fixture.ogg"] = font;
                }
                "metadata-audio-alias" => {
                    let structural = index["objects"]["minecraft/sounds.json"].clone();
                    index["objects"]["minecraft/sounds/original_fixture.ogg"] = structural;
                }
                "size-conflict" => {
                    let mut changed = font;
                    changed["size"] = json!(123456);
                    index["objects"]["minecraft/lang/shared.json"] = changed;
                }
                "traversal" => {
                    index["objects"]["minecraft/font/../private.json"] = font;
                }
                "link" => {
                    index["objects"]["minecraft/font/unifont.zip"]["target"] =
                        json!("../accounts.json");
                }
                "virtual" => {
                    index["virtual"] = json!(true);
                }
                _ => unreachable!(),
            }
            let index = replace_index(&mut manifest, &index);
            let manifest = accepted(&mut pins, &manifest);
            assert!(
                manifest_with_pins(&manifest, &pins)
                    .unwrap()
                    .finish(&index)
                    .is_err(),
                "{attack}"
            );
        }
    }

    #[test]
    fn duplicate_json_keys_bounds_and_download_collisions_are_explicit_errors() {
        let (mut pins, manifest, _) = fixture();
        let mut duplicate = serde_json::to_string(&manifest).unwrap();
        duplicate.insert_str(1, "\"id\":\"26.3\",");
        pins.manifests.insert(sha1(duplicate.as_bytes()));
        assert!(
            manifest_with_pins(duplicate.as_bytes(), &pins)
                .err()
                .unwrap()
                .contains("Duplicate")
        );
        assert!(
            json(br#"{"objects":{"same":1,"\u0073ame":2}}"#, 1024)
                .unwrap_err()
                .contains("Duplicate")
        );
        assert!(json(&vec![b' '; MAX_INDEX_BYTES + 1], MAX_INDEX_BYTES).is_err());
        let artifact = Download {
            kind: DownloadKind::Library,
            relative_path: "libraries/original.jar".into(),
            url: "https://libraries.minecraft.net/original.jar".into(),
            sha1: sha1(b"fixture"),
            size: 17,
        };
        let mut collision = artifact.clone();
        collision.relative_path = "LIBRARIES/original.jar".into();
        assert!(checked_downloads(vec![artifact.clone(), collision]).is_err());
        let mut descendant = artifact.clone();
        descendant.relative_path = "libraries/original.jar/child.jar".into();
        assert!(checked_downloads(vec![descendant, artifact]).is_err());
        assert!(!non_audio_asset("minecraft/font/original.OGG"));
        assert!(non_audio_asset("minecraft/sounds.json"));
        assert!(!non_audio_asset("Minecraft/sounds.json"));
        assert!(!non_audio_asset("minecraft/sounds/original_fixture.json"));
        assert!(!non_audio_asset("minecraft/font/music/original.json"));
        assert!(!non_audio_asset("minecraft/resourcepacks/unknown.zip"));
    }
}
