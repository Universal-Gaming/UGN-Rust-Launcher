"""Execute only compiled public capability metadata, never game or sign-in actions."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

WINDOWS = os.name == "nt"
TIMEOUT = 30
MAX_OUTPUT = 256 * 1024
PROGRAMS = {"horizon-launcher.exe": ["--json", "account"], "horizon-client.exe": ["--launch-api"]}
CRT = re.compile(r"(?:vcruntime140(?:_1|_threads)?|msvcp140(?:_1|_2|_atomic_wait|_codecvt_ids)?|concrt140)\.dll", re.I)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def checksum(data):
    return hashlib.sha256(data).hexdigest()


def _object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "Duplicate compiled capability JSON member")
        result[key] = value
    return result


def _environment(home):
    removed = {"HOME", "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP"}
    environment = {key: value for key, value in os.environ.items()
                   if not key.upper().startswith(("HORIZON_", "UGN_", "XDG_")) and key.upper() not in removed}
    locations = {
        "HOME": "profile", "USERPROFILE": "profile", "APPDATA": "roaming", "LOCALAPPDATA": "local",
        "TEMP": "temp", "TMP": "temp", "HORIZON_HOME": "game", "HORIZON_LAUNCHER_HOME": "launcher",
        "XDG_DATA_HOME": "data", "XDG_CONFIG_HOME": "config", "XDG_CACHE_HOME": "cache",
        "HORIZON_LAUNCHER_TRASH": "trash", "HORIZON_LAUNCHER_CLIPBOARD": "clipboard",
        "HORIZON_LAUNCHER_DESKTOP": "desktop", "UGN_ONLINE_SETUP_HOME": "online",
    }
    for key, name in locations.items():
        directory = home / name
        directory.mkdir(exist_ok=True)
        environment[key] = str(directory)
    environment.update({
        "HOMEDRIVE": home.drive, "HOMEPATH": str(home / "profile")[len(home.drive):],
        "HORIZON_LAUNCHER_LOCATION_FILE": str(home / "location.json"),
        "HORIZON_NO_KEYCHAIN": "1", "HORIZON_NO_AUDIO": "1", "HORIZON_NO_HEARTBEAT": "1",
        "HORIZON_TELEMETRY_URL": "off", "HORIZON_LAUNCHER_NO_SELF_UPDATE": "1",
        "UGN_LAUNCHER_NO_UPDATE_CHECK": "1",
    })
    return environment


def _run_metadata(command, *, cwd, env):
    require(WINDOWS, "Compiled Windows public capability verification requires Windows")
    options = {"creationflags": 0x08000000}  # CREATE_NO_WINDOW; no visible helper console.
    if hasattr(subprocess, "STARTUPINFO"):
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        options["startupinfo"] = startup
    # Files bound memory use even if a damaged program emits excessive diagnostics.
    with tempfile.TemporaryFile() as output, tempfile.TemporaryFile() as errors:
        try:
            result = subprocess.run(command, cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                                    stdout=output, stderr=errors, timeout=TIMEOUT, check=False, **options)
        except subprocess.TimeoutExpired as error:
            raise ValueError("Compiled public capability probe timed out") from error
        except OSError as error:
            raise ValueError("Compiled public capability probe could not start") from error
        require(result.returncode == 0, "Compiled public capability probe exited unsuccessfully")
        output.seek(0, 2)
        errors.seek(0, 2)
        require(output.tell() <= MAX_OUTPUT and errors.tell() <= MAX_OUTPUT,
                "Compiled public capability output exceeds limits")
        output.seek(0)
        return output.read()


def _capability(program, output):
    require(isinstance(output, bytes) and len(output) <= MAX_OUTPUT,
            "Compiled public capability output exceeds limits")
    try:
        metadata = json.loads(output.decode("utf-8-sig"), object_pairs_hook=_object)
    except (UnicodeError, json.JSONDecodeError) as error:
        raise ValueError("Compiled public capability output is not valid JSON") from error
    require(isinstance(metadata, dict), "Compiled public capability metadata is missing")
    if program == "horizon-client.exe":
        metadata = metadata.get("ugn_authorization")
        required = "required_for_gameplay"
    else:
        required = "gameplay_requires_owner"
    require(isinstance(metadata, dict) and metadata.get(required) is True
            and metadata.get("development_harness") is False,
            "Public package requires the compiled ownership gate and forbids development harnesses: " + program)
    if program == "horizon-launcher.exe":
        require(metadata.get("sign_in_configured") is True,
                "Public launcher requires compiled publisher sign-in configuration")


def probe_payload(archive, files, additions=None, *, prefix="payload/", verify_runtime=None):
    """Probe exact inventoried binaries with verified CRT only; no supplied JSON is accepted."""
    additions = additions or {}
    require(PROGRAMS.keys() <= files.keys(), "Missing public capability executable")
    require(not PROGRAMS.keys() & additions.keys(), "Runtime additions cannot replace a public executable")
    names = set(PROGRAMS) | {name for name in files.keys() | additions.keys() if CRT.fullmatch(name)}
    with tempfile.TemporaryDirectory(prefix="ugn-public-cap-") as temporary:
        root = Path(temporary)
        require(str(root).isascii(), "Public capability probes require an ASCII temporary directory")
        stage = root / "programs"
        stage.mkdir()
        expected = {}
        for name in sorted(names):
            data = additions[name] if name in additions else archive.read(prefix + name)
            require(name not in files or checksum(data) == files[name],
                    "Staged public capability file checksum differs: " + name)
            expected[name] = checksum(data)
            (stage / name).write_bytes(data)
        for name in sorted(names - PROGRAMS.keys()):
            require(callable(verify_runtime), "Public capability CRT signature verification is required")
            verify_runtime(stage / name)
        for name, arguments in PROGRAMS.items():
            require(all(checksum((stage / item).read_bytes()) == value for item, value in expected.items()),
                    "Staged public capability files changed before execution")
            home = root / ("state-" + name)
            home.mkdir()
            cwd = home / "cwd"
            cwd.mkdir()
            output = _run_metadata([str(stage / name), *arguments], cwd=cwd, env=_environment(home))
            require(all(checksum((stage / item).read_bytes()) == value for item, value in expected.items()),
                    "Staged public capability files changed during execution")
            _capability(name, output)
