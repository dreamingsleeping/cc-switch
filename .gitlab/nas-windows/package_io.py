#!/usr/bin/env python3
"""Private GitLab package transport and reviewed sidecar staging."""
import base64
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.parse
import urllib.request
from pathlib import Path
from xml.sax.saxutils import escape

ROOT = Path(os.environ["CI_PROJECT_DIR"])
BASE = f"{os.environ['CI_API_V4_URL']}/projects/{os.environ['CI_PROJECT_ID']}/packages/generic"
RUN = f"pipeline-{os.environ['CI_PIPELINE_ID']}"
VERSION = json.loads((ROOT / "package.json").read_text())["version"]
MSI = f"CC-Switch_{VERSION}_x64_en-US.msi"


def digest(path):
    with Path(path).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def url(package, version, name):
    return f"{BASE}/{package}/{version}/{urllib.parse.quote(name, safe='')}"


def download(package, version, name, destination):
    request = urllib.request.Request(url(package, version, name), headers={"JOB-TOKEN": os.environ["CI_JOB_TOKEN"]})
    with urllib.request.urlopen(request, timeout=300) as response, Path(destination).open("wb") as output:
        shutil.copyfileobj(response, output, 1024 * 1024)


def upload(path):
    path = Path(path)
    with path.open("rb") as source:
        request = urllib.request.Request(url("ccswitch-nas-candidate", RUN, path.name), data=source, method="PUT", headers={"JOB-TOKEN": os.environ["CI_JOB_TOKEN"], "Content-Length": str(path.stat().st_size), "Content-Type": "application/octet-stream"})
        with urllib.request.urlopen(request, timeout=300) as response:
            if response.status != 201:
                raise RuntimeError(f"Package upload returned {response.status}")
    print(path.name, digest(path))


def stage(source):
    source = Path(source)
    workflow = (source / ".github/workflows/release-runqu.yml").read_text(encoding="utf-8")
    version = re.search(r"gh release download runqu-build-inputs-([0-9.]+-r[0-9]+)\s", workflow)
    expected = re.search(r"-ArchiveSha256 ([a-fA-F0-9]{64})", workflow)
    if not version or not expected or not version.group(1).startswith(VERSION + "-r"):
        raise RuntimeError("Reviewed sidecar version/hash missing from the release workflow")
    archive = source / "src-tauri/qoder-sidecar.zip"
    checksum = expected.group(1).lower()
    cache = Path("/work/cache/sidecars")
    cache.mkdir(parents=True, exist_ok=True)
    cached = cache / (checksum + ".zip")
    if not cached.is_file() or digest(cached) != checksum:
        temporary = cache / (checksum + f".{os.getpid()}.tmp")
        try:
            download("runqu-build-inputs", version.group(1), "qoder-sidecar.zip", temporary)
            if digest(temporary) != checksum:
                raise RuntimeError("Reviewed sidecar SHA-256 mismatch")
            temporary.replace(cached)
        finally:
            temporary.unlink(missing_ok=True)
    shutil.copyfile(cached, archive)
    if digest(archive) != checksum:
        raise RuntimeError("Reviewed sidecar SHA-256 mismatch")
    print("SHA-verified local sidecar cache", checksum)
    script = (source / "scripts/stage-qoder-sidecar.ps1").read_text(encoding="utf-8")
    template = re.search(r"\$wxsTemplate = @'\n(.*?)\n'@", script, re.S)
    if not template:
        raise RuntimeError("Original WiX fragment template missing")
    win_source = "Z:" + str(archive).replace("/", "\\")
    (source / "src-tauri/wix/qoder-sidecar.generated.wxs").write_text(template.group(1).replace("__SOURCE__", escape(win_source)), encoding="utf-8")
    print("Reviewed sidecar SHA256", digest(archive))


def spool(paths):
    directory = Path("/work/cache/candidates") / RUN
    directory.mkdir(parents=True, exist_ok=True)
    files = {}
    for filename in paths:
        item = Path(filename)
        destination = directory / item.name
        temporary = destination.with_suffix(destination.suffix + ".tmp")
        shutil.copyfile(item, temporary)
        temporary.replace(destination)
        files[item.name] = digest(destination)
    (ROOT / "nas-package-manifest.json").write_text(json.dumps({"source_sha": os.environ["CI_COMMIT_SHA"], "pipeline_id": os.environ["CI_PIPELINE_ID"], "files": files}, indent=2) + "\n")
    print("Local candidate spool verified", files)


def verify():
    result = ROOT / "nas-candidate"
    result.mkdir(exist_ok=True)
    files = [MSI, "cc-switch.exe"]
    pub = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text())["plugins"]["updater"]["pubkey"]
    pub_path = result / "updater.pub"
    pub_path.write_bytes(base64.b64decode(pub))
    hashes = {}
    for name in files:
        item = result / name
        signature = result / (name + ".sig")
        download("ccswitch-nas-candidate", RUN, name, item)
        download("ccswitch-nas-candidate", RUN, signature.name, signature)
        decoded = result / (name + ".minisig")
        decoded.write_bytes(base64.b64decode(signature.read_bytes()))
        subprocess.run(["minisign", "-Vm", str(item), "-x", str(decoded), "-p", str(pub_path)], check=True)
        hashes[name] = digest(item)
        hashes[signature.name] = digest(signature)
    report = {"source_sha": os.environ["CI_COMMIT_SHA"], "version": VERSION, "pipeline": os.environ["CI_PIPELINE_URL"], "package_version": RUN, "files": hashes, "status": "signed-candidate", "native_windows_ice_validation_required_before_release": True}
    path = ROOT / "nas-candidate-report.json"
    path.write_text(json.dumps(report, indent=2) + "\n")
    upload(path)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    command = sys.argv[1]
    if command == "stage":
        stage(sys.argv[2])
    elif command == "upload":
        for filename in sys.argv[2:]:
            upload(filename)
    elif command == "spool":
        spool(sys.argv[2:])
    elif command == "verify":
        verify()
    else:
        raise SystemExit("Unexpected package operation")
