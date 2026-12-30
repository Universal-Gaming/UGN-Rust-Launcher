//! Linux: the launcher puts itself in the applications menu. It writes
//! `applications/horizon-launcher.desktop` (pointing at wherever the binary is now) and UGN's
//! icon into the `hicolor` theme, under `$XDG_DATA_HOME` (`~/.local/share` by default), so no root
//! is needed; `horizon.desktop` (hidden from menus) gives the game's window its icon on Wayland.
//! A release build writes it when it starts only if there is no entry yet or the one there starts
//! a program that is gone ([`repair`]), so a development or test build never takes over a working
//! entry. Installation and removal preserve unowned or modified menu/icon files;
//! only unchanged files in UGN's ownership inventory may be replaced or removed.
#[path = "desktop/ownership.rs"]
mod ownership;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Owned UGN artwork, with a scalable icon for the smaller menu sizes.
const ICONS: [(&str, &[u8]); 5] = [
    (
        "64x64",
        include_bytes!("../../crates/horizon-theme/icons/ugn-rust-launcher-64.png"),
    ),
    (
        "128x128",
        include_bytes!("../../crates/horizon-theme/icons/ugn-rust-launcher-128.png"),
    ),
    (
        "256x256",
        include_bytes!("../../crates/horizon-theme/icons/ugn-rust-launcher-256.png"),
    ),
    (
        "512x512",
        include_bytes!("../../crates/horizon-theme/icons/ugn-rust-launcher-512.png"),
    ),
    (
        "scalable",
        include_bytes!("../../crates/horizon-theme/icons/ugn-rust-launcher.svg"),
    ),
];

const LAUNCHER_ENTRY: &str = "horizon-launcher.desktop";
const GAME_ENTRY: &str = "horizon.desktop";
const GAME_ENTRY_TEXT: &str = include_str!("../../packaging/linux/horizon.desktop");

/// `$XDG_DATA_HOME`, or `~/.local/share` when it is unset or not absolute (as the spec says).
pub fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| dirs::home_dir().map(|h| h.join(".local/share")))
}

/// Quotes a path for an `Exec` key: inside double quotes, `"`, `` ` ``, `$` and `\` are escaped,
/// and `%` is doubled (`%%`) so FreeDesktop menus do not treat `%20` or similar as field codes.
pub(crate) fn quote(path: &Path) -> String {
    let mut out = String::from("\"");
    for c in path.to_string_lossy().chars() {
        if c == '%' {
            out.push_str("%%");
            continue;
        }
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

const PERCENT_EXEC_PREFIX: &str = "sh -c 'exec \"$1\"' _ ";

/// Formats `exe` for an `Exec` key. When `exe` contains `%`, GLib checks `argv[0]` on disk before
/// expanding `%%` field codes, so we invoke `sh` and pass the `%%`-escaped path as `$1`.
fn exec_value(exe: &Path) -> String {
    if exe.to_string_lossy().contains('%') {
        format!("{PERCENT_EXEC_PREFIX}{}", quote(exe))
    } else {
        quote(exe)
    }
}

/// The launcher's entry, starting the binary at `exe`.
pub fn launcher_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={name}\n\
         GenericName=Game launcher\n\
         Comment={comment}\n\
         Exec={}\n\
         TryExec={}\n\
         Icon=ugn-rust-launcher\n\
         Terminal=false\n\
         Categories=Game;\n\
         StartupWMClass=horizon-launcher\n",
        exec_value(exe),
        exe.display(),
        name = crate::i18n::tr("UGN Rust Launcher"),
        comment =
            crate::i18n::tr("Install, prepare and play with UGN Rust Launcher by UGN Studios."),
    )
}

/// Every file this module writes, with its contents, under `data`.
fn files(data: &Path, exe: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = vec![
        (
            data.join("applications").join(LAUNCHER_ENTRY),
            launcher_entry(exe).into_bytes(),
        ),
        (
            data.join("applications").join(GAME_ENTRY),
            GAME_ENTRY_TEXT.as_bytes().to_vec(),
        ),
    ];
    for (size, bytes) in ICONS {
        let name = if size == "scalable" {
            "ugn-rust-launcher.svg"
        } else {
            "ugn-rust-launcher.png"
        };
        out.push((
            data.join("icons/hicolor")
                .join(size)
                .join("apps")
                .join(name),
            bytes.to_vec(),
        ));
    }
    out
}

/// Writes missing or unchanged owned files. Unowned/modified files stay intact.
/// Returns whether anything was written.
pub fn install_in(data: &Path, exe: &Path) -> io::Result<bool> {
    ownership::install(data, exe)
}

/// Removes only unchanged owned files (shared folders and custom files stay).
pub fn remove_in(data: &Path) -> io::Result<()> {
    ownership::remove(data)
}

/// The program an entry starts: its `TryExec`, else the first word of its `Exec` (unquoted as
/// [`quote`] writes it). None when the entry names neither.
fn entry_target(entry: &str) -> Option<String> {
    let mut in_main = false;
    let (mut exec, mut try_exec) = (None, None);
    for line in entry.lines().map(str::trim) {
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
        } else if let Some((key, value)) = line.split_once('=').filter(|_| in_main) {
            match key.trim() {
                "TryExec" if try_exec.is_none() => try_exec = Some(value.trim()),
                "Exec" if exec.is_none() => exec = Some(value.trim()),
                _ => {}
            }
        }
    }
    if let Some(program) = try_exec.filter(|p| !p.is_empty()) {
        return Some(program.to_string());
    }
    let exec = exec?;
    let exec_arg = exec.strip_prefix(PERCENT_EXEC_PREFIX).unwrap_or(exec);
    let program = unquote_exec_first_word(exec_arg)?;
    (!program.is_empty()).then_some(program)
}

fn unquote_exec_first_word(exec: &str) -> Option<String> {
    let program = match exec.strip_prefix('"') {
        Some(rest) => {
            let (mut out, mut chars) = (String::new(), rest.chars());
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => out.extend(chars.next()),
                    '%' if chars.as_str().starts_with('%') => {
                        chars.next();
                        out.push('%');
                    }
                    c => out.push(c),
                }
            }
            out
        }
        None => exec.split_whitespace().next()?.to_string(),
    };
    (!program.is_empty()).then_some(program)
}

/// Whether a Horizon-generated `.desktop` entry has a broken `Exec` `argv[0]` containing `%`
/// (either unescaped `%20` or `%%20` which GLib rejects before field-code expansion).
fn has_broken_percent_exec(entry: &str) -> bool {
    let mut in_main = false;
    let (mut name, mut exec) = (None, None);
    for line in entry.lines().map(str::trim) {
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
        } else if let Some((key, value)) = line.split_once('=').filter(|_| in_main) {
            match key.trim() {
                "Name" if name.is_none() => name = Some(value.trim()),
                "Exec" if exec.is_none() => exec = Some(value.trim()),
                _ => {}
            }
        }
    }
    name == Some("UGN Rust Launcher")
        && exec.is_some_and(|e| {
            !e.starts_with(PERCENT_EXEC_PREFIX)
                && unquote_exec_first_word(e).is_some_and(|argv0| argv0.contains('%'))
        })
}

/// Whether an entry's program is there: a path that exists, or a bare name found on `path`
/// (`$PATH`), as menus look `TryExec` up.
fn target_exists(program: &str, path: Option<&OsStr>) -> bool {
    if program.contains('/') {
        return Path::new(program).exists();
    }
    path.is_some_and(|dirs| std::env::split_paths(dirs).any(|dir| dir.join(program).is_file()))
}

/// Whether the launcher may repair its own entry: there is none, or its unchanged
/// owned entry points at a missing program. Unowned/modified entries stay intact.
pub fn needs_repair_in(data: &Path, path: Option<&OsStr>) -> bool {
    match fs::read_to_string(data.join("applications").join(LAUNCHER_ENTRY)) {
        Ok(entry) => {
            ownership::owned_entry(data).unwrap_or(false)
                && (has_broken_percent_exec(&entry)
                    || !entry_target(&entry).is_some_and(|p| target_exists(&p, path)))
        }
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

/// What the entry starts: a distributor's wrapper (`HORIZON_LAUNCHER_DESKTOP_EXEC`) when one is
/// configured, else the AppImage the launcher runs from (the copy `current_exe` names is inside its
/// mount, gone once the launcher exits), else the binary at `exe`.
pub(crate) fn target(exe: &Path) -> PathBuf {
    target_from(exe, crate::backend::appimage_path().as_deref())
}

fn target_from(exe: &Path, appimage: Option<&Path>) -> PathBuf {
    std::env::var_os("HORIZON_LAUNCHER_DESKTOP_EXEC")
        .filter(|path| !path.is_empty())
        .map_or_else(|| appimage.unwrap_or(exe).to_path_buf(), PathBuf::from)
}

/// Registers or updates UGN's owned entry, preserving existing unrelated files.
pub fn install(exe: &Path) -> Result<bool, String> {
    let data = data_home().ok_or("No home folder to put the menu entry in.")?;
    install_in(&data, &target(exe)).map_err(|e| format!("{}: {e}", data.display()))
}

/// At start: registers the launcher only when [`needs_repair_in`] says so. Returns whether it
/// wrote anything.
pub fn repair(exe: &Path) -> Result<bool, String> {
    let data = data_home().ok_or("No home folder to put the menu entry in.")?;
    if !needs_repair_in(&data, std::env::var_os("PATH").as_deref()) {
        return Ok(false);
    }
    install_in(&data, &target(exe)).map_err(|e| format!("{}: {e}", data.display()))
}

pub fn remove() -> Result<(), String> {
    let data = data_home().ok_or("No home folder.")?;
    remove_in(&data).map_err(|e| format!("{}: {e}", data.display()))
}

/// Whether an unchanged UGN-owned launcher entry is present.
pub fn installed() -> bool {
    data_home().is_some_and(|data| ownership::owned_entry(&data).unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_paths_are_quoted() {
        let entry = launcher_entry(Path::new("/home/a b/Horizon \"x\"/horizon-launcher"));
        assert!(entry.contains("Exec=\"/home/a b/Horizon \\\"x\\\"/horizon-launcher\"\n"));
        assert!(entry.contains("TryExec=/home/a b/Horizon \"x\"/horizon-launcher\n"));
        assert!(entry.contains("Icon=ugn-rust-launcher\n"));

        let percent = launcher_entry(Path::new("/home/u/Downloads/Horizon%20Launcher.AppImage"));
        assert!(
            percent.contains(
                "Exec=sh -c 'exec \"$1\"' _ \"/home/u/Downloads/Horizon%%20Launcher.AppImage\"\n"
            ),
            "{percent}"
        );
        let without_try = percent.replace("TryExec=", "X-Old=");
        assert_eq!(
            entry_target(&without_try).as_deref(),
            Some("/home/u/Downloads/Horizon%20Launcher.AppImage")
        );

        // A familiar name or broken Exec cannot establish ownership. Both an
        // unrecorded old entry and a custom third-party entry are preserved.
        let data = std::env::temp_dir().join(format!(
            "horizon-desktop-percent-repair-{}",
            std::process::id()
        ));
        let apps = data.join("applications");
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(&apps).unwrap();
        let target_bin = data.join("Horizon%20Launcher.AppImage");
        fs::write(&target_bin, b"").unwrap();
        let target_unix = target_bin.to_string_lossy().replace('\\', "/");
        let broken_entry = format!(
            "[Desktop Entry]\nName=UGN Rust Launcher\nExec=\"{}\"\nTryExec={target_unix}\n",
            target_unix.replace('%', "%%"),
        );
        assert!(has_broken_percent_exec(&broken_entry));
        fs::write(apps.join(LAUNCHER_ENTRY), broken_entry).unwrap();
        assert!(!needs_repair_in(&data, None));

        let custom_entry = format!(
            "[Desktop Entry]\nName=My Custom Launcher\nExec=\"/opt/other\"\nTryExec={target_unix}\n",
        );
        fs::write(apps.join(LAUNCHER_ENTRY), custom_entry).unwrap();
        assert!(!needs_repair_in(&data, None));
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn installs_follows_a_moved_binary_and_removes() {
        let data = std::env::temp_dir().join(format!("horizon-desktop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        assert!(install_in(&data, Path::new("/opt/a/horizon-launcher")).unwrap());
        assert!(!install_in(&data, Path::new("/opt/a/horizon-launcher")).unwrap());
        let png = data.join("icons/hicolor/64x64/apps/ugn-rust-launcher.png");
        assert!(fs::read(&png).unwrap().starts_with(b"\x89PNG"));
        assert!(data
            .join("icons/hicolor/scalable/apps/ugn-rust-launcher.svg")
            .exists());
        assert!(install_in(&data, Path::new("/opt/b/horizon-launcher")).unwrap());
        let entry = fs::read_to_string(data.join("applications").join(LAUNCHER_ENTRY)).unwrap();
        assert!(entry.contains("Exec=\"/opt/b/horizon-launcher\""));
        remove_in(&data).unwrap();
        assert!(!data.join("applications").join(LAUNCHER_ENTRY).exists());
        assert!(!png.exists());
        remove_in(&data).unwrap();
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn the_target_is_try_exec_else_the_first_word_of_exec() {
        let ours = launcher_entry(Path::new("/opt/a b/horizon \"x\"/horizon-launcher"));
        assert_eq!(
            entry_target(&ours).as_deref(),
            Some("/opt/a b/horizon \"x\"/horizon-launcher")
        );
        let without_try = ours.replace("TryExec=", "X-Old=");
        assert_eq!(
            entry_target(&without_try).as_deref(),
            Some("/opt/a b/horizon \"x\"/horizon-launcher")
        );
        let wrapper = "[Desktop Entry]\nExec=flatpak run dev.horizon.Launcher %U\n";
        assert_eq!(entry_target(wrapper).as_deref(), Some("flatpak"));
        // Only the main group counts: an action's Exec is not the launcher.
        let action = "[Desktop Action play]\nExec=/a\n[Desktop Entry]\nExec=/b --x\n";
        assert_eq!(entry_target(action).as_deref(), Some("/b"));
        assert_eq!(entry_target("[Desktop Entry]\nName=Horizon\n"), None);
        assert_eq!(entry_target("[Desktop Entry]\nExec=\nTryExec=\n"), None);
    }

    /// Startup repairs only absent or unchanged owned entries. It never takes
    /// over an unowned entry, including one whose old target is gone.
    #[test]
    fn a_start_writes_the_entry_only_when_none_works() {
        let root =
            std::env::temp_dir().join(format!("horizon-desktop-repair-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (data, bin) = (root.join("data"), root.join("bin"));
        fs::create_dir_all(&bin).unwrap();
        let installed = bin.join("horizon-launcher");
        fs::write(&installed, b"").unwrap();
        let entry = data.join("applications").join(LAUNCHER_ENTRY);
        let path = Some(bin.as_os_str());

        // No entry: write one.
        assert!(needs_repair_in(&data, path));
        install_in(&data, &installed).unwrap();
        // Ours works: a build elsewhere leaves it alone.
        assert!(!needs_repair_in(&data, path));
        // So does one another launcher wrote, found on PATH or by its path.
        fs::write(&entry, "[Desktop Entry]\nExec=horizon-launcher %U\n").unwrap();
        assert!(!needs_repair_in(&data, path));
        assert!(!needs_repair_in(&data, None));
        // The program is gone (a deleted target/ folder, a moved binary): write it again.
        fs::remove_file(&entry).unwrap(); // reset this test's deliberately unowned fixture
        install_in(&data, &installed).unwrap();
        fs::remove_file(&installed).unwrap();
        assert!(needs_repair_in(&data, path));
        // A custom edit is preserved even when it starts nothing.
        fs::write(&entry, "[Desktop Entry]\nName=Horizon\n").unwrap();
        assert!(!needs_repair_in(&data, path));
        let _ = fs::remove_dir_all(&root);
    }

    /// Inside an AppImage the entry starts the AppImage, not the copy in its mount, which is gone
    /// when the launcher exits.
    #[test]
    fn an_appimage_entry_starts_the_appimage() {
        let exe = Path::new("/tmp/.mount_Horizon123/usr/bin/horizon-launcher");
        let appimage = Path::new("/home/a b/Horizon.AppImage");
        assert_eq!(target_from(exe, Some(appimage)), appimage);
        assert_eq!(target_from(exe, None), exe);
        // Quoted, so the space in the player's folder survives.
        assert!(launcher_entry(&target_from(exe, Some(appimage)))
            .contains("Exec=\"/home/a b/Horizon.AppImage\"\n"));
    }

    #[test]
    fn unowned_entries_and_icons_survive_install_and_remove() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        let menu = data.join("applications").join(LAUNCHER_ENTRY);
        let icon = data.join("icons/hicolor/64x64/apps/ugn-rust-launcher.png");
        let game = data.join("applications").join(GAME_ENTRY);
        fs::create_dir_all(menu.parent().unwrap()).unwrap();
        fs::create_dir_all(icon.parent().unwrap()).unwrap();
        let custom = b"[Desktop Entry]\nName=My launcher\nExec=/missing/custom\n";
        fs::write(&menu, custom).unwrap();
        fs::write(&game, b"custom game entry").unwrap();
        fs::write(&icon, b"custom icon").unwrap();
        assert!(!needs_repair_in(data, None));
        assert!(!install_in(data, Path::new("/opt/ugn/launcher")).unwrap());
        remove_in(data).unwrap();
        assert_eq!(fs::read(menu).unwrap(), custom);
        assert_eq!(fs::read(game).unwrap(), b"custom game entry");
        assert_eq!(fs::read(icon).unwrap(), b"custom icon");
    }

    #[test]
    fn removing_owned_entries_preserves_custom_icons_and_other_files() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        let custom_icon = data.join("icons/hicolor/64x64/apps/ugn-rust-launcher.png");
        fs::create_dir_all(custom_icon.parent().unwrap()).unwrap();
        fs::write(&custom_icon, b"pre-existing art").unwrap();
        install_in(data, Path::new("/opt/ugn/launcher")).unwrap();
        let changed_icon = data.join("icons/hicolor/128x128/apps/ugn-rust-launcher.png");
        fs::write(&changed_icon, b"edited installed art").unwrap();
        let other = data.join("applications/other.desktop");
        fs::write(&other, b"other app").unwrap();
        remove_in(data).unwrap();
        assert!(!data.join("applications").join(LAUNCHER_ENTRY).exists());
        assert!(!data.join("applications").join(GAME_ENTRY).exists());
        assert!(!data
            .join("icons/hicolor/256x256/apps/ugn-rust-launcher.png")
            .exists());
        assert_eq!(fs::read(custom_icon).unwrap(), b"pre-existing art");
        assert_eq!(fs::read(changed_icon).unwrap(), b"edited installed art");
        assert_eq!(fs::read(other).unwrap(), b"other app");
    }

    #[test]
    fn a_retargeted_menu_keeps_its_icons_on_update_and_remove() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        install_in(data, Path::new("/opt/ugn/launcher")).unwrap();
        let menu = data.join("applications").join(LAUNCHER_ENTRY);
        let retargeted = launcher_entry(Path::new("/opt/another/launcher"));
        fs::write(&menu, &retargeted).unwrap();
        let icon = data.join("icons/hicolor/64x64/apps/ugn-rust-launcher.png");
        let original_icon = fs::read(&icon).unwrap();
        assert!(!ownership::owned_entry(data).unwrap());
        assert!(!install_in(data, Path::new("/opt/ugn/new-launcher")).unwrap());
        remove_in(data).unwrap();
        assert_eq!(fs::read_to_string(menu).unwrap(), retargeted);
        assert_eq!(fs::read(icon).unwrap(), original_icon);
    }

    #[test]
    fn a_modified_game_entry_keeps_the_icon_it_can_still_use() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path();
        install_in(data, Path::new("/opt/ugn/launcher")).unwrap();
        let game = data.join("applications").join(GAME_ENTRY);
        let custom = b"[Desktop Entry]\nExec=/another/game\nIcon=ugn-rust-launcher\n";
        fs::write(&game, custom).unwrap();
        let icon = data.join("icons/hicolor/64x64/apps/ugn-rust-launcher.png");
        let original = fs::read(&icon).unwrap();
        remove_in(data).unwrap();
        assert_eq!(fs::read(game).unwrap(), custom);
        assert_eq!(fs::read(icon).unwrap(), original);
        assert!(!data.join("applications").join(LAUNCHER_ENTRY).exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_icon_directory_is_refused_before_any_publication() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let other = root.path().join("other");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("keep"), b"untouched").unwrap();
        std::os::unix::fs::symlink(&other, data.join("icons")).unwrap();
        assert!(install_in(&data, Path::new("/opt/ugn/launcher")).is_err());
        assert!(!data.join("applications").exists());
        assert_eq!(fs::read(other.join("keep")).unwrap(), b"untouched");
    }
}
