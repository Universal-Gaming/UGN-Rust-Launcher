#!/usr/bin/env python3
"""Exercise a verified installer on this Windows host with reversible HKCU registration.

All filesystem writes are confined to source/.local/release-audit/installer-qa.
No game, account UI, runtime installer, or user's installed program is launched.
The two public application-registration subtrees are backed up and restored in
finally. This is not a clean-Windows test.
"""
import argparse
import base64
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import threading
import time
import winreg

# Importing build helpers must not leave cache files outside the QA directory.
sys.dont_write_bytecode = True
import package_ugn_portable as portable

ROOT = Path(__file__).resolve().parents[1]
ANCHOR = ROOT.parent / "source/.local/release-audit/installer-qa"
PARENT = r"Software\UGN Studios"
REGISTRATION = r"Software\UGN Studios\Launcher"
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\UGNWorldsLauncher"
KEYS = [REGISTRATION, UNINSTALL]
DACL_INFORMATION = 4
ADVAPI = ctypes.WinDLL("advapi32", use_last_error=True)
ADVAPI.RegGetKeySecurity.argtypes = [wintypes.HKEY, wintypes.DWORD, wintypes.LPVOID, ctypes.POINTER(wintypes.DWORD)]
ADVAPI.RegSetKeySecurity.argtypes = [wintypes.HKEY, wintypes.DWORD, wintypes.LPVOID]
ADVAPI.RegDeleteTreeW.argtypes = [wintypes.HKEY, wintypes.LPCWSTR]


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def sd(key):
    size = wintypes.DWORD()
    code = ADVAPI.RegGetKeySecurity(int(key), DACL_INFORMATION, None, ctypes.byref(size))
    check(code in {0, 122}, "Cannot snapshot registration permissions")
    data = ctypes.create_string_buffer(size.value)
    check(ADVAPI.RegGetKeySecurity(int(key), DACL_INFORMATION, data, ctypes.byref(size)) == 0,
          "Cannot snapshot registration permissions")
    return base64.b64encode(data.raw[:size.value]).decode("ascii")


def snapshot(path, recursive=True):
    try:
        key = winreg.OpenKey(winreg.HKEY_CURRENT_USER, path, 0, winreg.KEY_READ)
    except FileNotFoundError:
        return None
    with key:
        count_keys, count_values, _ = winreg.QueryInfoKey(key)
        values = []
        for index in range(count_values):
            name, value, kind = winreg.EnumValue(key, index)
            encoded = {"binary": base64.b64encode(value).decode("ascii")} if isinstance(value, bytes) else value
            values.append([name, encoded, kind])
        names = [winreg.EnumKey(key, index) for index in range(count_keys)]
        return {"values": sorted(values), "dacl": sd(key),
                "children": {name: snapshot(path + "\\" + name) for name in sorted(names)} if recursive else sorted(names)}


def set_snapshot(path, state):
    code = ADVAPI.RegDeleteTreeW(int(winreg.HKEY_CURRENT_USER), path)
    check(code in {0, 2}, "Could not clear the temporary UGN registration")
    if state is None:
        return
    with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, path, 0, winreg.KEY_ALL_ACCESS) as key:
        for name, value, kind in state["values"]:
            if isinstance(value, dict):
                value = base64.b64decode(value["binary"])
            winreg.SetValueEx(key, name, 0, kind, value)
        for name, child in state["children"].items():
            set_snapshot(path + "\\" + name, child)
        security = ctypes.create_string_buffer(base64.b64decode(state["dacl"]))
        check(ADVAPI.RegSetKeySecurity(int(key), DACL_INFORMATION, security) == 0,
              "Could not restore UGN registration permissions")


def restore(before):
    # The installer removes an empty UGN Studios parent. Recreate its original
    # values/permissions if necessary, without touching other UGN applications.
    parent = before["parent"]
    if parent is not None:
        with winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, PARENT, 0, winreg.KEY_ALL_ACCESS) as key:
            for name, value, kind in parent["values"]:
                if isinstance(value, dict):
                    value = base64.b64decode(value["binary"])
                winreg.SetValueEx(key, name, 0, kind, value)
            security = ctypes.create_string_buffer(base64.b64decode(parent["dacl"]))
            check(ADVAPI.RegSetKeySecurity(int(key), DACL_INFORMATION, security) == 0,
                  "Could not restore UGN parent permissions")
    for path in KEYS:
        set_snapshot(path, before[path])
    if parent is None:
        try:
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, PARENT)
        except FileNotFoundError:
            pass


def registrations():
    return {"parent": snapshot(PARENT, False), **{path: snapshot(path) for path in KEYS}}


def registration_access():
    # Refuse before changing registration unless this identity can recreate each
    # target below its existing parent and restore its original DACL afterward.
    for path in [PARENT, *KEYS, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"]:
        candidate = path
        while candidate:
            try:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, candidate, 0, winreg.KEY_ALL_ACCESS):
                    break
            except FileNotFoundError:
                candidate = candidate.rpartition("\\")[0]
        check(candidate, "Cannot guarantee restoration of the public UGN registration")


def runtime_ready():
    directory = ctypes.create_unicode_buffer(32768)
    count = ctypes.windll.kernel32.GetSystemDirectoryW(directory, len(directory))
    check(0 < count < len(directory), "Cannot verify the existing Windows runtime")
    check(all((Path(directory.value) / name).is_file() for name in ["vcruntime140.dll", "vcruntime140_1.dll"]),
          "The existing host runtime is absent; an isolated test must not install it")
    for view in [winreg.KEY_WOW64_32KEY, winreg.KEY_WOW64_64KEY]:
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                                r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64", 0, winreg.KEY_READ | view) as key:
                installed = winreg.QueryValueEx(key, "Installed")[0]
                version = tuple(winreg.QueryValueEx(key, part)[0] for part in ["Major", "Minor", "Bld", "Rbld"])
                if installed == 1 and version >= (14, 51, 36247, 0):
                    return version
        except FileNotFoundError:
            pass
    raise RuntimeError("Host runtime needs an update; refuse a test that could invoke UAC or change HKLM")


def environment(root):
    result = {key: value for key, value in os.environ.items()
              if not key.upper().startswith(("HORIZON_", "UGN_", "XDG_"))}
    locations = {
        "APPDATA": "roaming", "LOCALAPPDATA": "local", "USERPROFILE": "profile",
        "HOME": "profile", "TMP": "tmp", "TEMP": "tmp", "TMPDIR": "tmp",
        "HORIZON_HOME": "game", "HORIZON_LAUNCHER_HOME": "launcher",
        "HORIZON_LAUNCHER_LOCATION_FILE": "location.json", "XDG_DATA_HOME": "data",
        "XDG_CONFIG_HOME": "config", "XDG_CACHE_HOME": "cache", "XDG_RUNTIME_DIR": "runtime",
        "HORIZON_LAUNCHER_TRASH": "trash", "HORIZON_LAUNCHER_CLIPBOARD": "clipboard",
        "HORIZON_LAUNCHER_DESKTOP": "desktop", "UGN_ONLINE_SETUP_HOME": "online",
        "HORIZON_LAUNCHER_SETUP_DIR": "install", "PUBLIC": "public", "PROGRAMDATA": "programdata",
    }
    for key, relative in locations.items():
        path = root / relative
        if key != "HORIZON_LAUNCHER_LOCATION_FILE":
            path.mkdir(parents=True, exist_ok=True)
        result[key] = str(path)
    result.update(HORIZON_LAUNCHER_NO_SELF_UPDATE="1", UGN_LAUNCHER_NO_UPDATE_CHECK="1", HORIZON_NO_KEYCHAIN="1",
                  HORIZON_NO_AUDIO="1", HORIZON_TELEMETRY_URL="off", HORIZON_NO_HEARTBEAT="1")
    return result


def run(exe, args, root, env, name):
    check(exe.resolve().is_relative_to(root), "Refusing to run a program outside the QA directory")
    started = time.monotonic()
    with (root / (name + ".stdout.txt")).open("wb") as stdout, (root / (name + ".stderr.txt")).open("wb") as stderr:
        process = subprocess.Popen([str(exe), *args], cwd=root, env=env,
                                   stdout=stdout, stderr=stderr, creationflags=subprocess.CREATE_NO_WINDOW)
        try:
            code = process.wait(timeout=180)
        except subprocess.TimeoutExpired:
            # Stop only this test's process tree before restoring its registration.
            subprocess.run(["taskkill.exe", "/PID", str(process.pid), "/T", "/F"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                           creationflags=subprocess.CREATE_NO_WINDOW, check=False)
            process.wait(timeout=15)
            raise RuntimeError("Installer test timed out; its test process tree was terminated")
    return {"name": name, "exit_code": code, "seconds": round(time.monotonic() - started, 3)}


def verify_files(target, files):
    for name, expected in files.items():
        path = Path("\\\\?\\" + str(target / name))
        check(path.is_file() and portable.file_digest(path) == expected, "Installed payload checksum mismatch: " + name)
    return len(files)


def mcp_startup(exe, root, env):
    """Cross normal startup and keep stdio open while inherited cleanup could run."""
    check(exe.resolve().is_relative_to(root), "Refusing to start a program outside the QA directory")
    started = time.monotonic()
    with (root / "installed-startup.stderr.txt").open("wb") as stderr:
        process = subprocess.Popen([str(exe), "mcp"], cwd=root, env=env,
                                   stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr,
                                   creationflags=subprocess.CREATE_NO_WINDOW)
        ready = queue.Queue()
        reader = threading.Thread(target=lambda: ready.put(process.stdout.readline()), daemon=True)
        reader.start()
        try:
            request = {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}
            process.stdin.write((json.dumps(request) + "\n").encode("utf-8"))
            process.stdin.flush()
            first = ready.get(timeout=30)
            response = json.loads(first)
            check(response.get("id") == 1 and "result" in response, "Installed launcher MCP initialization failed")
            # Keep the real process alive through the historical background scan.
            threading.Event().wait(0.5)
            process.stdin.close()
            code = process.wait(timeout=30)
            (root / "installed-startup.stdout.txt").write_bytes(first + process.stdout.read())
            check(code == 0, "Installed launcher normal startup failed")
            return {"name": "installed-normal-startup", "exit_code": code,
                    "seconds": round(time.monotonic() - started, 3)}
        finally:
            if process.poll() is None:
                subprocess.run(["taskkill.exe", "/PID", str(process.pid), "/T", "/F"],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                               creationflags=subprocess.CREATE_NO_WINDOW, check=False)
                process.wait(timeout=15)
            reader.join(timeout=5)
            process.stdout.close()


def fixture_shortcut(path, target, root, env, icon=None):
    """Create only a scratch shell link; never execute its target or change focus."""
    check(path.resolve().is_relative_to(root) and target.resolve().is_relative_to(root),
          "Shortcut fixture escapes QA directory")
    path.parent.mkdir(parents=True, exist_ok=True)
    script = ("$ErrorActionPreference='Stop'; $shell=New-Object -ComObject WScript.Shell; "
              "$link=$shell.CreateShortcut($env:UGN_QA_LINK); $link.TargetPath=$env:UGN_QA_TARGET; "
              "$link.IconLocation=$env:UGN_QA_ICON; $link.Save()")
    powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    subprocess.run([str(powershell), "-NoProfile", "-NonInteractive", "-Command", script],
                   cwd=root, env=dict(env, UGN_QA_LINK=str(path), UGN_QA_TARGET=str(target), UGN_QA_ICON=str(icon or target)),
                   check=True, timeout=30, capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW)
    check(path.is_file(), "Scratch shortcut was not created")


def execute(installer, expected, output):
    check(os.name == "nt", "This acceptance test requires Windows")
    root = portable.unlinked(output)
    anchor = portable.unlinked(ANCHOR)
    check(root.is_relative_to(anchor) and root != anchor, "QA output must remain under source/.local/release-audit/installer-qa")
    check(not root.exists(), "Select a fresh QA output directory")
    version_runtime = runtime_ready()
    registration_access()
    with portable.public_archive(installer, expected) as archive:
        manifest, _, version = portable.verify_payload(archive)
        launcher = archive.read("payload/horizon-launcher.exe")
        notice = archive.read("payload/README.txt")
    before = registrations()
    root.mkdir(parents=True)
    (root / "registry-before.json").write_text(json.dumps(before, indent=2) + "\n", encoding="utf-8")
    report = {"version": version, "source_revision": manifest["source_revision"], "installer_sha256": expected,
              "host_runtime": version_runtime, "clean_windows_test": False, "steps": [], "passed": False}
    try:
        env = environment(root)
        programs = root / "bin"
        programs.mkdir()
        setup = programs / "UGN-Setup.exe"
        shutil.copyfile(installer, setup)
        uninstaller = programs / "uninstaller.exe"
        uninstaller.write_bytes(launcher)
        corrupt = programs / "corrupt-setup.exe"
        shutil.copyfile(setup, corrupt)
        with corrupt.open("r+b") as stream:
            stream.seek(-portable.FOOTER - 1, os.SEEK_END)
            value = stream.read(1)
            stream.seek(-1, os.SEEK_CUR)
            stream.write(bytes([value[0] ^ 1]))
        target = root / "install/UGN Rust Launcher"
        settings = root / "launcher/settings-sentinel.json"
        saved = root / "game/saves/acceptance-sentinel.txt"
        saved.parent.mkdir(parents=True)
        settings.write_bytes(b'{"preserve":"qa-only"}\n')
        saved.write_bytes(b"QA scratch save sentinel\n")
        sentinels = {settings: settings.read_bytes(), saved: saved.read_bytes()}
        # A technical-looking filename never proves that setup owns a file.
        # Cover both directories formerly scanned for orphaned uninstall images.
        for directory in [root / "tmp", root / "install"]:
            orphan = directory / "horizon-launcher-uninstall-user-backup.exe"
            orphan.write_bytes(b"unowned technical-prefix backup\n")
            sentinels[orphan] = orphan.read_bytes()
        def preserved():
            missing = [str(path.relative_to(root)) for path, value in sentinels.items()
                       if not path.is_file() or path.read_bytes() != value]
            report["preservation_failures"] = missing
            check(not missing, "A scratch preservation sentinel changed: " + ", ".join(missing))
        step = run(corrupt, ["setup", "--quiet", "--dir", str(root / "install")], root, env, "corrupt-refused")
        report["steps"].append(step)
        check(step["exit_code"] != 0 and not target.exists(), "Corrupt installer was not refused before installation")
        check(registrations() == before, "Corrupt installer altered registration")
        args = ["setup", "--quiet", "--dir", str(root / "install"), "--desktop-shortcut"]
        step = run(setup, args, root, env, "fresh-install")
        report["steps"].append(step)
        check(step["exit_code"] == 0, "Fresh installation failed; inspect the private stderr log")
        report["verified_installed_files"] = verify_files(target, manifest["files"])
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, REGISTRATION) as key:
            check(Path(winreg.QueryValueEx(key, "InstallDir")[0]) == target, "Setup registered an unexpected installation")
        check((root / "desktop/UGN Rust Launcher.lnk").is_file(), "Desktop shortcut missing")
        check((root / "roaming/Microsoft/Windows/Start Menu/Programs/UGN Rust Launcher.lnk").is_file(), "Start shortcut missing")
        preserved()
        unowned = target / "keep-user-data.txt"
        backup = target / "horizon-launcher.exe.user-backup"
        unowned.write_bytes(b"unowned user file\n")
        backup.write_bytes(b"unowned launcher backup\n")
        sentinels.update({unowned: unowned.read_bytes(), backup: backup.read_bytes()})
        for name in ["horizon-launcher.exe.old-user-backup", "horizon-launcher.exe.update-user-backup"]:
            sentinel = target / name
            sentinel.write_bytes(b"unowned startup-prefix backup\n")
            sentinels[sentinel] = sentinel.read_bytes()
        legacy_owned = root / "roaming/Microsoft/Windows/Start Menu/Programs/UGN Worlds Launcher.lnk"
        legacy_retargeted = root / "desktop/UGN Worlds Launcher.lnk"
        fixture_shortcut(legacy_owned, target / "horizon-launcher.exe", root, env)
        fixture_shortcut(legacy_retargeted, backup, root, env, icon=target / "horizon-launcher.exe")
        sentinels[legacy_retargeted] = legacy_retargeted.read_bytes()
        modified = target / "README.txt"
        modified.write_bytes(b"modified owned notice\n")
        step = run(setup, args, root, env, "modified-update-refused")
        report["steps"].append(step)
        check(step["exit_code"] != 0 and modified.read_bytes() == b"modified owned notice\n", "Update did not preserve a changed owned file")
        preserved()
        modified.write_bytes(notice)
        step = run(setup, args, root, env, "unchanged-update")
        report["steps"].append(step)
        check(step["exit_code"] == 0, "Updating an unchanged installation failed")
        check(not legacy_owned.exists(), "Update left the owned legacy product shortcut")
        report["legacy_owned_shortcut_retired"] = True
        report["legacy_retargeted_shortcut_preserved"] = legacy_retargeted.read_bytes() == sentinels[legacy_retargeted]
        verify_files(target, manifest["files"])
        preserved()
        report["steps"].append(mcp_startup(target / "horizon-launcher.exe", root, env))
        preserved()
        # Run the same verified launcher from outside the install directory. This
        # avoids MoveFileEx(DELAY_UNTIL_REBOOT) and any system pending-delete state.
        modified.write_bytes(b"modified owned notice\n")
        changed_launcher = target / "horizon-launcher.exe"
        changed_launcher.write_bytes(b"modified owned launcher\n")
        sentinels.update({modified: modified.read_bytes(), changed_launcher: changed_launcher.read_bytes()})
        step = run(uninstaller, ["uninstall", "--quiet"], root, env, "uninstall")
        report["steps"].append(step)
        check(step["exit_code"] == 0, "Uninstallation failed")
        missing = [str(path.relative_to(root)) for path, value in sentinels.items()
                   if not path.is_file() or path.read_bytes() != value]
        report["preservation_failures"] = missing
        check(not missing, "Uninstall removed modified/unowned files: " + ", ".join(missing))
        check(not (target / "horizon-prepare.exe").exists(), "Uninstall did not remove unchanged owned runtime")
        check(snapshot(REGISTRATION) is None and snapshot(UNINSTALL) is None, "Test registration remained after uninstall")
        report["passed"] = True
    except Exception as error:
        report["error"] = str(error)
    finally:
        try:
            restore(before)
            report["registration_restored"] = registrations() == before
            check(report["registration_restored"], "Original UGN registration differs after restoration")
        except Exception as error:
            report["registration_restored"] = False
            report["restoration_error"] = str(error)
        (root / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installer", type=Path, required=True)
    parser.add_argument("--installer-sha256", required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    report = execute(args.installer, args.installer_sha256, args.out)
    print(json.dumps(report, indent=2))
    raise SystemExit(0 if report["passed"] and report.get("registration_restored") else 1)


if __name__ == "__main__":
    main()
