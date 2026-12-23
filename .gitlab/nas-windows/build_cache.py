"""Reuse only a hash-verified executable and notices for identical build inputs."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def digest(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def input_key(source, checkout, compiler, manifest_path=None):
    source, checkout = Path(source), Path(checkout)
    tracked = subprocess.check_output(['git', 'ls-files', '-z'], cwd=checkout).decode().split('\0')
    paths = {name for name in tracked if name and not name.startswith('.gitlab/') and name != '.gitlab-ci.yml'}
    paths.update('.gitlab/nas-windows/' + name for name in ['compile.sh', 'build_cache.py', 'phases.sh', 'collect_licenses.py', 'package_io.py', 'sidecar-input.json'])
    paths.update(str(p.relative_to(source)).replace('\\', '/') for p in (source / 'dist').rglob('*') if p.is_file())
    rows = []
    for name in sorted(paths):
        path = source / name
        if not path.resolve().is_relative_to(source.resolve()):
            raise ValueError('Build input escapes source tree')
        rows.append([name, digest(path)])
    record = {'format': 1, 'compiler': compiler, 'files': rows}
    if manifest_path:
        Path(manifest_path).write_text(json.dumps(record, sort_keys=True))
    return hashlib.sha256(json.dumps(record, sort_keys=True).encode()).hexdigest()


def restore(cache, key, destination):
    cache, destination = Path(cache) / key, Path(destination)
    index = cache / 'manifest.json'
    if not index.is_file():
        return False
    record = json.loads(index.read_text())
    if record.get('input_hash') != key or not {'cc-switch.exe', 'licenses-rust/inventory.json'}.issubset(record.get('files', {})):
        raise ValueError('Invalid compile cache manifest')
    for name, expected in record['files'].items():
        relative = Path(name)
        if relative.is_absolute() or '..' in relative.parts or not (cache / relative).resolve().is_relative_to(cache.resolve()):
            raise ValueError('Invalid compile cache path')
        if digest(cache / relative) != expected:
            raise ValueError('Compile cache checksum mismatch')
    for name in record['files']:
        target = destination / name
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(cache / name, target)
    return True


def save(cache, key, exe, licenses, source_sha):
    cache = Path(cache)
    cache.mkdir(parents=True, exist_ok=True)
    temporary = Path(tempfile.mkdtemp(prefix=key + '.', dir=cache))
    shutil.copyfile(exe, temporary / 'cc-switch.exe')
    shutil.copytree(licenses, temporary / 'licenses-rust')
    files = {str(p.relative_to(temporary)).replace('\\', '/'): digest(p) for p in temporary.rglob('*') if p.is_file()}
    (temporary / 'manifest.json').write_text(json.dumps({'input_hash': key, 'source_sha': source_sha, 'files': files}, sort_keys=True))
    # Writes are serialized by the existing compile resource_group; retain suspicious old input.
    if (cache / key).exists():
        (cache / key).rename(cache / (key + '.previous-' + os.environ['CI_JOB_ID']))
    temporary.rename(cache / key)


if __name__ == '__main__':
    command, *args = sys.argv[1:]
    if command == 'key':
        compiler = subprocess.check_output(['rustc', '+1.95', '-vV']).decode()
        compiler += subprocess.check_output(['cargo', '+1.95', 'xwin', '--version']).decode()
        compiler += json.dumps({k: v for k, v in os.environ.items() if k.startswith(('CARGO_PROFILE_', 'CARGO_TARGET_', 'XWIN_')) or k in ['RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS', 'RUSTC_WRAPPER', 'CI_JOB_IMAGE']}, sort_keys=True)
        print(input_key(args[0], os.environ['CI_PROJECT_DIR'], compiler, Path(os.environ['CI_PROJECT_DIR']) / 'nas-build/build-input-files.json'))
    elif command == 'restore':
        hit = restore(*args)
        print('NAS_COMPILE_CACHE ' + ('hit' if hit else 'miss'))
        sys.exit(0 if hit else 3)
    elif command == 'save':
        save(*args)
    else:
        raise SystemExit('Unknown cache operation')
