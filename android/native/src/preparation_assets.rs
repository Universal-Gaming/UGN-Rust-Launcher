//! APK asset streaming and app-private preparation paths; no account storage.
use crate::preparation_files::{Runtime, check, digest, private_path};
use crate::preparation_manifest::{DataFile, Manifest, relative};
use horizon_prepare::CancellationToken;
use jni::JNIEnv;
use jni::objects::{GlobalRef, JObject, JString};
use sha2::{Digest, Sha256};
use std::ffi::{CString, c_char, c_int, c_void};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[link(name = "android")]
unsafe extern "C" {
    fn AAssetManager_fromJava(
        env: *mut jni::sys::JNIEnv,
        manager: jni::sys::jobject,
    ) -> *mut c_void;
    fn AAssetManager_open(manager: *mut c_void, name: *const c_char, mode: c_int) -> *mut c_void;
    fn AAsset_getLength64(asset: *mut c_void) -> i64;
    fn AAsset_read(asset: *mut c_void, output: *mut c_void, bytes: usize) -> c_int;
    fn AAsset_close(asset: *mut c_void);
}

fn string(env: &mut JNIEnv<'_>, object: JObject<'_>) -> Result<String, String> {
    let object = JString::from(object);
    let value = env
        .get_string(&object)
        .map_err(|_| "Android storage string unavailable")?;
    Ok(value
        .to_str()
        .map_err(|_| "Invalid Android storage string")?
        .to_owned())
}

pub(crate) struct ContextPaths {
    pub no_backup: PathBuf,
    pub native: PathBuf,
    pub stage: PathBuf,
    pub available: u64,
}

fn context_file<'local>(
    env: &mut JNIEnv<'local>,
    context: &JObject<'_>,
    method: &str,
) -> Result<JObject<'local>, String> {
    env.call_method(context, method, "()Ljava/io/File;", &[])
        .and_then(|value| value.l())
        .map_err(|_| "App-private storage unavailable".into())
}

pub(crate) fn context_paths(
    env: &mut JNIEnv<'_>,
    context: &JObject<'_>,
    stage: &str,
) -> Result<ContextPaths, String> {
    let package = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])
        .and_then(|value| value.l())
        .map_err(|_| "Android package unavailable")?;
    if string(env, package)? != "com.ugnstudios.worlds" {
        return Err("Unexpected preparation application".into());
    }
    let info = env
        .call_method(
            context,
            "getApplicationInfo",
            "()Landroid/content/pm/ApplicationInfo;",
            &[],
        )
        .and_then(|value| value.l())
        .map_err(|_| "Android application info unavailable")?;
    let uid = env
        .get_field(&info, "uid", "I")
        .and_then(|value| value.i())
        .map_err(|_| "Android application UID unavailable")?;
    let own_uid = env
        .call_static_method("android/os/Process", "myUid", "()I", &[])
        .and_then(|value| value.i())
        .map_err(|_| "Android process UID unavailable")?;
    if uid != own_uid {
        return Err("Unexpected preparation application UID".into());
    }
    let native_object = env
        .get_field(&info, "nativeLibraryDir", "Ljava/lang/String;")
        .and_then(|value| value.l())
        .map_err(|_| "Installed native directory unavailable")?;
    let native = PathBuf::from(string(env, native_object)?);
    let native =
        std::fs::canonicalize(native).map_err(|_| "Installed native directory unavailable")?;
    let files = context_file(env, context, "getFilesDir")?;
    let no_backup = context_file(env, context, "getNoBackupFilesDir")?;
    let available = env
        .call_method(&no_backup, "getUsableSpace", "()J", &[])
        .and_then(|value| value.j())
        .map_err(|_| "App-private storage capacity unavailable")?;
    let canonical = |env: &mut JNIEnv<'_>, file: &JObject<'_>| -> Result<PathBuf, String> {
        let value = env
            .call_method(file, "getCanonicalPath", "()Ljava/lang/String;", &[])
            .and_then(|value| value.l())
            .map_err(|_| "App-private path unavailable")?;
        let path = PathBuf::from(string(env, value)?);
        if !path.is_absolute() || !path.is_dir() {
            return Err("App-private path unavailable".into());
        }
        Ok(path)
    };
    let files = canonical(env, &files)?;
    let no_backup = canonical(env, &no_backup)?;
    if files.parent() != no_backup.parent() || !native.is_dir() {
        return Err("Android storage layout differs".into());
    }
    let stage = PathBuf::from(stage);
    let name = stage
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or("Invalid preparation stage")?;
    let uuid = name
        .strip_prefix(".prepare-")
        .ok_or("Unowned preparation stage")?;
    if uuid.len() != 36
        || !uuid.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
        || stage.parent() != Some(files.join("resources").as_path())
        || std::fs::canonicalize(&stage).ok().as_deref() != Some(stage.as_path())
        || !stage.is_dir()
    {
        return Err("Unowned or linked preparation stage".into());
    }
    Ok(ContextPaths {
        no_backup,
        native,
        stage,
        available: available.max(0) as u64,
    })
}

pub(crate) struct Assets {
    manager: *mut c_void,
    _owner: GlobalRef,
}

struct Asset<'a> {
    handle: *mut c_void,
    _manager: &'a Assets,
}

impl Drop for Asset<'_> {
    fn drop(&mut self) {
        // SAFETY: this handle came from AAssetManager_open and is closed once.
        unsafe { AAsset_close(self.handle) };
    }
}

impl Read for Asset<'_> {
    fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
        // SAFETY: output is live/writable and this object owns the open asset.
        let count = unsafe { AAsset_read(self.handle, output.as_mut_ptr().cast(), output.len()) };
        if count < 0 {
            Err(std::io::Error::other("APK asset read failed"))
        } else {
            Ok(count as usize)
        }
    }
}

impl Assets {
    pub(crate) fn new(env: &mut JNIEnv<'_>, context: &JObject<'_>) -> Result<Self, String> {
        let manager = env
            .call_method(
                context,
                "getAssets",
                "()Landroid/content/res/AssetManager;",
                &[],
            )
            .and_then(|value| value.l())
            .map_err(|_| "APK assets unavailable")?;
        let owner = env
            .new_global_ref(&manager)
            .map_err(|_| "APK asset reference unavailable")?;
        // SAFETY: env is the current JNI environment; owner keeps manager alive.
        let native = unsafe { AAssetManager_fromJava(env.get_raw(), manager.as_raw()) };
        if native.is_null() {
            return Err("APK asset manager unavailable".into());
        }
        Ok(Self {
            manager: native,
            _owner: owner,
        })
    }

    fn open(&self, name: &str) -> Result<Asset<'_>, String> {
        if !relative(name) || !name.starts_with("ugn-preparation/") {
            return Err("Unsafe APK asset path".into());
        }
        let name = CString::new(name).map_err(|_| "Unsafe APK asset path")?;
        // SAFETY: manager is retained by _owner; name is a live C string. Mode2 is STREAMING.
        let handle = unsafe { AAssetManager_open(self.manager, name.as_ptr(), 2) };
        if handle.is_null() {
            return Err("Bundled preparation runtime unavailable".into());
        }
        Ok(Asset {
            handle,
            _manager: self,
        })
    }

    pub(crate) fn bytes(&self, name: &str, max: usize) -> Result<Vec<u8>, String> {
        let asset = self.open(name)?;
        // SAFETY: the scoped asset is open and exclusively owned here.
        let length = unsafe { AAsset_getLength64(asset.handle) };
        if length <= 0 || length as u64 > max as u64 {
            return Err("APK metadata exceeds its bound".into());
        }
        let mut bytes = Vec::new();
        asset
            .take(max as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "APK metadata unreadable")?;
        if bytes.len() as i64 != length {
            return Err("APK metadata length changed".into());
        }
        Ok(bytes)
    }

    pub(crate) fn install(
        &self,
        root: &Path,
        item: &DataFile,
        token: &CancellationToken,
    ) -> Result<(), String> {
        check(token)?;
        let path = private_path(root, &item.path, true)?;
        if path.is_file() && digest(&path, token)? == (item.sha256.clone(), item.bytes) {
            if item.bytes >= 4 {
                let mut magic = [0; 4];
                std::fs::File::open(&path)
                    .and_then(|mut input| input.read_exact(&mut magic))
                    .map_err(|_| "Preparation data unreadable")?;
                if &magic == b"\x7fELF" {
                    return Err("Executable bytes found in writable data".into());
                }
            }
            return Ok(());
        }
        if path.exists() && !path.is_file() {
            return Err("Preparation data destination is not a file".into());
        }
        let mut asset = self.open(&item.asset)?;
        // SAFETY: asset is open for this scope.
        if unsafe { AAsset_getLength64(asset.handle) } != item.bytes as i64 {
            return Err("APK data length differs".into());
        }
        let mut output =
            tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing data parent")?)
                .map_err(|_| "Preparation data unavailable")?;
        let mut hash = Sha256::new();
        let mut total = 0u64;
        let mut magic = Vec::with_capacity(4);
        let mut block = [0; 64 * 1024];
        loop {
            check(token)?;
            let n = asset.read(&mut block).map_err(|_| "APK data unreadable")?;
            if n == 0 {
                break;
            }
            if magic.len() < 4 {
                magic.extend_from_slice(&block[..n.min(4 - magic.len())]);
            }
            if magic.as_slice() == b"\x7fELF" {
                return Err("Executable bytes cannot be installed in writable data".into());
            }
            total = total.checked_add(n as u64).ok_or("APK data overflow")?;
            if total > item.bytes {
                return Err("APK data exceeded its inventory".into());
            }
            hash.update(&block[..n]);
            output
                .write_all(&block[..n])
                .map_err(|_| "Preparation data write failed")?;
        }
        if total != item.bytes || format!("{:x}", hash.finalize()) != item.sha256 {
            return Err("APK data hash differs".into());
        }
        check(token)?;
        output
            .as_file()
            .sync_all()
            .map_err(|_| "Preparation data sync failed")?;
        output
            .persist(&path)
            .map_err(|_| "Preparation data publication failed")?;
        Ok(())
    }
}

pub(crate) fn runtime_manifest(assets: &Assets, abi: &str) -> Result<(Manifest, String), String> {
    let bytes = assets.bytes(
        &format!("ugn-preparation/{abi}/manifest.json"),
        4 * 1024 * 1024,
    )?;
    let manifest = Manifest::parse(&bytes, abi)?;
    let source = assets.bytes(
        &format!("ugn-preparation/{abi}/source-build-proof.json"),
        4 * 1024 * 1024,
    )?;
    let smoke = assets.bytes(
        &format!("ugn-preparation/{abi}/runtime-smoke-proof.json"),
        16 * 1024,
    )?;
    manifest.verify_receipts(&source, &smoke)?;
    let key = format!("{:x}", Sha256::digest(&bytes));
    Ok((manifest, key))
}

pub(crate) fn install_runtime(
    assets: &Assets,
    no_backup: &Path,
    native: &Path,
    manifest: &Manifest,
    key: &str,
    token: &CancellationToken,
) -> Result<Runtime, String> {
    check(token)?;
    let base = private_path(no_backup, &format!("ugn-preparation/{key}/sentinel"), true)?
        .parent()
        .unwrap()
        .to_path_buf();
    for name in ["runtime", "preparer", "inputs", "minecraft-empty"] {
        let path = base.join(name);
        if !path.exists() {
            std::fs::create_dir(&path).map_err(|_| "Preparation home unavailable")?;
        }
        if std::fs::canonicalize(&path).ok().as_deref() != Some(path.as_path()) {
            return Err("Linked preparation home refused".into());
        }
    }
    let home = base.join("runtime");
    let root = base.join("preparer");
    for item in manifest.data() {
        assets.install(&home, item, token)?;
    }
    for item in manifest.preparer() {
        assets.install(&root, item, token)?;
    }
    for item in manifest.native() {
        check(token)?;
        let installed = native.join(&item.installed_name);
        if std::fs::canonicalize(&installed).ok().as_deref() != Some(installed.as_path())
            || digest(&installed, token)? != (item.sha256.clone(), item.bytes)
        {
            return Err("Installed runtime code differs".into());
        }
        let parent = Path::new(&item.path)
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty());
        let check_path = parent.map_or_else(
            || ".ugn-parent-check".into(),
            |parent| format!("{}/.ugn-parent-check", parent.display()),
        );
        private_path(&home, &check_path, true)?;
        let link = home.join(&item.path);
        if let Ok(metadata) = std::fs::symlink_metadata(&link) {
            if !metadata.file_type().is_symlink()
                || std::fs::read_link(&link).ok().as_deref() != Some(installed.as_path())
            {
                return Err("Runtime link differs".into());
            }
        } else {
            std::os::unix::fs::symlink(&installed, &link)
                .map_err(|_| "Runtime link unavailable")?;
        }
    }
    if !horizon_prepare::exporters::available(&root) {
        return Err("Verified original exporter bundle unavailable".into());
    }
    let embedded = horizon_prepare::java::EmbeddedRuntime::new(
        native.join(manifest.launcher()),
        home,
        native.to_path_buf(),
    )?;
    Ok(Runtime {
        root,
        cache: base.join("inputs"),
        empty_minecraft: base.join("minecraft-empty"),
        embedded: Some(embedded),
    })
}
