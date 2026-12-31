//! A shortcut on the desktop that plays one instance: it runs
//! `horizon-launcher play --instance <id>`, so the game starts without the launcher's window.
//!
//! - Linux: `<name> (Horizon).desktop` on the desktop (executable, and marked trusted with `gio`
//!   where it exists, so GNOME starts it), and the same entry in the applications menu
//!   (`applications/horizon-instance-<id>.desktop`, `desktop::data_home`).
//! - macOS: `<name> (Horizon).app`, a small app whose program is a shell script, with Horizon's
//!   icon. It has no Dock icon of its own (`LSUIElement`): the game's window is the one to see.
//! - Windows: `<name> (Horizon).lnk`, a Shell Link as Microsoft's published [MS-SHLLINK] format
//!   lays it out, to the launcher's `.exe` with Horizon's icon.
//!
//! Each shortcut names its instance's id inside it, so removing finds it after a rename.
//! `HORIZON_LAUNCHER_DESKTOP` points the desktop folder elsewhere, for tests.
//!
//! [MS-SHLLINK]: https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-shllink/
use crate::desktop;
use crate::desktop_seams;
use crate::i18n::trf;
use std::fs;
use std::path::{Path, PathBuf};

pub const DESKTOP_ENV: &str = "HORIZON_LAUNCHER_DESKTOP";
const MAC_ICON: &[u8] = include_bytes!("../../packaging/icons/horizon.icns");
/// The key a Linux shortcut names its instance with.
const INSTANCE_KEY: &str = "X-Horizon-Instance";
/// And a macOS one, in its Info.plist.
const MAC_KEY: &str = "<key>HorizonInstance</key>";

/// The kinds of shortcut, one per system: all of them can be written and tested anywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Linux,
    Mac,
    Windows,
}

impl System {
    pub fn here() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Linux => "desktop",
            Self::Mac => "app",
            Self::Windows => "lnk",
        }
    }
}

/// The desktop folder: `HORIZON_LAUNCHER_DESKTOP`, else the system's.
pub fn desktop_dir() -> Option<PathBuf> {
    std::env::var_os(DESKTOP_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::desktop_dir)
}

/// The shortcut's file name: the instance's name without the characters a file name can't
/// hold on any of the three systems.
pub fn file_name(name: &str, system: System) -> String {
    let clean: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let clean = clean.trim().trim_matches('.');
    let clean = if clean.is_empty() { "Instance" } else { clean };
    format!("{clean} (UGN Rust Launcher).{}", system.extension())
}

/// The id as a file name or bundle id part: letters, digits and `-`.
fn slug(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// A Linux `.desktop` entry that plays the instance.
pub fn desktop_entry(exe: &Path, id: &str, name: &str) -> String {
    let field = |s: &str| s.replace(['\n', '\r'], " ");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         Comment={comment}\n\
         Exec={} play --instance {}\n\
         TryExec={}\n\
         Icon=horizon\n\
         Terminal=false\n\
         Categories=Game;\n\
         StartupWMClass=horizon\n\
         {INSTANCE_KEY}={id}\n",
        desktop::quote(exe),
        desktop::quote(Path::new(id)),
        exe.display(),
        name = field(name),
        comment = field(&trf("Play {name} in UGN Rust Launcher", &[("name", name)])),
        id = field(id),
    )
}

/// `'text'` for a POSIX shell.
fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

pub(crate) fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A macOS app's files, by path inside the `.app`, and whether each is a program.
pub fn mac_app(exe: &Path, id: &str, name: &str) -> Vec<(&'static str, Vec<u8>, bool)> {
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleExecutable</key>
	<string>play</string>
	<key>CFBundleIdentifier</key>
	<string>dev.horizon.instance.{}</string>
	<key>CFBundleName</key>
	<string>{}</string>
	<key>CFBundleIconFile</key>
	<string>horizon</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>LSUIElement</key>
	<true/>
	{MAC_KEY}
	<string>{}</string>
</dict>
</plist>
"#,
        slug(id),
        xml(name),
        xml(id),
    );
    let script = format!(
        "#!/bin/sh\n# Plays the Horizon instance {}.\nexec {} play --instance {}\n",
        name.replace('\n', " "),
        sh_quote(&exe.to_string_lossy()),
        sh_quote(id),
    );
    vec![
        ("Contents/Info.plist", plist.into_bytes(), false),
        ("Contents/MacOS/play", script.into_bytes(), true),
        ("Contents/Resources/horizon.icns", MAC_ICON.to_vec(), false),
    ]
}

/// The arguments of a Windows shortcut: the id in quotes, with its own quotes escaped.
fn windows_args(id: &str) -> String {
    format!("play --instance \"{}\"", id.replace('"', "\\\""))
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A Windows Shell Link ([MS-SHLLINK]) to `exe` (a Windows path) with `args`: the header, a
/// LinkInfo with the local path (ANSI and Unicode), then the name, working folder, arguments and
/// icon as Unicode strings.
pub fn lnk(exe: &str, args: &str, comment: &str) -> Vec<u8> {
    const HAS_LINK_INFO: u32 = 0x02;
    const HAS_NAME: u32 = 0x04;
    const HAS_WORKING_DIR: u32 = 0x10;
    const HAS_ARGUMENTS: u32 = 0x20;
    const HAS_ICON_LOCATION: u32 = 0x40;
    const IS_UNICODE: u32 = 0x80;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
    const SW_SHOWNORMAL: u32 = 1;
    let flags =
        HAS_LINK_INFO | HAS_NAME | HAS_WORKING_DIR | HAS_ARGUMENTS | HAS_ICON_LOCATION | IS_UNICODE;
    let mut out = Vec::new();
    out.extend(0x4Cu32.to_le_bytes());
    // CLSID 00021401-0000-0000-C000-000000000046.
    out.extend([
        0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x46,
    ]);
    out.extend(flags.to_le_bytes());
    out.extend(FILE_ATTRIBUTE_NORMAL.to_le_bytes());
    out.extend([0; 24]); // creation, access and write times: unknown
    out.extend(0u32.to_le_bytes()); // file size
    out.extend(0i32.to_le_bytes()); // icon index
    out.extend(SW_SHOWNORMAL.to_le_bytes());
    out.extend([0; 2 + 2 + 4 + 4]); // hot key, reserved

    // LinkInfo: a header with the Unicode offsets (0x24 bytes), a VolumeID for a fixed drive
    // with no label, the path in ANSI (anything else as '?') and in UTF-16, and empty suffixes.
    let header = 0x24u32;
    let volume: Vec<u8> = [0x11u32, 3, 0, 0x10]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .chain([0])
        .collect();
    let ansi: Vec<u8> = exe
        .chars()
        .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
        .chain([0])
        .collect();
    let wide: Vec<u8> = utf16(exe).into_iter().chain([0, 0]).collect();
    let volume_at = header;
    let path_at = volume_at + volume.len() as u32;
    let suffix_at = path_at + ansi.len() as u32;
    let wide_at = suffix_at + 1;
    let wide_suffix_at = wide_at + wide.len() as u32;
    let size = wide_suffix_at + 2;
    for v in [
        size,
        header,
        1, // VolumeIDAndLocalBasePath
        volume_at,
        path_at,
        0, // no network path
        suffix_at,
        wide_at,
        wide_suffix_at,
    ] {
        out.extend(v.to_le_bytes());
    }
    out.extend(volume);
    out.extend(ansi);
    out.push(0);
    out.extend(wide);
    out.extend([0, 0]);

    let folder = exe.rsplit_once('\\').map_or("", |(dir, _)| dir);
    for text in [comment, folder, args, exe] {
        out.extend((text.encode_utf16().count() as u16).to_le_bytes());
        out.extend(utf16(text));
    }
    out.extend(0u32.to_le_bytes()); // no extra data
    out
}

#[cfg(windows)]
struct ShellPidl(*mut windows::Win32::UI::Shell::Common::ITEMIDLIST);

#[cfg(windows)]
impl Drop for ShellPidl {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: both Shell parsing and GetIDList return task-allocator
            // ownership; this guard never borrows another object's PIDL.
            unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(self.0.cast())) };
        }
    }
}

/// A shortcut written by the Windows Shell itself, including its target item ID.
/// The program supplies its icon; the target's default icon is retained when the
/// Shell cannot store the complete optional icon path.
#[cfg(windows)]
pub fn write_windows_link(
    path: &Path,
    exe: &Path,
    args: &str,
    comment: &str,
) -> Result<(), String> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Foundation::E_FAIL;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IBindCtx, IPersistFile,
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, SHParseDisplayName, ShellLink};

    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    // SAFETY: plain COM calls on interfaces created and dropped here; COM is initialised for this
    // thread first and released after, when this call is the one that initialised it.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let made = (|| -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let plain = crate::backend::plain(exe.to_path_buf());
            let long_target = plain.as_os_str().encode_wide().count() >= 260;
            if let Err(error) = link.SetPath(&HSTRING::from(exe.as_os_str())) {
                if !long_target {
                    return Err(error);
                }
                // SetPath is limited by the legacy Shell path accessor. A
                // parsed item ID identifies the same file without requiring
                // an 8.3 alias or opting the user's volume into short names.
                let mut id = ShellPidl(std::ptr::null_mut());
                SHParseDisplayName(
                    &HSTRING::from(plain.as_os_str()),
                    None::<&IBindCtx>,
                    &mut id.0,
                    0,
                    None,
                )?;
                if id.0.is_null() {
                    return Err(E_FAIL.into());
                }
                link.SetIDList(id.0)?;
            }
            link.SetArguments(&HSTRING::from(args))?;
            let long_directory = exe.parent().is_some_and(|dir| {
                crate::backend::plain(dir.to_path_buf())
                    .as_os_str()
                    .encode_wide()
                    .count()
                    >= 260
            });
            let explicit_directory = if let Some(dir) = exe.parent() {
                match link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str())) {
                    Ok(()) => true,
                    Err(_) if long_directory => {
                        link.SetWorkingDirectory(&HSTRING::new())?;
                        false
                    }
                    Err(error) => return Err(error),
                }
            } else {
                false
            };
            let explicit_icon = match link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0) {
                Ok(()) => true,
                Err(_) if long_target => {
                    link.SetIconLocation(&HSTRING::new(), 0)?;
                    false
                }
                Err(error) => return Err(error),
            };
            link.SetDescription(&HSTRING::from(comment))?;
            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(path.as_os_str()), true)?;
            if (long_target && explicit_icon) || (long_directory && explicit_directory) {
                // Initial setters/getters can report complete paths even when
                // Save clips these optional fields. Check a fresh persisted
                // instance; a bad field falls back to the Shell's default.
                let saved_link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let saved_file: IPersistFile = saved_link.cast()?;
                saved_file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
                let matches_path = |buffer: &[u16], expected: &Path| {
                    buffer
                        .iter()
                        .position(|&unit| unit == 0)
                        .is_some_and(|end| {
                            let saved =
                                PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end]));
                            saved
                                .canonicalize()
                                .ok()
                                .zip(expected.canonicalize().ok())
                                .is_some_and(|(saved, expected)| saved == expected)
                        })
                };
                let mut buffer = vec![0u16; 32768];
                let mut index = 0;
                let valid_icon = !long_target
                    || !explicit_icon
                    || (saved_link.GetIconLocation(&mut buffer, &mut index).is_ok()
                        && index == 0
                        && matches_path(&buffer, exe));
                buffer.fill(0);
                let valid_directory = !long_directory
                    || !explicit_directory
                    || (saved_link.GetWorkingDirectory(&mut buffer).is_ok()
                        && exe.parent().is_some_and(|dir| matches_path(&buffer, dir)));
                drop(saved_file);
                drop(saved_link);
                if !valid_icon {
                    link.SetIconLocation(&HSTRING::new(), 0)?;
                }
                if !valid_directory {
                    link.SetWorkingDirectory(&HSTRING::new())?;
                }
                if !valid_icon || !valid_directory {
                    file.Save(&HSTRING::from(path.as_os_str()), true)?;
                }
            }
            Ok(())
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        made.map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// Reads only the shell's target field. Never resolves or launches the target;
/// unreadable, virtual or truncated targets do not establish program ownership.
#[cfg(windows)]
pub(crate) fn windows_target(path: &Path) -> Option<PathBuf> {
    windows_launch(path).map(|(target, _)| target)
}

/// The persisted target and complete arguments, without resolving or launching it.
#[cfg(windows)]
fn windows_launch(path: &Path) -> Option<(PathBuf, String)> {
    use std::os::windows::ffi::OsStringExt;
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::{
        IShellLinkW, SHGetPathFromIDListEx, ShellLink, GPFIDL_DEFAULT, SLGP_RAWPATH,
    };

    // SAFETY: interfaces are confined to this thread and dropped before its
    // successful COM initialization is balanced. An existing apartment is kept.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let found = (|| -> windows::core::Result<Option<(PathBuf, String)>> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = link.cast()?;
            file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)?;
            let mut buffer = vec![0u16; 32768];
            // The PIDL is what the Shell launches. Its modern accessor also
            // handles targets that GetPath can only shorten or truncate.
            let id = ShellPidl(link.GetIDList()?);
            if id.0.is_null() {
                link.GetPath(&mut buffer, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
            } else if !SHGetPathFromIDListEx(id.0, &mut buffer, GPFIDL_DEFAULT).as_bool() {
                return Ok(None);
            }
            let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            if end == 0 || end == buffer.len() {
                return Ok(None);
            }
            let target = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end]));
            buffer.fill(0);
            link.GetArguments(&mut buffer)?;
            let Some(end) = buffer.iter().position(|&c| c == 0) else {
                return Ok(None);
            };
            let Ok(arguments) = String::from_utf16(&buffer[..end]) else {
                return Ok(None);
            };
            Ok(target.is_absolute().then_some((target, arguments)))
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        found.ok().flatten()
    }
}

/// Refuse links and reparse points at every existing component. A broken link is still a
/// user-owned entry, never an empty destination or a shortcut we may migrate.
fn unlinked(path: &Path) -> bool {
    let ancestors: Vec<_> = path.ancestors().collect();
    for part in ancestors.into_iter().rev() {
        match fs::symlink_metadata(part) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return false;
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if metadata.file_attributes() & 0x400 != 0 {
                        return false;
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return false,
        }
    }
    true
}

#[cfg(windows)]
fn same_program(target: &Path, exe: &Path) -> bool {
    target
        .canonicalize()
        .ok()
        .zip(exe.canonicalize().ok())
        .is_some_and(|(target, exe)| target == exe && target.is_file())
}

fn read_bounded(path: &Path, limit: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(u64::try_from(limit).ok()?.checked_add(1)?)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

fn comments(name: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(format!("Play {name} in Horizon")).chain(
        crate::i18n::Language::ALL.into_iter().map(move |language| {
            crate::i18n::tr_in(language, "Play {name} in UGN Rust Launcher").replace("{name}", name)
        }),
    )
}

/// Ownership for migration/removal requires the actual program and exact instance arguments.
/// Old display names remain recognized; unknown, modified or retargeted entries stay untouched.
fn owned(path: &Path, exe: &Path, id: &str) -> bool {
    if !unlinked(path) {
        return false;
    }
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "desktop" => {
            let Some(text) =
                read_bounded(path, 1024 * 1024).and_then(|b| String::from_utf8(b).ok())
            else {
                return false;
            };
            let mut names = text.lines().filter_map(|line| line.strip_prefix("Name="));
            let Some(name) = names.next() else {
                return false;
            };
            if names.next().is_some() || !exe.is_file() {
                return false;
            }
            let current = desktop_entry(exe, id, name);
            let line = format!(
                "Comment={}\n",
                trf("Play {name} in UGN Rust Launcher", &[("name", name)])
            );
            let mut known_comments = comments(name);
            known_comments
                .any(|comment| text == current.replace(&line, &format!("Comment={comment}\n")))
        }
        "lnk" => {
            #[cfg(windows)]
            {
                windows_launch(path).is_some_and(|(target, args)| {
                    same_program(&target, exe) && args == windows_args(id)
                })
            }
            #[cfg(not(windows))]
            {
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                let Some(name) = name
                    .strip_suffix(" (UGN Rust Launcher)")
                    .or_else(|| name.strip_suffix(" (Horizon)"))
                else {
                    return false;
                };
                let Some(bytes) = read_bounded(path, 1024 * 1024) else {
                    return false;
                };
                exe.is_file()
                    && comments(name).any(|comment| {
                        bytes == lnk(&exe.to_string_lossy(), &windows_args(id), &comment)
                    })
            }
        }
        "app" => {
            let script = path.join("Contents/MacOS/play");
            let plist = path.join("Contents/Info.plist");
            let icon = path.join("Contents/Resources/horizon.icns");
            if ![&script, &plist, &icon].iter().all(|p| unlinked(p)) || !exe.is_file() {
                return false;
            }
            let Some(text) =
                read_bounded(&script, 1024 * 1024).and_then(|b| String::from_utf8(b).ok())
            else {
                return false;
            };
            let Some((name, _)) = text
                .strip_prefix("#!/bin/sh\n# Plays the Horizon instance ")
                .and_then(|s| s.split_once(".\nexec "))
            else {
                return false;
            };
            mac_app(exe, id, name).iter().all(|(relative, bytes, _)| {
                read_bounded(&path.join(relative), bytes.len())
                    .is_some_and(|actual| actual == *bytes)
            }) && fs::read_dir(path).is_ok_and(|mut entries| {
                entries.all(|e| e.is_ok_and(|e| e.file_name() == "Contents"))
            }) && fs::read_dir(path.join("Contents")).is_ok_and(|mut entries| {
                entries.all(|e| {
                    e.is_ok_and(|e| {
                        ["Info.plist", "MacOS", "Resources"]
                            .iter()
                            .any(|name| e.file_name() == *name)
                    })
                })
            }) && fs::read_dir(path.join("Contents/MacOS"))
                .is_ok_and(|mut entries| entries.all(|e| e.is_ok_and(|e| e.file_name() == "play")))
                && fs::read_dir(path.join("Contents/Resources")).is_ok_and(|mut entries| {
                    entries.all(|e| e.is_ok_and(|e| e.file_name() == "horizon.icns"))
                })
        }
        _ => false,
    }
}

/// Writes `bytes` beside `path` and renames it in, so nothing reads half a file.
fn write(path: &Path, bytes: &[u8], program: bool) -> Result<(), String> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(fail)?;
    }
    let temp = path.with_extension(format!(
        "horizon-tmp-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(fail)?;
    file.write_all(bytes).map_err(fail)?;
    drop(file);
    #[cfg(unix)]
    if program {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temp, fs::Permissions::from_mode(0o755)).map_err(fail)?;
    }
    #[cfg(not(unix))]
    let _ = program;
    fs::rename(&temp, path).map_err(fail)
}

/// Moves a file or folder out of the way, where the player can get it back.
pub type Trash<'a> = &'a dyn Fn(&Path) -> Result<(), String>;

/// Makes the shortcut for `system` in `desktop` (and, for Linux, the menu entry under
/// `menu`, an `applications` folder). The instance's shortcut of the same name is rewritten;
/// one under an older name goes to `trash`. Returns what it wrote.
pub fn make_in(
    system: System,
    desktop: &Path,
    menu: Option<&Path>,
    exe: &Path,
    id: &str,
    name: &str,
    trash: Trash,
) -> Result<Vec<PathBuf>, String> {
    let path = desktop.join(file_name(name, system));
    let item = menu.map(|m| m.join(format!("horizon-instance-{}.desktop", slug(id))));
    for destination in std::iter::once(&path).chain(item.iter()) {
        if !unlinked(destination)
            || (fs::symlink_metadata(destination).is_ok() && !owned(destination, exe, id))
        {
            return Err(trf("{name} already exists and isn't a verified shortcut for this instance. It was preserved.", &[("name", &destination.display().to_string())]));
        }
    }
    let old = find_in(desktop, menu, exe, id);
    let mut made = vec![path.clone()];
    match system {
        System::Linux => {
            let entry = desktop_entry(exe, id, name);
            write(&path, entry.as_bytes(), true)?;
            if let Some(ref item) = item {
                write(item, entry.as_bytes(), false)?;
                made.push(item.clone());
            }
        }
        System::Mac => {
            for (inside, bytes, program) in mac_app(exe, id, name) {
                write(&path.join(inside), &bytes, program)?;
            }
        }
        System::Windows => {
            let args = windows_args(id);
            let comment = trf("Play {name} in UGN Rust Launcher", &[("name", name)]);
            // On Windows the shell writes the shortcut (`write_windows_link`); elsewhere, and in
            // tests for the other systems, it is laid out from the format.
            #[cfg(windows)]
            write_windows_link(&path, exe, &args, &comment)?;
            #[cfg(not(windows))]
            write(&path, &lnk(&exe.to_string_lossy(), &args, &comment), false)?;
        }
    }
    for old in old {
        if old != path && Some(&old) != item.as_ref() && owned(&old, exe, id) {
            trash(&old)?;
        }
    }
    Ok(made)
}

/// The instance's shortcuts in `desktop` and the menu.
pub fn find_in(desktop: &Path, menu: Option<&Path>, exe: &Path, id: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(desktop)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| owned(p, exe, id))
        .collect();
    if let Some(item) = menu
        .map(|m| m.join(format!("horizon-instance-{}.desktop", slug(id))))
        .filter(|p| owned(p, exe, id))
    {
        found.push(item);
    }
    found.sort();
    found
}

/// Moves the instance's shortcuts to `trash`. Returns what it moved.
pub fn remove_in(
    desktop: &Path,
    menu: Option<&Path>,
    exe: &Path,
    id: &str,
    trash: Trash,
) -> Result<Vec<PathBuf>, String> {
    let mut removed = Vec::new();
    for path in find_in(desktop, menu, exe, id) {
        if owned(&path, exe, id) {
            trash(&path)?;
            removed.push(path);
        }
    }
    Ok(removed)
}

fn menu() -> Option<PathBuf> {
    (System::here() == System::Linux)
        .then(desktop::data_home)
        .flatten()
        .map(|d| d.join("applications"))
}

fn desktop_or_err() -> Result<PathBuf, String> {
    desktop_dir().ok_or_else(|| "This computer has no desktop folder.".into())
}

/// Makes the shortcut on this computer's desktop that plays `id`, starting `exe`.
pub fn make(exe: &Path, id: &str, name: &str) -> Result<Vec<PathBuf>, String> {
    let desktop = desktop_or_err()?;
    let made = make_in(
        System::here(),
        &desktop,
        menu().as_deref(),
        &desktop::target(exe),
        id,
        name,
        &desktop_seams::to_trash,
    )?;
    if System::here() == System::Linux {
        // GNOME starts a desktop file only once it is trusted; elsewhere this does nothing.
        let _ = std::process::Command::new("gio")
            .args(["set", "-t", "string"])
            .arg(&made[0])
            .args(["metadata::trusted", "true"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    Ok(made)
}

/// The instance's shortcuts on this computer.
pub fn find(id: &str) -> Vec<PathBuf> {
    desktop_dir()
        .zip(std::env::current_exe().ok())
        .map(|(d, exe)| find_in(&d, menu().as_deref(), &desktop::target(&exe), id))
        .unwrap_or_default()
}

/// Moves the instance's shortcuts on this computer to the trash.
pub fn remove(id: &str) -> Result<Vec<PathBuf>, String> {
    remove_in(
        &desktop_or_err()?,
        menu().as_deref(),
        &desktop::target(&std::env::current_exe().map_err(|e| e.to_string())?),
        id,
        &desktop_seams::to_trash,
    )
}

#[cfg(test)]
#[path = "shortcut/tests.rs"]
mod tests;
