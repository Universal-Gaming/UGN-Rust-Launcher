#!/usr/bin/env python3
"""Build a public Windows SFX from explicit public inventories, never private data."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path, PurePosixPath
import shutil
import struct
import subprocess
from datetime import datetime
from zipfile import ZIP_DEFLATED, ZipFile

from check_imports import pe_imports, windows_allowed
from check_pe_arch import pe_machine
from package_ugn_complete_private import physical, digest, inventory, copy_verified, GAME_HASH
from package_ugn_portable import safe_name, unlinked
import package_ugn_portable as portable

ROOT = Path(__file__).resolve().parents[1]
MAGIC = b'UGN-WORLDS-SETUP-V1\0'
FILENAME = 'UGN-Rust-Launcher-Setup-Windows-x64.exe'
PARITY = 'mods/horizon/src/test/java/dev/horizonlab/parity'
RETAINED_SOURCES = 'retained-helper-sources'
CURRENT_DOCS = {
    'docs/ugn-windows-installer.md', 'docs/ugn-portable.md',
    'docs/ugn-online-preview.md', 'docs/ugn-local-preview.md', 'docs/ugn-native-flow-testing.md',
}
REPLACED = {
    'UGN-Rust-Launcher.exe', 'UGN-Worlds-Launcher.exe', 'horizon-launcher.exe', 'README.md', 'README.txt',
    'SOURCE-REVISION.txt', 'UGN-LAUNCHER-VERSION.txt', 'UGN-Worlds.exe',
    'UGN-Rust-Launcher-Client.exe', 'horizon-client.exe', 'research-lock.json', *CURRENT_DOCS,
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def powershell_json(command, env):
    """Use a clean module search path for Windows signature/metadata probes.

    The release runner uses PowerShell 7. Starting Windows PowerShell 5.1
    from that environment can inherit incompatible PowerShell 7 modules.
    Prefer the installed PowerShell 7 and let the chosen shell initialize
    its own module path. Never retry or accept an invalid signature.
    """
    shell = shutil.which('pwsh.exe') or shutil.which('powershell.exe')
    require(shell is not None, 'PowerShell is required for Windows signature verification')
    clean_env = {key: value for key, value in env.items() if key.upper() != 'PSMODULEPATH'}
    script = ("$ErrorActionPreference='Stop'; "
              "[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); "
              "Import-Module Microsoft.PowerShell.Security -ErrorAction Stop; " + command)
    return json.loads(subprocess.check_output(
        [shell, '-NoProfile', '-NonInteractive', '-Command', script],
        env=clean_env, text=True, encoding='utf-8'))


def validate_native_client(path, expected_sha256, source_revision, candidate_revision):
    """Require a pinned rebuild instead of relabeling the old donor binary."""
    require(re.fullmatch(r'[0-9a-f]{40}', source_revision or '')
            and source_revision == candidate_revision, 'Native client source must match the candidate revision')
    require(re.fullmatch(r'[0-9a-f]{64}', expected_sha256 or ''), 'Supply the rebuilt native client SHA-256')
    require(expected_sha256 != GAME_HASH, 'The historical donor native binary is not a rebranded rebuild')
    path = unlinked(path)
    require(digest(path) == expected_sha256, 'Rebuilt native client checksum differs')
    data = physical(path).read_bytes()
    require(pe_machine(data) == 0x8664, 'Rebuilt native client must be Windows x64')
    require(all(windows_allowed(dep) or dep.lower() in {'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll'}
                for dep in pe_imports(data)), 'Unpackaged rebuilt native client dependency')
    return path


def exporter_key(root):
    h = hashlib.sha256(b'exporters-v1 --release -proc:none -encoding UTF-8')
    h.update(physical(root / 'crates/horizon-prepare/src/exporters.rs').read_bytes().replace(b'\r', b''))
    files = sorted(physical(root / PARITY).rglob('*.java'), key=lambda p: p.as_posix())
    for path in files + [physical(root / 'research-lock.json')]:
        data = path.read_bytes().replace(b'\r', b'')
        h.update((path.relative_to(physical(root)).as_posix() + '\0' + str(len(data)) + '\0').encode())
        h.update(data)
    return h.hexdigest()


def retained_public_file(name):
    safe_name(name)
    return name not in REPLACED and name.split('/')[0].lower() != 'compatibility-provider'


def runtime_source(name):
    return name.startswith(PARITY + '/') or name.startswith('crates/horizon-prepare/')


def current_runtime_sources():
    """All tracked preparer/exporter inputs, including files newer than the donor."""
    names = subprocess.check_output(['git', 'ls-files', '--', 'crates/horizon-prepare', PARITY],
                                    cwd=ROOT, text=True, encoding='utf-8').splitlines()
    require(names and len(names) == len(set(names)), 'Missing or duplicate tracked runtime source')
    records = {}
    for name in names:
        safe_name(name)
        require(runtime_source(name), 'Unexpected tracked runtime source path')
        source = unlinked(ROOT / name)
        records[name] = digest(source)
    return records


def preparer_api(root):
    text = physical(root / 'crates/horizon-prepare/src/launch_api.rs').read_text(encoding='utf-8')
    version = re.search(r'pub const VERSION: &str = "([0-9]+\.[0-9]+\.[0-9]+)";', text)
    require(version is not None, 'Preparer source does not identify its Launch API')
    return version[1]


def retain_helper_sources(records, current, payload):
    """Keep exact donor bytes separate from the current in-process preparer's source."""
    sources = {name: record for name, record in records.items()
               if runtime_source(name) or name in {'research-lock.json', 'SOURCE-REVISION.txt'}}
    if not any(runtime_source(name) for name in sources):
        return
    require('horizon-prepare.exe' in records, 'Retained preparer source has no inventoried helper binary')
    snapshot = payload / RETAINED_SOURCES
    for name, (source, checksum) in sources.items():
        copy_verified(source, snapshot / name, checksum)
    revision = None
    if 'SOURCE-REVISION.txt' in sources:
        revision = physical(snapshot / 'SOURCE-REVISION.txt').read_text(encoding='utf-8').strip()
        require(re.fullmatch(r'[0-9a-f]{40}', revision), 'Invalid retained donor payload source revision')
    old_api, new_api = preparer_api(snapshot), preparer_api(ROOT)
    provenance = {
        'schema_version': 1,
        'purpose': 'Exact source inputs retained from verified donor inventories; not current-build sources.',
        'donor_payload_source_revision': revision,
        'donor_revision_scope': 'The donor payload record; no unrecorded helper binary build revision is inferred.',
        'retained_preparer_rebuilt': False,
        'retained_preparer_launch_api_from_source': old_api,
        'current_preparer_launch_api_from_source': new_api,
        'original_files': {name: checksum for name, (_, checksum) in sorted(sources.items())},
        'unchanged_helper_binaries': {name: checksum for name, (_, checksum) in sorted(records.items())
                                     if retained_public_file(name) and name.endswith('.exe')},
        'unchanged_exporter_files': {name: checksum for name, (_, checksum) in sorted(records.items())
                                    if name.startswith('exporters/')},
        'current_runtime_sources': current,
    }
    physical(snapshot / 'SOURCE-PROVENANCE.json').write_text(
        json.dumps(provenance, indent=2, sort_keys=True) + '\n', encoding='utf-8')
    physical(snapshot / 'README.txt').write_text(
        'Retained native preparer and original exporter source inputs\n\n'
        'Every original path and SHA-256 is recorded in SOURCE-PROVENANCE.json.\n'
        'The unchanged horizon-prepare.exe is not rebuilt from the current source.\n'
        'Retained preparer source Launch API: ' + old_api + '\n'
        'Current preparer source Launch API: ' + new_api + '\n'
        'These are exact donor bytes, including its preparer crate, original Java\n'
        'exporter sources and research-lock.json. The donor payload revision is\n'
        'recorded only as donor provenance; it is not an invented helper build ID.\n'
        'The active crates/horizon-prepare and Java source paths outside this folder\n'
        'come from the current committed source and select the in-process preparer.\n'
        'The package SOURCE-REVISION.txt identifies that current build.\n'
        'The original exporter bundle must match both source keys before packaging.\n', encoding='utf-8')


def stage_runtime_files(public_root, gui, runtime_root, sdk, payload):
    """Validate both complete input inventories before copying the retained native payload."""
    for base, incoming in [(public_root, gui), (runtime_root, sdk)]:
        normalized = set()
        for name, checksum in incoming.items():
            safe_name(name)
            require(name.lower() not in normalized, 'Case-aliased public inventory entry')
            normalized.add(name.lower())
            source = unlinked(base / name)
            require(digest(source) == checksum, 'Public donor checksum mismatch: ' + name)
    # Resolve the original inventories before any writes. Neither a later input nor
    # current source substitution may hide a disagreement between retained inputs.
    records = {}
    normalized = {}
    for base, incoming in [(public_root, gui), (runtime_root, sdk)]:
        for name, checksum in incoming.items():
            require(name.split('/')[0].lower() != RETAINED_SOURCES,
                    'Public donor occupies the reserved retained-source namespace')
            previous = normalized.get(name.lower())
            require(previous is None or previous == name, 'Case-aliased public inventory entry across inputs')
            normalized[name.lower()] = name
            if name in records:
                if retained_public_file(name) or name in {'research-lock.json', 'SOURCE-REVISION.txt'}:
                    require(records[name][1] == checksum, 'Overlapping public inventories differ: ' + name)
            else:
                records[name] = (base / name, checksum)
    current = current_runtime_sources() if any(runtime_source(name) for name in records) else {}
    for name, (source, checksum) in records.items():
        if retained_public_file(name) and not runtime_source(name):
            copy_verified(source, payload / name, checksum)
    for name, checksum in current.items():
        copy_verified(ROOT / name, payload / name, checksum)
    retain_helper_sources(records, current, payload)


def verify_exporter_sources(payload, bundle):
    require(bundle['key'] == exporter_key(payload / RETAINED_SOURCES),
            'Original exporter bundle donor source key mismatch')
    require(bundle['key'] == exporter_key(payload), 'Original exporter bundle current source key mismatch')


def verify_public_authorization(archive, files, runtime_directory=None):
    runtime, _ = portable.app_local_runtime(archive, files, runtime_directory)
    portable.probe_payload(archive, files, runtime, verify_runtime=portable.microsoft_runtime)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--launcher', type=Path, required=True)
    parser.add_argument('--native-client', type=Path, required=True)
    parser.add_argument('--native-client-sha256', required=True)
    parser.add_argument('--native-source-revision', required=True)
    parser.add_argument('--vc-runtime-dir', type=Path,
                        help='Licensed x64 Microsoft CRT directory for isolated native capability verification')
    parser.add_argument('--public-launcher-root', type=Path, required=True)
    parser.add_argument('--runtime-root', type=Path, required=True)
    parser.add_argument('--runtime-manifest', type=Path, required=True)
    parser.add_argument('--exporters', type=Path, required=True)
    parser.add_argument('--source-revision', required=True)
    parser.add_argument('--release-tag', help='Official UGN-Launcher release tag; defaults to ugn-worlds-vVERSION')
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    version = physical(ROOT / 'packaging/ugn-worlds-version.txt').read_text(encoding='utf-8').strip()
    require(re.fullmatch(r'\d+\.\d+\.\d+(?:-preview\.\d+)?', version), 'Invalid shared UGN release version')
    release_tag = args.release_tag or 'ugn-worlds-v' + version
    dated_tag = 'ugn-worlds-preview-' + version.split('-preview.')[-1] + '-'
    require(release_tag == 'ugn-worlds-v' + version
            or (version.startswith('0.1.0-preview.') and release_tag.startswith(dated_tag)
                and re.fullmatch(r'\d{8}', release_tag[len(dated_tag):])), 'Release tag must match the UGN version')
    if release_tag != 'ugn-worlds-v' + version:
        datetime.strptime(release_tag[len(dated_tag):], '%Y%m%d')
    release_url = 'https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/' + release_tag
    download_root = 'https://github.com/Universal-Gaming/UGN-Launcher/releases/download/' + release_tag + '/'
    revision = args.source_revision
    require(len(revision) == 40 and all(c in '0123456789abcdef' for c in revision), 'Exact committed source revision required')
    require(subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip() == revision,
            'Package source must match HEAD')
    require(not subprocess.check_output(['git', 'status', '--porcelain', '--untracked-files=no'], cwd=ROOT),
            'Commit tested source before packaging')
    native = validate_native_client(args.native_client, args.native_client_sha256,
                                    args.native_source_revision, revision)
    output = args.out.resolve()
    require(not physical(output).exists(), 'Select a fresh output directory')
    payload = output / 'stage/payload'
    physical(payload).mkdir(parents=True)
    gui = inventory(args.public_launcher_root / 'SHA256SUMS.txt')
    sdk = inventory(args.runtime_manifest)
    stage_runtime_files(args.public_launcher_root, gui, args.runtime_root, sdk, payload)
    copy_verified(args.launcher, payload / 'horizon-launcher.exe', digest(args.launcher))
    for name in ['UGN-Rust-Launcher-Client.exe', 'horizon-client.exe']:
        copy_verified(native, payload / name, args.native_client_sha256)
    copy_verified(ROOT / 'research-lock.json', payload / 'research-lock.json', digest(ROOT / 'research-lock.json'))
    physical(payload / 'SOURCE-REVISION.txt').write_text(revision + '\n', encoding='utf-8')
    physical(payload / 'UGN-LAUNCHER-VERSION.txt').write_text(version + '\n', encoding='utf-8')
    for name in sorted(CURRENT_DOCS):
        copy_verified(ROOT / name, payload / name, digest(ROOT / name))
    require(os.name == 'nt', 'Verify the Microsoft runtime signature on Windows')
    vc = payload / 'prerequisites/VC_redist.x64.exe'
    vc_env = dict(os.environ, UGN_VC_PACKAGE_FILE=str(vc), UGN_LAUNCHER_FILE=str(args.launcher.resolve()),
                  UGN_NATIVE_CLIENT_FILE=str(native))
    signature = powershell_json(
        '$s=Get-AuthenticodeSignature -LiteralPath $env:UGN_VC_PACKAGE_FILE; '
        '@{status=$s.Status.ToString();subject=$s.SignerCertificate.Subject;'
        'version=(Get-Item -LiteralPath $env:UGN_VC_PACKAGE_FILE).VersionInfo.FileVersion;'
        'launcher_version=(Get-Item -LiteralPath $env:UGN_LAUNCHER_FILE).VersionInfo.ProductVersion;'
        'launcher_product=(Get-Item -LiteralPath $env:UGN_LAUNCHER_FILE).VersionInfo.ProductName;'
        'native_version=(Get-Item -LiteralPath $env:UGN_NATIVE_CLIENT_FILE).VersionInfo.ProductVersion;'
        'native_product=(Get-Item -LiteralPath $env:UGN_NATIVE_CLIENT_FILE).VersionInfo.ProductName} | ConvertTo-Json -Compress',
        vc_env)
    require(signature['status'] == 'Valid' and 'CN=Microsoft Corporation,' in signature['subject']
            and signature['version'] == '14.51.36247.0', 'Approved Microsoft runtime installer signature/version failed')
    require(signature['launcher_version'] == version, 'Compiled launcher version does not match the release version')
    require(signature['native_version'] == version, 'Compiled native client version does not match the release version')
    require(signature['launcher_product'] == signature['native_product'] == 'UGN Rust Launcher',
            'Compiled launcher/native product metadata does not match the current brand')
    bundle = json.loads(physical(args.exporters / 'manifest.json').read_text(encoding='utf-8'))
    verify_exporter_sources(payload, bundle)
    expected = {'manifest.json'}
    for name, checksum in bundle['classes'].items():
        part = PurePosixPath(name)
        require(part.as_posix() == name and '..' not in part.parts and not part.is_absolute()
                and name.endswith('.class') and (name.startswith('server/dev/horizonlab/parity/')
                                                 or name.startswith('client/dev/horizonlab/parity/')),
                'Only original Horizon exporter classes can be redistributed')
        copy_verified(args.exporters / name, payload / 'exporters' / name, checksum)
        expected.add(name)
    actual = {p.relative_to(physical(args.exporters)).as_posix() for p in physical(args.exporters).rglob('*') if p.is_file()}
    # Compiler logs may be present privately; they are never included.
    require(actual - expected <= {'server.log', 'client.log'}, 'Unexpected files in original exporter cache')
    copy_verified(args.exporters / 'manifest.json', payload / 'exporters/manifest.json', digest(args.exporters / 'manifest.json'))
    physical(payload / 'README.txt').write_text(
        'UGN Rust Launcher - Windows ' + version + '\nDeveloped by UGN Studios\n\n'
        'Open UGN Rust Launcher from the Start menu or desktop.\n'
        'Startup checks the official UGN release and shows Up to date or offers an update.\n'
        'Update launcher opens the full installer in your default browser; save your game\n'
        'and close the launcher before running setup. Existing worlds and sign-in are preserved.\n'
        'UGN handles game sign-in, ownership checks, required-file preparation and native\n'
        'game launching in this launcher. No separate Horizon launcher is included or opened.\n'
        'Microsoft authentication uses the normal browser/device-code flow. UGN public\n'
        'application registration is configured. Service approval and a real\n'
        'owning-account setup/Play session remain under verification. Every game session\n'
        'requires verified ownership. Optional UGN identity does not grant game access.\n'
        'Compatible files from your licensed installation can be detected and verified.\n'
        'Do not copy account files, tokens or proprietary game resources into this package.\n'
        'Public packages refuse account-free developer and local-preview gameplay.\n'
        'Unsigned development preview; not production-ready. Windows x64 only.\n'
        'Source: https://github.com/Universal-Gaming/UGN-Rust-Launcher/tree/' + revision + '\n'
        'Native client rebuilt from the same exact source revision.\n'
        'Not an official Minecraft product. Not affiliated with Mojang or Microsoft.\n'
        'See LICENSE, LICENSES and THIRD_PARTY_NOTICES.md for retained Horizon credits.\n', encoding='utf-8')
    files = {}
    for file in physical(payload).rglob('*'):
        if not file.is_file():
            continue
        name = file.relative_to(physical(payload)).as_posix()
        require(name.split('/')[0].lower() != 'compatibility-provider', 'Second launcher refused from new UGN payload')
        require(not any(part.lower() in {'.local', '.git', 'accounts.json', 'secrets.json', 'saves', 'worlds',
                                        'ugn-online-provider.json', 'ugn-online-provider.template.json'}
                        for part in PurePosixPath(name).parts), 'Private data refused from public installer')
        if file.suffix.lower() in {'.exe', '.dll'}:
            data = file.read_bytes()
            # Microsoft's signed x64 redistributable uses an x86 bootstrapper;
            # its exact publisher/version was checked above. UGN programs stay x64.
            machines = {0x14c, 0x8664} if name == 'prerequisites/VC_redist.x64.exe' else {0x8664}
            require(pe_machine(data) in machines, 'Unexpected binary architecture: ' + name)
            vendor_system = {'rpcrt4.dll', 'cabinet.dll', 'msi.dll', 'wininet.dll', 'wintrust.dll'} if name == 'prerequisites/VC_redist.x64.exe' else set()
            require(all(windows_allowed(dep) or dep.lower() in vendor_system | {'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll'}
                        for dep in pe_imports(data)), 'Unpackaged binary dependency: ' + name)
        files[name] = digest(file)
    manifest = output / 'stage/UGN-Public-Payload.json'
    physical(manifest).write_text(json.dumps({'version': 1, 'source_revision': revision, 'files': files}, indent=2) + '\n', encoding='utf-8')
    archive = output / 'public-payload.zip'
    with ZipFile(physical(archive), 'x', ZIP_DEFLATED, compresslevel=6) as zipped:
        zipped.write(physical(manifest), 'UGN-Public-Payload.json')
        for name in sorted(files):
            zipped.write(physical(payload / name), 'payload/' + name)
    with ZipFile(physical(archive)) as zipped:
        require(zipped.testzip() is None, 'Installer ZIP CRC failed')
        require(len(zipped.infolist()) == len(files) + 1, 'Unexpected ZIP file count')
        for name, checksum in files.items():
            require(hashlib.sha256(zipped.read('payload/' + name)).hexdigest() == checksum, 'Installer ZIP SHA failed')
        verify_public_authorization(zipped, files, args.vc_runtime_dir)
    setup = output / FILENAME
    with physical(setup).open('xb') as target:
        with physical(args.launcher).open('rb') as source:
            shutil.copyfileobj(source, target)
        offset = target.tell()
        with physical(archive).open('rb') as source:
            shutil.copyfileobj(source, target)
        target.write(struct.pack('<QQ', offset, physical(archive).stat().st_size))
        target.write(bytes.fromhex(digest(archive)))
        target.write(MAGIC)
    metadata = {'schema_version': 1, 'version': version, 'platform': 'windows-x64', 'filename': FILENAME,
                'download_url': download_root + FILENAME, 'release_url': release_url,
                'sha256': digest(setup), 'bytes': physical(setup).stat().st_size, 'source_revision': revision,
                'source_url': 'https://github.com/Universal-Gaming/UGN-Rust-Launcher/tree/' + revision,
                'source_download_url': download_root + 'UGN-Rust-Launcher-Source-' + revision[:10] + '.zip',
                'unsigned': True}
    physical(output / 'windows.json').write_text(json.dumps(metadata, indent=2) + '\n', encoding='utf-8')
    physical(output / 'SHA256SUMS.txt').write_text(metadata['sha256'] + '  ' + FILENAME + '\n', encoding='utf-8')
    print(json.dumps(metadata), flush=True)


if __name__ == '__main__':
    main()
