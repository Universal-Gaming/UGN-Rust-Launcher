//! Per-user setup on Windows, no administrator needed.
//!
//! `horizon-launcher-setup.exe` validates its adjacent public payload and installs all
//! runtime files to `%LOCALAPPDATA%\Programs\UGN Rust Launcher`,
//! makes the Start menu shortcut (and the desktop one if asked) and the Uninstall entry under HKCU,
//! and starts the installed copy. `horizon-launcher.exe uninstall` takes it all away again: the
//! launcher's data folder only when asked, the game's folder never.
//!
//! Nothing here deletes a folder it didn't make: new installs use "UGN Rust Launcher";
//! existing "UGN Worlds Launcher" folders are reused ([`folder_for`]). `remove_dir` only takes an empty one.
//!
//! Command lines (handled in `main` before the CLI parser, so MCP never sees them):
//! `horizon-launcher-setup.exe` (window), `... setup --quiet [--dir <folder>] [--desktop-shortcut]`,
//! `horizon-launcher.exe uninstall` (window), `... uninstall --quiet [--remove-data]`.
use crate::backend;
use crate::data_location::{self, Roots};
use crate::launcher_updates;
use crate::shortcut;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

mod payload;
mod prerequisites;

pub const APP_NAME: &str = "UGN Rust Launcher";
const LEGACY_APP_NAME: &str = "UGN Worlds Launcher";
const BINARY: &str = "horizon-launcher.exe";
const PUBLISHER: &str = "UGN Studios";
const ABOUT_URL: &str = horizon_addresses::UGN_WEBSITE;
const UNINSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UGNWorldsLauncher";
const OWN_KEY: &str = r"Software\UGN Studios\Launcher";
const ASIDE_PREFIX: &str = "horizon-launcher-uninstall-";

pub use crate::setup_args::Mode;
use crate::setup_args::{classify, Invocation};

/// The parts of the work, for the progress line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Uninstall: asking a running launcher to quit.
    Closing,
    Files,
    Shortcuts,
    Registry,
    Removing,
    Data,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Where the launcher goes (always a folder called "UGN Rust Launcher").
    pub dir: PathBuf,
    pub desktop: bool,
    /// Uninstall only: also delete the launcher's data folder.
    pub remove_data: bool,
}

impl Options {
    /// The folder of an earlier install if there is one, else the default.
    pub fn new() -> Self {
        Self {
            dir: installed().map(|i| i.dir).unwrap_or_else(default_dir),
            desktop: true,
            remove_data: false,
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Installed {
    pub dir: PathBuf,
    pub version: String,
}

fn args() -> Vec<String> {
    std::env::args().skip(1).collect()
}

/// Whether this binary is the setup: its file name starts with `horizon-launcher-setup` (the
/// release workflow copies the launcher under that name). `HORIZON_LAUNCHER_SETUP=1` forces it,
/// for screenshots and tests.
pub fn is_setup_exe() -> bool {
    if std::env::var_os("HORIZON_LAUNCHER_SETUP").is_some_and(|v| v.to_string_lossy() == "1") {
        return true;
    }
    backend::exe_path()
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.to_ascii_lowercase().starts_with("horizon-launcher-setup"))
}

/// The window to open instead of the launcher: the wizard for the setup exe started without
/// arguments, the uninstaller for `uninstall`. None: this is the launcher.
pub fn window_mode() -> Option<Mode> {
    match invocation() {
        Invocation::Window(mode) => Some(mode),
        _ => None,
    }
}

fn invocation() -> Invocation {
    classify(&args(), is_setup_exe())
}

/// `%LOCALAPPDATA%\Programs\UGN Rust Launcher`; `HORIZON_LAUNCHER_SETUP_DIR` replaces it (tests).
pub fn default_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HORIZON_LAUNCHER_SETUP_DIR").filter(|d| !d.is_empty()) {
        return folder_for(Path::new(&dir));
    }
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Programs")
        .join(APP_NAME)
}

/// Use the current product folder, preserving a selected legacy installation
/// folder rather than appending a new product folder inside it.
pub fn folder_for(chosen: &Path) -> PathBuf {
    if chosen.file_name().is_some_and(|n| {
        n.eq_ignore_ascii_case(APP_NAME) || n.eq_ignore_ascii_case(LEGACY_APP_NAME)
    }) {
        chosen.to_path_buf()
    } else {
        chosen.join(APP_NAME)
    }
}

/// The install this account has, if its launcher is still there.
pub fn installed() -> Option<Installed> {
    let installed = registered()?;
    installed_executable(&installed.dir)
        .is_ok()
        .then_some(installed)
}

/// The install this account has in the registry, even if its launcher is gone (a removal still
/// clears the keys and the shortcuts then).
fn registered() -> Option<Installed> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(OWN_KEY, KEY_READ)
        .ok()?;
    let dir: String = key.get_value("InstallDir").ok()?;
    let version: String = key.get_value("Version").unwrap_or_default();
    Some(Installed {
        dir: PathBuf::from(dir),
        version,
    })
}

pub fn installed_exe() -> Option<PathBuf> {
    installed_executable(&registered()?.dir).ok()
}

fn installed_executable(dir: &Path) -> io::Result<PathBuf> {
    // CreateProcessW needs the verbatim spelling for a long executable path.
    // Keep this canonical result out of displayed and registered directories.
    let executable = fs::canonicalize(dir.join(BINARY))?;
    if fs::metadata(&executable)?.is_file() {
        Ok(executable)
    } else {
        Err(io::Error::from(io::ErrorKind::InvalidInput))
    }
}

fn start_menu_link() -> Option<PathBuf> {
    start_menu_link_named(APP_NAME)
}

fn start_menu_link_named(name: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| {
        PathBuf::from(a)
            .join(r"Microsoft\Windows\Start Menu\Programs")
            .join(format!("{name}.lnk"))
    })
}

fn desktop_link() -> Option<PathBuf> {
    shortcut::desktop_dir().map(|d| d.join(format!("{APP_NAME}.lnk")))
}

fn write_link(path: &Path, exe: &Path) -> io::Result<()> {
    shortcut::write_windows_link(path, exe, "", APP_NAME).map_err(io::Error::other)
}

/// Only the shell's actual target identifies an owned shortcut. Descriptions,
/// arguments, icon paths and similarly named backups cannot establish ownership.
fn points_to(link: &Path, exe: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
    let Some((target, expected)) = shortcut::windows_target(link)
        .and_then(|target| target.canonicalize().ok())
        .zip(exe.canonicalize().ok())
    else {
        return false;
    };
    if !expected.is_file() {
        return false;
    }
    let target: Vec<u16> = target.as_os_str().encode_wide().collect();
    let expected: Vec<u16> = expected.as_os_str().encode_wide().collect();
    // SAFETY: both lengths describe their live UTF-16 buffers. Windows ordinal
    // case matching preserves non-ASCII paths without lossy string conversion.
    unsafe {
        CompareStringOrdinal(
            target.as_ptr(),
            target.len() as i32,
            expected.as_ptr(),
            expected.len() as i32,
            1,
        ) == CSTR_EQUAL
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .trim_end_matches('\\')
        .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\'))
}

/// Puts `src` at `dest` while retaining the exact previous image for rollback.
/// A running image can be renamed but may remain in its owned backup path until
/// it exits; startup never guesses ownership from that backup's filename.
fn place(src: &Path, dest: &Path) -> io::Result<()> {
    let dir = dest
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no folder"))?;
    // tempfile's Windows persistence calls Win32 directly. Canonicalisation
    // supplies the verbatim prefix required when random staging names exceed MAX_PATH.
    let dir = fs::canonicalize(dir)?;
    let dest = dir.join(dest.file_name().unwrap_or_default());
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    // The same lock as a self-update: the startup cleanup leaves this one's files alone.
    let _lock =
        backend::lock_update(&backend::update_lock_file(&dest)).map_err(io::Error::other)?;
    let mut staged = tempfile::Builder::new()
        .prefix(&format!("{name}.update-"))
        .tempfile_in(&dir)?;
    let mut source = fs::File::open(src)?;
    io::copy(&mut source, staged.as_file_mut())?;
    staged.as_file_mut().sync_all()?;
    drop(source);
    let staged = staged.into_temp_path();
    let mut backup = tempfile::Builder::new()
        .prefix(&format!("{name}.old-"))
        .tempfile_in(&dir)?
        .into_temp_path();
    let old = match fs::rename(&dest, &backup) {
        Ok(()) => {
            // A rollback failure must retain the previous image, including a
            // running one, rather than letting TempPath try to delete it.
            backup.disable_cleanup(true);
            Some(backup)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    // Persist clears Windows' temporary-file attribute before placing the final image.
    if let Err(failed) = staged.persist(&dest) {
        let error = failed.error;
        let _staged = failed.path;
        if let Some(old) = &old {
            if let Err(rollback) = fs::rename(old, &dest) {
                return Err(io::Error::other(crate::i18n::trf(
                    "{error}; restoring the previous image failed: {rollback}. Preserved at {path}",
                    &[
                        ("error", &error.to_string()),
                        ("rollback", &rollback.to_string()),
                        ("path", &old.display().to_string()),
                    ],
                )));
            }
        }
        return Err(error);
    }
    if let Some(old) = old {
        // Only the exact image moved above is ours. A running image may remain
        // until it exits; unrelated files matching historical suffixes stay put.
        let _ = fs::remove_file(&old);
    }
    Ok(())
}

fn size_kb(exe: &Path) -> u32 {
    fs::metadata(exe).map_or(0, |m| (m.len() / 1024) as u32)
}

fn register(dir: &Path, exe: &Path, version: &str) -> io::Result<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(UNINSTALL_KEY)?;
    let exe_s = exe.to_string_lossy().to_string();
    let text = |name: &str, value: &str| key.set_value(name, &value.to_string());
    text("DisplayName", APP_NAME)?;
    text("DisplayVersion", version)?;
    text("Publisher", PUBLISHER)?;
    text("InstallLocation", &dir.to_string_lossy())?;
    text("DisplayIcon", &format!("{exe_s},0"))?;
    text("UninstallString", &format!("\"{exe_s}\" uninstall"))?;
    text(
        "QuietUninstallString",
        &format!("\"{exe_s}\" uninstall --quiet"),
    )?;
    text("URLInfoAbout", ABOUT_URL)?;
    text(
        "InstallDate",
        &chrono::Local::now().format("%Y%m%d").to_string(),
    )?;
    key.set_value("EstimatedSize", &size_kb(exe))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)?;
    let (own, _) = hkcu.create_subkey(OWN_KEY)?;
    own.set_value("InstallDir", &dir.to_string_lossy().to_string())?;
    own.set_value("Version", &version.to_string())?;
    Ok(())
}

/// Moves the running launcher out of `dir` so the folder can go: into %TEMP% when it is on the
/// same drive, else beside `dir` as a hidden file (a rename never crosses volumes: os error 17).
/// Windows deletes it at restart when allowed. Otherwise this exact temporary image may remain
/// for manual removal after exit; later setup never guesses ownership from a filename prefix.
fn step_aside(own: &Path, dir: &Path) -> io::Result<()> {
    let temp = std::env::temp_dir();
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no folder to step aside to");
    for place in crate::uninstall_aside::aside_dirs(&dir.to_string_lossy(), &temp.to_string_lossy())
    {
        match move_aside_in(own, Path::new(&place)) {
            Ok(aside) => {
                if !same_path(Path::new(&place), &temp) {
                    hide(&aside);
                }
                delete_at_restart(&aside);
                return Ok(());
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Reserve an unpredictable, exclusively created placeholder on the chosen volume.
/// Only that owned placeholder is replaced; earlier handoffs and user backups stay intact.
fn move_aside_in(own: &Path, place: &Path) -> io::Result<PathBuf> {
    let mut aside = tempfile::Builder::new()
        .prefix(ASIDE_PREFIX)
        .suffix(".exe")
        .tempfile_in(place)?
        .into_temp_path();
    fs::rename(own, &aside)?;
    // Keep the moved running image after TempPath drops. Windows handles the
    // requested reboot deletion; this process cannot delete its running image.
    aside.disable_cleanup(true);
    Ok(aside.to_path_buf())
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn hide(path: &Path) {
    use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
    let path = wide(path);
    // SAFETY: `path` is a NUL-terminated UTF-16 string that outlives the call.
    unsafe { SetFileAttributesW(path.as_ptr(), FILE_ATTRIBUTE_HIDDEN) };
}

/// Best effort: without administrator rights Windows refuses. The image is retained then;
/// subsequent setup/uninstall does not delete potential user files by a matching prefix.
fn delete_at_restart(path: &Path) {
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
    let path = wide(path);
    // SAFETY: as in `hide`; a null new name means "delete".
    unsafe { MoveFileExW(path.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) };
}

/// Installs the launcher this process is into `options.dir`. Returns the installed `.exe`.
pub fn install(options: &Options, progress: impl Fn(Step, f32)) -> Result<PathBuf, String> {
    if !payload::available() {
        return Err(crate::i18n::tr("This launcher copy does not contain the complete Windows setup payload. Use the complete UGN Rust Launcher setup program, or extract the entire portable package and open UGN-Rust-Launcher.exe there.").into());
    }
    let dir = options.dir.clone();
    if dir.file_name().is_none() {
        return Err(format!("{} is not a folder to install in.", dir.display()));
    }
    let exe = dir.join(BINARY);
    progress(Step::Files, 0.05);
    // A launcher-only copy is never a complete installation. All public runtime
    // bytes are verified and staged before replacing any owned program file.
    payload::install(&dir, |fraction| progress(Step::Files, fraction * 0.55))?;
    prerequisites::ensure(&dir)?;
    progress(Step::Shortcuts, 0.6);
    if let Some(link) = start_menu_link() {
        write_link(&link, &exe).map_err(|e| format!("{}: {e}", link.display()))?;
    }
    if let Some(link) = desktop_link().filter(|_| options.desktop) {
        write_link(&link, &exe).map_err(|e| format!("{}: {e}", link.display()))?;
    }
    // Retire only the two historical product shortcuts when they still point
    // to this exact installation. Unrelated or user-retargeted links stay.
    let legacy_desktop =
        shortcut::desktop_dir().map(|dir| dir.join(format!("{LEGACY_APP_NAME}.lnk")));
    for link in [start_menu_link_named(LEGACY_APP_NAME), legacy_desktop]
        .into_iter()
        .flatten()
    {
        if points_to(&link, &exe) {
            fs::remove_file(&link).map_err(|e| format!("{}: {e}", link.display()))?;
        }
    }
    progress(Step::Registry, 0.85);
    register(&dir, &exe, launcher_updates::CURRENT_VERSION)
        .map_err(|e| format!("The registry: {e}"))?;
    progress(Step::Registry, 1.0);
    Ok(exe)
}

fn remove_file(path: &Path, left: &mut Vec<String>) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => left.push(format!("{}: {e}", path.display())),
    }
}

/// Removes a folder this launcher made; what stays behind is listed rather than ignored.
fn remove_all(path: &Path, left: &mut Vec<String>) {
    if !path.exists() {
        return;
    }
    if let Err(e) = fs::remove_dir_all(path) {
        left.push(format!("{}: {e}", path.display()));
    }
}

/// The ids of the other launchers running now (this process is a launcher too).
fn running_launchers(expected: &Path) -> Vec<u32> {
    let out = crate::process::command("tasklist")
        .args([
            "/FO",
            "CSV",
            "/NH",
            "/FI",
            "IMAGENAME eq horizon-launcher.exe",
        ])
        .output();
    out.map(|o| {
        crate::setup_args::other_launcher_pids(
            &String::from_utf8_lossy(&o.stdout),
            std::process::id(),
        )
        .into_iter()
        .filter(|pid| process_is_install(*pid, expected))
        .collect()
    })
    .unwrap_or_default()
}

fn process_is_install(pid: u32, expected: &Path) -> bool {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // Another installation or the unchanged provider can have the same filename.
    // Only the registered executable's process belongs to this uninstall.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut buffer = vec![0u16; 32768];
        let mut length = buffer.len() as u32;
        let found = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length) != 0;
        CloseHandle(handle);
        found
            && same_path(
                Path::new(&std::ffi::OsString::from_wide(&buffer[..length as usize])),
                expected,
            )
    }
}

/// Asks a launcher that is still open to quit (a window closing is how it shuts down), waits a
/// few seconds, and ends what stays: the player pressed Uninstall, and its files are going.
/// The game a launcher started is another process and keeps running.
fn close_running_launchers(expected: &Path, progress: &impl Fn(Step, f32)) {
    let taskkill = |pid: u32, force: bool| {
        let mut cmd = crate::process::command("taskkill");
        cmd.args(["/PID", &pid.to_string()]);
        if force {
            cmd.arg("/F");
        }
        let _ = cmd.output();
    };
    let mut pids = running_launchers(expected);
    if pids.is_empty() {
        return;
    }
    progress(Step::Closing, 0.05);
    for &pid in &pids {
        taskkill(pid, false);
    }
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        pids = running_launchers(expected);
        if pids.is_empty() {
            return;
        }
    }
    for pid in pids {
        taskkill(pid, true);
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
}

/// The data location the player moved the launcher's data to (Settings > Data folder), when
/// [`backend::data_dir`] follows it: not under `HORIZON_LAUNCHER_HOME`, which comes first.
fn moved_location() -> Option<Roots> {
    if std::env::var_os("HORIZON_LAUNCHER_HOME").is_some_and(|p| !p.is_empty()) {
        return None;
    }
    data_location::configured_roots().ok().flatten()
}

fn named(path: &Path, name: &str) -> bool {
    let Some(last) = path.file_name() else {
        return false;
    };
    last.eq_ignore_ascii_case(name)
}

/// Whether `data`, the folder [`backend::data_dir`] names, is one the launcher made, so that
/// `--remove-data` may delete it: the default `horizon-launcher` folder, or the `launcher` folder
/// of a moved data location, which the move lays out as `<folder>\launcher`, `\game` and `\build`.
fn made_by_launcher(data: &Path, location: Option<&Roots>) -> bool {
    let laid_out = location.is_some_and(|r| r.launcher == data && named(&r.launcher, "launcher"));
    named(data, "horizon-launcher") || laid_out
}

/// Whether `builds`, [`backend::build_dir`], goes with a data folder the launcher made. In a moved
/// location it is `<folder>\build` or inside the launcher folder; elsewhere it is always ours.
fn builds_are_launchers(builds: &Path, data: &Path, location: Option<&Roots>) -> bool {
    location.is_none() || builds.starts_with(data) || named(builds, "build")
}

/// Deletes the data folder and the build folder that goes with it, when the launcher made them.
/// `builds` is asked first: a profile whose name isn't ASCII keeps its build folder in
/// %ProgramData% under a random name that only `data` remembers (`backend::build_dir`), so once
/// `data` is gone the name is gone with it.
fn remove_data_and_builds(
    data: &Path,
    location: Option<&Roots>,
    builds: impl FnOnce() -> PathBuf,
    left: &mut Vec<String>,
) {
    // Only a folder the launcher made: `HORIZON_LAUNCHER_HOME` may point anywhere.
    if !made_by_launcher(data, location) {
        left.push(format!(
            "{} (not the launcher's own folder)",
            data.display()
        ));
        return;
    }
    let builds = builds();
    remove_all(data, left);
    if builds_are_launchers(&builds, data, location) {
        remove_all(&builds, left);
    } else {
        left.push(format!(
            "{} (not the launcher's own folder)",
            builds.display()
        ));
    }
}

/// The verified inventory alone decides ownership. A launcher's name or a backup
/// suffix does not establish that it is ours, including older launcher-only installs.
fn remove_installed_programs(dir: &Path, own: &Path, left: &mut Vec<String>) {
    use std::os::windows::fs::MetadataExt;
    if dir.ancestors().any(|path| {
        fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & 0x400 != 0)
    }) {
        left.push(crate::i18n::tr("The linked installation folder was preserved.").into());
        return;
    }
    if payload::inventoried(dir) {
        // A changed running image stays where the user left it. Moving it first
        // would hide it from the inventory's preservation checks.
        if same_path(own, &dir.join(BINARY)) && payload::unchanged(dir, BINARY) {
            if let Err(error) = step_aside(own, dir) {
                left.push(format!("{}: {error}", own.display()));
            }
        }
        payload::uninstall(dir, left);
    } else if dir.join(BINARY).exists() {
        left.push(crate::i18n::tr("The legacy launcher has no verified installed-file inventory. Its program and backups were preserved; remove them manually if they are no longer needed.").into());
    }
    if let Err(error) = fs::remove_dir(dir) {
        if dir.exists() && left.is_empty() {
            left.push(format!("{}: {error}", dir.display()));
        }
    }
}

/// Takes the install away. Returns what could not be removed (a file in use, say).
pub fn uninstall(remove_data: bool, progress: impl Fn(Step, f32)) -> Result<Vec<String>, String> {
    let dir = registered()
        .ok_or("UGN Rust Launcher is not installed for this account.")?
        .dir;
    close_running_launchers(&dir.join(BINARY), &progress);
    let exe = dir.join(BINARY);
    let own = backend::exe_path().to_path_buf();
    let mut left = Vec::new();

    progress(Step::Shortcuts, 0.15);
    for link in [start_menu_link(), start_menu_link_named(LEGACY_APP_NAME)]
        .into_iter()
        .flatten()
    {
        if points_to(&link, &exe) {
            remove_file(&link, &mut left);
        }
    }
    // The desktop's shortcuts to this launcher: its own and the ones that play one instance.
    if let Some(desktop) = shortcut::desktop_dir() {
        for entry in fs::read_dir(desktop).into_iter().flatten().flatten() {
            let path = entry.path();
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                && points_to(&path, &exe)
            {
                remove_file(&path, &mut left);
            }
        }
    }

    progress(Step::Registry, 0.3);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for key in [UNINSTALL_KEY, OWN_KEY] {
        match hkcu.delete_subkey(key) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => left.push(format!(r"HKCU\{key}: {e}")),
        }
    }
    // `Software\UGN Studios` goes only when nothing else (the game) keeps anything in it.
    if let Ok(parent) = hkcu.open_subkey_with_flags(r"Software\UGN Studios", KEY_READ) {
        let empty = parent
            .query_info()
            .is_ok_and(|info| info.sub_keys == 0 && info.values == 0);
        drop(parent);
        if empty {
            let _ = hkcu.delete_subkey(r"Software\UGN Studios");
        }
    }

    progress(Step::Removing, 0.55);
    remove_installed_programs(&dir, &own, &mut left);

    if remove_data {
        progress(Step::Data, 0.8);
        let data = backend::data_dir();
        let location = moved_location();
        remove_data_and_builds(&data, location.as_ref(), backend::build_dir, &mut left);
    }
    progress(Step::Data, 1.0);
    Ok(left)
}

/// After a self-update put `version` at `exe`: the Uninstall entry names the new version and size.
/// Only for the registered install; a launcher unpacked from the ZIP touches nothing. `exe` is the
/// file replaced, which on the mirror launchers' bridge is not the running installer.
pub fn after_update(exe: &Path, version: &str) {
    let Some(registered) = registered() else {
        return;
    };
    if !exe
        .parent()
        .is_some_and(|dir| same_path(dir, &registered.dir))
    {
        return;
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey_with_flags(UNINSTALL_KEY, KEY_WRITE) {
        let _ = key.set_value("DisplayVersion", &version.to_string());
        let _ = key.set_value("EstimatedSize", &size_kb(exe));
    }
    if let Ok(key) = hkcu.open_subkey_with_flags(OWN_KEY, KEY_WRITE) {
        let _ = key.set_value("Version", &version.to_string());
    }
}

/// `setup --quiet [--dir <folder>] [--desktop-shortcut]` (the setup exe only) and
/// `uninstall --quiet [--remove-data]`: no window, for scripts. None: not a quiet command.
pub fn run_quiet() -> Option<i32> {
    let args = args();
    let flag = |name: &str| args.iter().any(|a| a == name);
    match invocation() {
        Invocation::QuietUninstall => Some(match uninstall(flag("--remove-data"), |_, _| {}) {
            Ok(left) => {
                for item in left {
                    eprintln!("Not removed: {item}");
                }
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        }),
        Invocation::QuietSetup => {
            let mut options = Options::new();
            if let Some(dir) = args
                .iter()
                .position(|a| a == "--dir")
                .and_then(|i| args.get(i + 1))
            {
                options.dir = folder_for(Path::new(dir));
            }
            options.desktop = flag("--desktop-shortcut");
            Some(match install(&options, |_, _| {}) {
                Ok(exe) => {
                    println!("{}", exe.display());
                    0
                }
                Err(e) => {
                    eprintln!("{e}");
                    1
                }
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_installed_path_starts_the_original_test_program() {
        use std::os::windows::{ffi::OsStrExt, process::CommandExt};
        use std::process::{Child, Command, Stdio};
        use std::time::{Duration, Instant};

        const CHILD: &str = "UGN_INSTALLER_LONG_PATH_CHILD";
        const PENDING: &[u8] = b"original installer launch fixture pending";
        if let Some(marker) = std::env::var_os(CHILD) {
            let marker = PathBuf::from(marker);
            assert_eq!(marker.file_name().unwrap(), "launched.json");
            assert!(marker
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("ugn-installer-launch-"));
            assert_eq!(fs::read(&marker).unwrap(), PENDING);
            let executable = std::env::current_exe().unwrap().canonicalize().unwrap();
            assert!(executable.as_os_str().encode_wide().count() > 260);
            fs::write(
                marker,
                serde_json::to_vec(&serde_json::json!({
                    "executable": executable,
                    "original_child_completed": true,
                }))
                .unwrap(),
            )
            .unwrap();
            return;
        }

        struct OwnedChild(Child);
        impl Drop for OwnedChild {
            fn drop(&mut self) {
                if !matches!(self.0.try_wait(), Ok(Some(_))) {
                    let _ = self.0.kill();
                    let _ = self.0.wait();
                }
            }
        }

        let source = std::env::current_exe().unwrap().canonicalize().unwrap();
        let scratch = tempfile::Builder::new()
            .prefix("ugn-installer-launch-")
            .tempdir_in(source.parent().unwrap())
            .unwrap();
        let root = backend::plain(scratch.path().canonicalize().unwrap());
        let mut directory = root.clone();
        while directory.join(BINARY).as_os_str().encode_wide().count() <= 280 {
            directory = directory.join("original-long-installation-directory-fixture");
        }
        fs::create_dir_all(&directory).unwrap();
        let ordinary = directory.join(BINARY);
        assert!(!ordinary.as_os_str().to_string_lossy().starts_with(r"\\?\"));
        // One original test image only; do not allocate a second large image
        // unless the caller's actual filesystem still retains a 5 GiB reserve.
        let source_bytes = fs::metadata(&source).unwrap().len();
        let required = source_bytes.checked_add(5 * 1024 * 1024 * 1024).unwrap();
        assert!(
            fs4::available_space(&root).unwrap() >= required,
            "The isolated child fixture needs room for one test image plus 5 GiB"
        );
        assert_eq!(fs::copy(&source, &ordinary).unwrap(), source_bytes);
        let marker = root.join("launched.json");
        fs::write(&marker, PENDING).unwrap();
        let mut command = Command::new(installed_executable(&directory).unwrap());
        command
            .args([
                "--exact",
                "installer::tests::a_long_installed_path_starts_the_original_test_program",
            ])
            .env(CHILD, &marker)
            .env("RUST_TEST_THREADS", "1")
            .env("HORIZON_NO_KEYCHAIN", "1")
            .env("HORIZON_NO_AUDIO", "1")
            .env("HORIZON_LAUNCHER_NO_SELF_UPDATE", "1")
            .env("HORIZON_LAUNCHER_NO_UPDATE_CHECK", "1")
            .current_dir(&root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000);
        for name in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
            "TMPDIR",
            "XDG_DATA_HOME",
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
            "HORIZON_HOME",
            "HORIZON_LAUNCHER_HOME",
        ] {
            let private = root.join(name.to_ascii_lowercase());
            fs::create_dir(&private).unwrap();
            command.env(name, private);
        }
        let mut child = OwnedChild(command.spawn().unwrap());
        let deadline = Instant::now() + Duration::from_secs(30);
        let status = loop {
            if let Some(status) = child.0.try_wait().unwrap() {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "The original isolated child did not finish"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(status.success(), "The isolated child failed: {status}");
        let observed: serde_json::Value =
            serde_json::from_slice(&fs::read(marker).unwrap()).unwrap();
        assert_eq!(observed["original_child_completed"], true);
        let actual = PathBuf::from(observed["executable"].as_str().unwrap());
        assert_eq!(
            actual.canonicalize().unwrap(),
            ordinary.canonicalize().unwrap()
        );
        drop(child);
        scratch.close().unwrap();
    }

    #[test]
    fn installing_and_updating_long_windows_paths_keeps_final_bytes_and_attributes() {
        use std::os::windows::fs::MetadataExt;
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.exe");
        let nested = temp.path().join("a".repeat(120)).join("b".repeat(120));
        fs::create_dir_all(&nested).unwrap();
        let destination = nested.join("public-runtime-license.txt");
        assert!(destination.as_os_str().len() > 260);
        fs::write(&source, b"first installed bytes").unwrap();
        place(&source, &destination).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"first installed bytes");
        assert_eq!(
            fs::metadata(&destination).unwrap().file_attributes() & 0x100,
            0
        );
        fs::write(&source, b"updated installed bytes").unwrap();
        place(&source, &destination).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"updated installed bytes");
        assert_eq!(
            fs::metadata(&destination).unwrap().file_attributes() & 0x100,
            0
        );
    }

    #[test]
    fn updating_preserves_unowned_legacy_staging_and_backup_names() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let source = dir.join("next.exe");
        let destination = dir.join(BINARY);
        let pid = std::process::id();
        let staged = dir.join(format!("{BINARY}.update-{pid}"));
        fs::write(&source, b"new launcher").unwrap();
        fs::write(&destination, b"old launcher").unwrap();
        fs::write(&staged, b"unowned staging backup").unwrap();
        let backups: Vec<_> = (0..100)
            .map(|index| dir.join(format!("{BINARY}.old-{pid}-{index}")))
            .collect();
        for backup in &backups {
            fs::write(backup, b"unowned old backup").unwrap();
        }
        place(&source, &destination).unwrap();
        use std::os::windows::fs::MetadataExt;
        assert_eq!(
            fs::metadata(&destination).unwrap().file_attributes() & 0x100,
            0
        );
        assert_eq!(fs::read(destination).unwrap(), b"new launcher");
        assert_eq!(fs::read(source).unwrap(), b"new launcher");
        assert_eq!(fs::read(staged).unwrap(), b"unowned staging backup");
        for backup in backups {
            assert_eq!(fs::read(backup).unwrap(), b"unowned old backup");
        }
    }

    #[test]
    fn repeated_handoffs_preserve_earlier_images_and_unowned_prefix_backups() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let own = dir.join(BINARY);
        let unowned = dir.join(format!("{ASIDE_PREFIX}{}.exe", std::process::id()));
        fs::write(&unowned, b"unowned backup").unwrap();
        fs::write(&own, b"first launcher").unwrap();
        let first = move_aside_in(&own, dir).unwrap();
        fs::write(&own, b"second launcher").unwrap();
        let second = move_aside_in(&own, dir).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(first).unwrap(), b"first launcher");
        assert_eq!(fs::read(second).unwrap(), b"second launcher");
        assert_eq!(fs::read(unowned).unwrap(), b"unowned backup");
        assert!(!own.exists());
    }

    #[test]
    fn complete_uninstall_preserves_a_changed_launcher_and_unowned_backup() {
        use sha2::{Digest, Sha256};
        for modified_launcher in [true, false] {
            let temp = tempfile::tempdir().unwrap();
            let dir = temp.path();
            fs::write(
                dir.join(BINARY),
                if modified_launcher {
                    b"modified launcher"
                } else {
                    b"original launcher"
                },
            )
            .unwrap();
            fs::write(dir.join("horizon-launcher.exe.user-backup"), b"user backup").unwrap();
            fs::write(dir.join("horizon-prepare.exe"), b"owned helper").unwrap();
            let manifest = serde_json::json!({
                "version": 1,
                "source_revision": "1234567890123456789012345678901234567890",
                "files": {
                    BINARY: format!("{:x}", Sha256::digest(b"original launcher")),
                    "horizon-prepare.exe": format!("{:x}", Sha256::digest(b"owned helper")),
                }
            });
            fs::write(
                dir.join("UGN-Installed-Files.json"),
                serde_json::to_vec(&manifest).unwrap(),
            )
            .unwrap();
            let own = dir.join(if modified_launcher {
                BINARY
            } else {
                "horizon-launcher.exe.user-backup"
            });
            let mut left = Vec::new();
            remove_installed_programs(dir, &own, &mut left);
            if modified_launcher {
                assert_eq!(fs::read(dir.join(BINARY)).unwrap(), b"modified launcher");
            } else {
                assert!(!dir.join(BINARY).exists());
            }
            assert_eq!(
                fs::read(dir.join("horizon-launcher.exe.user-backup")).unwrap(),
                b"user backup"
            );
            assert!(!dir.join("horizon-prepare.exe").exists());
            assert!(!left.is_empty());
        }
    }

    #[test]
    fn legacy_uninstall_preserves_programs_without_an_ownership_inventory() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::write(dir.join(BINARY), b"legacy program").unwrap();
        fs::write(dir.join("horizon-launcher.exe.backup"), b"user backup").unwrap();
        let mut left = Vec::new();
        remove_installed_programs(dir, &dir.join(BINARY), &mut left);
        assert_eq!(fs::read(dir.join(BINARY)).unwrap(), b"legacy program");
        assert_eq!(
            fs::read(dir.join("horizon-launcher.exe.backup")).unwrap(),
            b"user backup"
        );
        assert!(!left.is_empty());
    }

    #[test]
    fn the_install_folder_is_always_ours() {
        assert_eq!(
            folder_for(Path::new(r"C:\Games")),
            PathBuf::from(r"C:\Games\UGN Rust Launcher")
        );
        assert_eq!(
            folder_for(Path::new(r"C:\Games\ugn worlds launcher")),
            PathBuf::from(r"C:\Games\ugn worlds launcher")
        );
        assert_eq!(
            folder_for(Path::new(r"C:\Games\ugn rust launcher")),
            PathBuf::from(r"C:\Games\ugn rust launcher")
        );
    }

    fn moved_to(folder: &str) -> Roots {
        let folder = PathBuf::from(folder);
        Roots {
            launcher: folder.join("launcher"),
            game: folder.join("game"),
            build: folder.join("build"),
        }
    }

    #[test]
    fn uninstall_deletes_only_folders_the_launcher_made() {
        // The default folder, and one `HORIZON_LAUNCHER_HOME` names the same.
        let default = Path::new(r"C:\Users\p\AppData\Roaming\horizon-launcher");
        assert!(made_by_launcher(default, None));
        assert!(builds_are_launchers(default, default, None));
        assert!(!made_by_launcher(Path::new(r"D:\Documents"), None));
        assert!(!made_by_launcher(Path::new(r"D:\Games\launcher"), None));

        // Data moved to D:\Horizon (`data_location::layout`): its launcher and build folders go,
        // the game folder never.
        let moved = moved_to(r"D:\Horizon");
        assert!(made_by_launcher(&moved.launcher, Some(&moved)));
        assert!(builds_are_launchers(
            &moved.build,
            &moved.launcher,
            Some(&moved)
        ));
        assert!(!made_by_launcher(&moved.game, Some(&moved)));
        // A build folder inside the launcher folder goes with it.
        let inside = Path::new(r"D:\Horizon\launcher\build");
        assert!(builds_are_launchers(inside, &moved.launcher, Some(&moved)));

        // Not what a move lays out (a location file edited by hand): left alone.
        let odd = Roots {
            launcher: PathBuf::from(r"D:\Documents"),
            ..moved.clone()
        };
        assert!(!made_by_launcher(&odd.launcher, Some(&odd)));
        let odd = Roots {
            build: PathBuf::from(r"D:\Documents"),
            ..moved.clone()
        };
        assert!(!builds_are_launchers(&odd.build, &odd.launcher, Some(&odd)));
        // Another folder called `launcher` than the configured one.
        assert!(!made_by_launcher(
            Path::new(r"D:\Elsewhere\launcher"),
            Some(&moved)
        ));
    }

    /// The private build folder of a profile whose name isn't ASCII is named only in
    /// `<data>/build-folder.txt`: uninstalling removes that folder as well, not a new one made
    /// after the data folder is gone.
    #[test]
    fn uninstall_removes_the_private_build_folder_named_in_the_data_folder() {
        let root = std::env::temp_dir().join(format!("horizon-uninstall-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data = root.join("horizon-launcher");
        let public = root.join("ProgramData");
        let name = "horizon-launcher-0123456789abcdef0123456789abcdef";
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(public.join(name).join("toolchain")).unwrap();
        fs::write(data.join("build-folder.txt"), name).unwrap();
        let find = || {
            let remembered = fs::read_to_string(data.join("build-folder.txt"))
                .unwrap_or_else(|_| "horizon-launcher-made-after-the-data-is-gone".into());
            public.join(remembered.trim())
        };
        let mut left = Vec::new();
        remove_data_and_builds(&data, None, find, &mut left);
        assert!(left.is_empty(), "{left:?}");
        assert!(!data.exists());
        assert!(!public.join(name).exists(), "the build folder stayed");
        assert_eq!(fs::read_dir(&public).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    /// What the shell itself reads as the shortcut's target: the field Explorer starts from.
    fn target_of(link: &Path) -> String {
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED, STGM_READ,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        // SAFETY: COM calls on interfaces made and dropped here, on this test's own thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let shell: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let file: IPersistFile = shell.cast().unwrap();
            file.Load(&HSTRING::from(link.as_os_str()), STGM_READ)
                .unwrap();
            let mut buf = [0u16; 520];
            shell.GetPath(&mut buf, std::ptr::null_mut(), 0).unwrap();
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..end])
        }
    }

    #[test]
    fn only_the_shell_target_identifies_owned_shortcuts() {
        let root = tempfile::tempdir().unwrap();
        let directory = backend::plain(root.path().canonicalize().unwrap());
        let exe = directory.join("horizon-launcher.exe");
        let backup = directory.join("horizon-launcher.exe.user-backup");
        let other = directory.join("other.exe");
        for target in [&exe, &backup, &other] {
            fs::write(target, b"Non-executable shortcut fixture; never launched").unwrap();
        }
        let owned = directory.join("owned.lnk");
        write_link(&owned, &exe).unwrap();
        assert!(points_to(&owned, &exe));
        assert!(points_to(
            &owned,
            &PathBuf::from(exe.to_string_lossy().to_uppercase())
        ));
        for (name, target) in [
            ("retargeted-prefix.lnk", &backup),
            ("description-and-arguments.lnk", &other),
        ] {
            let link = directory.join(name);
            shortcut::write_windows_link(
                &link,
                target,
                &exe.to_string_lossy(),
                &exe.to_string_lossy(),
            )
            .unwrap();
            let before = fs::read(&link).unwrap();
            assert!(!points_to(&link, &exe), "{name}");
            assert_eq!(
                fs::read(&link).unwrap(),
                before,
                "{name} was changed while reading"
            );
        }
        let broken = directory.join("unreadable.lnk");
        fs::write(&broken, b"not a shell link").unwrap();
        assert!(!points_to(&broken, &exe));
        assert!(!points_to(&directory.join("absent.lnk"), &exe));
    }

    #[test]
    fn long_shell_targets_keep_their_identity_and_complete_metadata() {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        use windows::core::{Interface, HSTRING};
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED, STGM_READ,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

        let root = tempfile::tempdir().unwrap();
        let base = backend::plain(root.path().canonicalize().unwrap());
        for minimum_units in [241, 280] {
            let stem = format!("installed-{minimum_units}");
            let mut directory = base.join(&stem);
            loop {
                let length = directory.as_os_str().encode_wide().count();
                if length >= minimum_units {
                    break;
                }
                let gap = minimum_units - length;
                if gap == 1 {
                    let mut leaf = directory.file_name().unwrap().to_os_string();
                    leaf.push("x");
                    directory.set_file_name(leaf);
                } else {
                    // Leave one unit available if the final gap needs to be
                    // appended: every generated component stays within 64.
                    directory.push("x".repeat((gap - 1).min(63)));
                }
            }
            fs::create_dir_all(&directory).unwrap();
            let exe = directory.join(BINARY);
            assert!(exe.as_os_str().encode_wide().count() > 260);
            fs::write(&exe, b"Private shortcut fixture; never executed").unwrap();
            let link = base.join(format!("long-target-{minimum_units}.lnk"));
            let args = "play --instance \"two words\"";
            let description = "UGN Rust Launcher long-path fixture";
            shortcut::write_windows_link(&link, &exe, args, description).unwrap();
            let target = shortcut::windows_target(&link).unwrap();
            assert_eq!(target.canonicalize().unwrap(), exe.canonicalize().unwrap());
            assert!(points_to(&link, &exe));

            // SAFETY: this thread owns all interfaces. Each is dropped before the
            // successful apartment initialization is balanced; no link is resolved.
            let (metadata, icon_index) = unsafe {
                let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let read = (|| -> windows::core::Result<([Vec<u16>; 4], i32)> {
                    let shell: IShellLinkW =
                        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                    let file: IPersistFile = shell.cast()?;
                    file.Load(&HSTRING::from(link.as_os_str()), STGM_READ)?;
                    let mut values = std::array::from_fn(|_| vec![0u16; 32768]);
                    shell.GetArguments(&mut values[0])?;
                    shell.GetWorkingDirectory(&mut values[1])?;
                    shell.GetDescription(&mut values[2])?;
                    let mut index = -1;
                    shell.GetIconLocation(&mut values[3], &mut index)?;
                    Ok((values, index))
                })();
                if init.is_ok() {
                    CoUninitialize();
                }
                read.unwrap()
            };
            let text = |value: &[u16]| {
                let end = value.iter().position(|&unit| unit == 0).unwrap();
                std::ffi::OsString::from_wide(&value[..end])
            };
            assert_eq!(text(&metadata[0]), args);
            let saved_directory = PathBuf::from(text(&metadata[1]));
            if directory.as_os_str().encode_wide().count() < 260 {
                assert_eq!(saved_directory, directory);
            } else {
                assert!(
                    saved_directory.as_os_str().is_empty()
                        || saved_directory.canonicalize().unwrap()
                            == directory.canonicalize().unwrap(),
                    "A truncated explicit working directory must not be retained"
                );
            }
            assert_eq!(text(&metadata[2]), description);
            let icon = PathBuf::from(text(&metadata[3]));
            assert!(
                icon.as_os_str().is_empty()
                    || icon.canonicalize().unwrap() == exe.canonicalize().unwrap(),
                "A truncated explicit icon must not be retained"
            );
            assert_eq!(icon_index, 0);

            let backup = directory.join(format!("{BINARY}.user-backup"));
            fs::write(&backup, b"Unowned backup; never executed").unwrap();
            let retargeted = base.join(format!("retargeted-long-target-{minimum_units}.lnk"));
            shortcut::write_windows_link(&retargeted, &backup, args, &exe.to_string_lossy())
                .unwrap();
            let before = fs::read(&retargeted).unwrap();
            assert!(!points_to(&retargeted, &exe));
            assert_eq!(fs::read(&retargeted).unwrap(), before);
            assert_eq!(
                fs::read(&exe).unwrap(),
                b"Private shortcut fixture; never executed"
            );
        }
    }

    #[test]
    fn the_shell_reads_the_target_of_the_shortcut_it_gets() {
        // GitHub's Windows runners give TEMP as an 8.3 short path (C:\Users\RUNNER~1\...), which the
        // shell hands back expanded: start from the long path, as an install folder is.
        let temp = fs::canonicalize(std::env::temp_dir()).unwrap();
        let temp = temp
            .to_str()
            .and_then(|t| t.strip_prefix(r"\\?\"))
            .map_or(temp.clone(), PathBuf::from);
        let dir = temp.join(format!("horizon-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let exe = dir.join("UGN Rust Launcher").join("horizon-launcher.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"x").unwrap();
        let link = dir.join("UGN Rust Launcher.lnk");
        write_link(&link, &exe).unwrap();
        // The bug this guards: a link whose target the shell read as empty, so a double click did nothing.
        assert_eq!(
            target_of(&link).to_lowercase(),
            exe.to_string_lossy().to_lowercase()
        );
        // The uninstaller finds its shortcuts by the program's path inside them.
        assert!(points_to(&link, &exe));
        assert!(!points_to(
            &link,
            Path::new(r"C:\Other\horizon-launcher.exe")
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
