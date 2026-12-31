use super::*;

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("horizon-shortcut-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn names_fit_every_system() {
    assert_eq!(
        file_name("Hardcore", System::Linux),
        "Hardcore (UGN Rust Launcher).desktop"
    );
    assert_eq!(
        file_name("A/B: C?", System::Windows),
        "A-B- C- (UGN Rust Launcher).lnk"
    );
    assert_eq!(
        file_name(" .. ", System::Mac),
        "Instance (UGN Rust Launcher).app"
    );
    assert_eq!(slug("port:all the mods"), "port-all-the-mods");
}

#[test]
fn a_linux_entry_plays_its_instance() {
    let entry = desktop_entry(
        Path::new("/opt/My Horizon/horizon-launcher"),
        "port:atm",
        "ATM",
    );
    assert!(entry.starts_with("[Desktop Entry]\nType=Application\nName=ATM\n"));
    assert!(entry
        .contains("\nExec=\"/opt/My Horizon/horizon-launcher\" play --instance \"port:atm\"\n"));
    assert!(entry.contains("\nTryExec=/opt/My Horizon/horizon-launcher\n"));
    assert!(entry.ends_with("\nX-Horizon-Instance=port:atm\n"));
    let odd = desktop_entry(Path::new("/x"), "a", "Two\nlines");
    assert!(odd.contains("Name=Two lines\n"));
}

#[test]
fn a_mac_app_runs_a_script_that_plays_its_instance() {
    let files = mac_app(
        Path::new("/Applications/Horizon Launcher.app/Contents/MacOS/horizon-launcher"),
        "it's",
        "Tom & Jerry",
    );
    let (_, plist, _) = &files[0];
    let plist = String::from_utf8(plist.clone()).unwrap();
    assert!(plist.contains("<string>Tom &amp; Jerry</string>"));
    assert!(plist.contains("<string>dev.horizon.instance.it-s</string>"));
    assert!(plist.contains("<key>LSUIElement</key>\n\t<true/>"));
    let (path, script, program) = &files[1];
    assert_eq!((*path, *program), ("Contents/MacOS/play", true));
    assert!(String::from_utf8(script.clone()).unwrap().ends_with(
        "exec '/Applications/Horizon Launcher.app/Contents/MacOS/horizon-launcher' play \
         --instance 'it'\\''s'\n"
    ));
    assert_eq!(files[2].1, MAC_ICON);
}

/// Reads a Shell Link back by its spec: the header, the LinkInfo's paths, and the strings.
fn read_lnk(b: &[u8]) -> (u32, String, String, Vec<String>) {
    let u32_at = |at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    assert_eq!(u32_at(0), 0x4C);
    assert_eq!(
        &b[4..20],
        &[1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]
    );
    let flags = u32_at(20);
    assert_eq!(u32_at(60), 1, "show normal");
    let info = 76;
    let size = u32_at(info) as usize;
    assert_eq!(u32_at(info + 4), 0x24);
    assert_eq!(u32_at(info + 8), 1);
    let volume = info + u32_at(info + 12) as usize;
    assert_eq!((u32_at(volume), u32_at(volume + 4)), (0x11, 3));
    let cstr = |at: usize| {
        let end = b[at..].iter().position(|&c| c == 0).unwrap();
        String::from_utf8(b[at..at + end].to_vec()).unwrap()
    };
    let ansi = cstr(info + u32_at(info + 16) as usize);
    assert_eq!(cstr(info + u32_at(info + 24) as usize), "");
    let wide_at = info + u32_at(info + 28) as usize;
    let wide: Vec<u16> = b[wide_at..]
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&c| c != 0)
        .collect();
    let wide = String::from_utf16(&wide).unwrap();
    assert_eq!(
        ansi.replace('?', ""),
        wide.replace(|c: char| !c.is_ascii(), "")
    );
    let mut at = info + size;
    let mut strings = Vec::new();
    for _ in 0..4 {
        let n = u16::from_le_bytes([b[at], b[at + 1]]) as usize;
        let units: Vec<u16> = b[at + 2..at + 2 + 2 * n]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        strings.push(String::from_utf16(&units).unwrap());
        at += 2 + 2 * n;
    }
    assert_eq!(&b[at..], &[0, 0, 0, 0], "the terminal block ends it");
    (flags, ansi, wide, strings)
}

#[test]
fn a_windows_shortcut_is_a_shell_link_to_the_launcher() {
    let exe = r"C:\Users\Zoé\AppData\Local\Horizon\horizon-launcher.exe";
    let b = lnk(exe, &windows_args("port:atm"), "Play ATM in Horizon");
    let (flags, ansi, wide, strings) = read_lnk(&b);
    assert_eq!(flags, 0x02 | 0x04 | 0x10 | 0x20 | 0x40 | 0x80);
    assert_eq!(
        ansi,
        r"C:\Users\Zo?\AppData\Local\Horizon\horizon-launcher.exe"
    );
    assert_eq!(wide, exe);
    assert_eq!(
        strings,
        [
            "Play ATM in Horizon",
            r"C:\Users\Zoé\AppData\Local\Horizon",
            "play --instance \"port:atm\"",
            exe,
        ]
    );
}

/// The shell-written shortcut keeps its persisted target and exact instance arguments.
#[cfg(windows)]
#[test]
fn the_shell_written_link_keeps_the_instance_it_plays() {
    let root = scratch("plays");
    let exe = root.join("UGN Rust Launcher").join("horizon-launcher.exe");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, b"x").unwrap();
    let link = root.join("Hardcore (Horizon).lnk");
    write_windows_link(
        &link,
        &exe,
        &windows_args("hardcore"),
        "Play Hardcore in Horizon",
    )
    .unwrap();
    assert!(owned(&link, &exe, "hardcore"));
    assert!(!owned(&link, &exe, "another"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn shortcuts_are_made_found_renamed_and_removed() {
    let root = scratch("make");
    let (desktop, menu, trash) = (
        root.join("Desktop"),
        root.join("applications"),
        root.join("trash"),
    );
    let bin = trash.clone();
    let trash_fn = move |p: &Path| desktop_seams::to_folder(p, &bin);
    let t: Trash = &trash_fn;
    // A path the shell accepts on the system running the test: Windows writes its shortcuts through
    // IShellLinkW, which refuses a Unix path.
    let program = root.join("horizon-launcher.exe");
    fs::write(&program, b"original private shortcut fixture").unwrap();
    let exe = program.as_path();
    for system in [System::Linux, System::Mac, System::Windows] {
        let made = make_in(
            system,
            &desktop,
            Some(&menu),
            exe,
            "hardcore",
            "Hardcore",
            t,
        )
        .unwrap();
        assert_eq!(made[0], desktop.join(file_name("Hardcore", system)));
        assert_eq!(find_in(&desktop, Some(&menu), exe, "hardcore"), {
            let mut m = made.clone();
            m.sort();
            m
        });
        // Again: rewritten in place, nothing in the trash.
        make_in(
            system,
            &desktop,
            Some(&menu),
            exe,
            "hardcore",
            "Hardcore",
            t,
        )
        .unwrap();
        assert!(!trash.exists());
        // Renamed: the old one goes, the new one is there.
        let made = make_in(system, &desktop, Some(&menu), exe, "hardcore", "Hard", t).unwrap();
        assert!(made[0].ends_with(file_name("Hard", system)));
        assert!(!desktop.join(file_name("Hardcore", system)).exists());
        assert!(find_in(&desktop, Some(&menu), exe, "skyblock").is_empty());
        let gone = remove_in(&desktop, Some(&menu), exe, "hardcore", t).unwrap();
        assert_eq!(gone.len(), made.len());
        assert!(find_in(&desktop, Some(&menu), exe, "hardcore").is_empty());
        fs::remove_dir_all(&trash).unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let made = make_in(System::Mac, &desktop, None, exe, "a", "A", t).unwrap();
        let mode = fs::metadata(made[0].join("Contents/MacOS/play"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111);
    }
    // Someone else's file of that name stays.
    fs::write(desktop.join("Mine (UGN Rust Launcher).desktop"), "not ours").unwrap();
    let err = make_in(System::Linux, &desktop, None, exe, "mine", "Mine", t).unwrap_err();
    assert!(
        err.contains("isn't a verified shortcut for this instance"),
        "{err}"
    );
    fs::remove_dir_all(&root).unwrap();
}

fn legacy_entry(exe: &Path, id: &str, name: &str) -> String {
    desktop_entry(exe, id, name).replace(
        &format!(
            "Comment={}\n",
            trf("Play {name} in UGN Rust Launcher", &[("name", name)])
        ),
        &format!("Comment=Play {name} in Horizon\n"),
    )
}

#[test]
fn migration_and_removal_preserve_retargeted_and_unowned_entries() {
    let root = scratch("legacy-ownership");
    let desktop = root.join("Desktop");
    let menu = root.join("applications");
    let bin = root.join("trash");
    fs::create_dir_all(&desktop).unwrap();
    let exe = root.join("launcher");
    let other = root.join("someone-elses-program");
    fs::write(&exe, b"private launcher fixture").unwrap();
    fs::write(&other, b"private unrelated fixture").unwrap();
    let legacy = desktop.join("Earlier (Horizon).desktop");
    let retargeted = desktop.join("Retargeted (Horizon).desktop");
    let modified = desktop.join("Modified (Horizon).desktop");
    let unowned = desktop.join("Unowned (Horizon).desktop");
    let translated = desktop.join("Translated (UGN Rust Launcher).desktop");
    let legacy_bytes = legacy_entry(&exe, "survival", "Earlier");
    let retargeted_bytes = legacy_entry(&other, "survival", "Retargeted");
    let modified_bytes = format!(
        "{}Hidden=true\n",
        legacy_entry(&exe, "survival", "Modified")
    );
    fs::write(&legacy, &legacy_bytes).unwrap();
    fs::write(&retargeted, &retargeted_bytes).unwrap();
    fs::write(&modified, &modified_bytes).unwrap();
    fs::write(&unowned, b"a user's unrelated file").unwrap();
    let translated_bytes = desktop_entry(&exe, "survival", "Translated").replace(
        &format!(
            "Comment={}\n",
            trf(
                "Play {name} in UGN Rust Launcher",
                &[("name", "Translated")]
            )
        ),
        "Comment=使用 UGN Rust Launcher 游玩 Translated\n",
    );
    fs::write(&translated, &translated_bytes).unwrap();
    let trash_fn = |path: &Path| desktop_seams::to_folder(path, &bin);
    let made = make_in(
        System::Linux,
        &desktop,
        Some(&menu),
        &exe,
        "survival",
        "Current",
        &trash_fn,
    )
    .unwrap();
    assert_eq!(
        made[0].file_name().unwrap(),
        "Current (UGN Rust Launcher).desktop"
    );
    assert_eq!(
        fs::read_to_string(bin.join("Earlier (Horizon).desktop")).unwrap(),
        legacy_bytes
    );
    assert!(!legacy.exists());
    assert_eq!(
        fs::read_to_string(bin.join("Translated (UGN Rust Launcher).desktop")).unwrap(),
        translated_bytes
    );
    assert!(!translated.exists());
    assert_eq!(fs::read_to_string(&retargeted).unwrap(), retargeted_bytes);
    assert_eq!(fs::read_to_string(&modified).unwrap(), modified_bytes);
    assert_eq!(fs::read(&unowned).unwrap(), b"a user's unrelated file");
    assert_eq!(
        remove_in(&desktop, Some(&menu), &exe, "survival", &trash_fn)
            .unwrap()
            .len(),
        2
    );
    assert_eq!(fs::read_to_string(&retargeted).unwrap(), retargeted_bytes);
    assert_eq!(fs::read_to_string(&modified).unwrap(), modified_bytes);
    assert_eq!(fs::read(&unowned).unwrap(), b"a user's unrelated file");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn desktop_and_menu_collisions_refuse_before_migrating_an_owned_legacy_link() {
    let root = scratch("collision-preservation");
    let desktop = root.join("Desktop");
    let menu = root.join("applications");
    let bin = root.join("trash");
    fs::create_dir_all(&desktop).unwrap();
    fs::create_dir_all(&menu).unwrap();
    let exe = root.join("launcher");
    let other = root.join("other");
    fs::write(&exe, b"private launcher fixture").unwrap();
    fs::write(&other, b"other private fixture").unwrap();
    let legacy = desktop.join("Earlier (Horizon).desktop");
    let before = legacy_entry(&exe, "survival", "Earlier");
    fs::write(&legacy, &before).unwrap();
    let destination = desktop.join("Current (UGN Rust Launcher).desktop");
    let retargeted = desktop_entry(&other, "survival", "Current");
    fs::write(&destination, &retargeted).unwrap();
    let trash_fn = |path: &Path| desktop_seams::to_folder(path, &bin);
    assert!(make_in(
        System::Linux,
        &desktop,
        Some(&menu),
        &exe,
        "survival",
        "Current",
        &trash_fn
    )
    .is_err());
    assert_eq!(fs::read_to_string(&destination).unwrap(), retargeted);
    assert_eq!(fs::read_to_string(&legacy).unwrap(), before);
    assert!(!bin.exists());
    fs::remove_file(&destination).unwrap();
    let menu_entry = menu.join("horizon-instance-survival.desktop");
    fs::write(&menu_entry, b"unowned application entry").unwrap();
    assert!(make_in(
        System::Linux,
        &desktop,
        Some(&menu),
        &exe,
        "survival",
        "Current",
        &trash_fn
    )
    .is_err());
    assert_eq!(fs::read(&menu_entry).unwrap(), b"unowned application entry");
    assert_eq!(fs::read_to_string(&legacy).unwrap(), before);
    assert!(!destination.exists());
    assert!(!bin.exists());
    fs::remove_dir_all(root).unwrap();
}

#[cfg(any(windows, unix))]
#[test]
fn broken_link_collisions_and_linked_desktops_are_preserved() {
    let root = scratch("link-preservation");
    let desktop = root.join("Desktop");
    let outside = root.join("user-owned-folder");
    fs::create_dir_all(&desktop).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let exe = root.join("launcher");
    fs::write(&exe, b"private launcher fixture").unwrap();
    let destination = desktop.join("Current (UGN Rust Launcher).desktop");
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(root.join("missing"), &destination);
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(root.join("missing"), &destination);
    if let Err(error) = linked {
        eprintln!("symlink preservation subcase unavailable on this host: {error}");
        fs::remove_dir_all(root).unwrap();
        return;
    }
    let trash_fn = |_: &Path| -> Result<(), String> { panic!("a user link must never be trashed") };
    assert!(make_in(
        System::Linux,
        &desktop,
        None,
        &exe,
        "survival",
        "Current",
        &trash_fn
    )
    .is_err());
    assert!(fs::symlink_metadata(&destination)
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(remove_in(&desktop, None, &exe, "survival", &trash_fn)
        .unwrap()
        .is_empty());
    fs::remove_file(&destination).unwrap();
    let linked_desktop = root.join("linked-desktop");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &linked_desktop).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&outside, &linked_desktop).unwrap();
    assert!(make_in(
        System::Linux,
        &linked_desktop,
        None,
        &exe,
        "survival",
        "Current",
        &trash_fn
    )
    .is_err());
    assert!(fs::read_dir(&outside).unwrap().next().is_none());
    #[cfg(unix)]
    fs::remove_file(&linked_desktop).unwrap();
    #[cfg(windows)]
    fs::remove_dir(&linked_desktop).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
fn shell_link_migration_requires_the_actual_program_and_exact_instance() {
    let root = scratch("shell-ownership");
    let desktop = root.join("Desktop");
    fs::create_dir_all(&desktop).unwrap();
    let exe = root.join("launcher.exe");
    let other = root.join("other.exe");
    fs::write(&exe, b"original private launcher fixture").unwrap();
    fs::write(&other, b"original unrelated fixture").unwrap();
    let legacy = desktop.join("Earlier (Horizon).lnk");
    let retargeted = desktop.join("Retargeted (Horizon).lnk");
    let another = desktop.join("Another (Horizon).lnk");
    write_windows_link(
        &legacy,
        &exe,
        &windows_args("survival"),
        "Play Earlier in Horizon",
    )
    .unwrap();
    write_windows_link(
        &retargeted,
        &other,
        &windows_args("survival"),
        "Play Retargeted in Horizon",
    )
    .unwrap();
    write_windows_link(
        &another,
        &exe,
        &windows_args("creative"),
        "Play Another in Horizon",
    )
    .unwrap();
    let before = fs::read(&retargeted).unwrap();
    let another_before = fs::read(&another).unwrap();
    let bin = root.join("trash");
    let trash_fn = |path: &Path| desktop_seams::to_folder(path, &bin);
    let made = make_in(
        System::Windows,
        &desktop,
        None,
        &exe,
        "survival",
        "Current",
        &trash_fn,
    )
    .unwrap();
    assert_eq!(
        made[0].file_name().unwrap(),
        "Current (UGN Rust Launcher).lnk"
    );
    assert!(!legacy.exists());
    assert!(bin.join("Earlier (Horizon).lnk").is_file());
    assert_eq!(fs::read(&retargeted).unwrap(), before);
    assert_eq!(fs::read(&another).unwrap(), another_before);
    assert_eq!(
        remove_in(&desktop, None, &exe, "survival", &trash_fn).unwrap(),
        made
    );
    assert_eq!(fs::read(&retargeted).unwrap(), before);
    assert_eq!(fs::read(&another).unwrap(), another_before);
    fs::remove_dir_all(root).unwrap();
}
