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
    import time
    started = time.monotonic()
    request = urllib.request.Request(url(package, version, name), headers={"JOB-TOKEN": os.environ["CI_JOB_TOKEN"]})
    with urllib.request.urlopen(request, timeout=300) as response, Path(destination).open("wb") as output:
        shutil.copyfileobj(response, output, 1024 * 1024)
    print(f"NAS_TRANSFER downloaded name={name} bytes={Path(destination).stat().st_size} seconds={time.monotonic()-started:.3f}")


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
    pin = json.loads((source / ".gitlab/nas-windows/sidecar-input.json").read_text(encoding="utf-8"))
    version, checksum = pin["version"], pin["sha256"]
    if pin.get("application_version", VERSION) != VERSION or not isinstance(version, str) or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+-r[0-9]+", version) or not isinstance(checksum, str) or not re.fullmatch(r"[a-f0-9]{64}", checksum):
        raise RuntimeError("Reviewed NAS sidecar version/hash missing")
    archive = source / "src-tauri/qoder-sidecar.zip"
    cache = Path("/work/cache/sidecars")
    cache.mkdir(parents=True, exist_ok=True)
    cached = cache / (checksum + ".zip")
    if not cached.is_file() or digest(cached) != checksum:
        print("NAS_SIDECAR_CACHE miss")
        temporary = cache / (checksum + f".{os.getpid()}.tmp")
        try:
            download("runqu-build-inputs", version, "qoder-sidecar.zip", temporary)
            if digest(temporary) != checksum:
                raise RuntimeError("Reviewed sidecar SHA-256 mismatch")
            temporary.replace(cached)
        finally:
            temporary.unlink(missing_ok=True)
    else:
        print("NAS_SIDECAR_CACHE hit")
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
    download("ccswitch-nas-candidate", RUN, "nas-candidate-report.json", result / "report.json")
    published = json.loads((result / "report.json").read_text())
    if published.get("source_sha") != os.environ["CI_COMMIT_SHA"] or published.get("version") != VERSION:
        raise ValueError("Published package source/version mismatch")
    if MSI not in published["files"]:
        raise ValueError("Signed installer is missing")
    files = [name for name in [MSI, "cc-switch.exe"] if name in published["files"]]
    pub = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text())["plugins"]["updater"]["pubkey"]
    pub_path = result / "updater.pub"
    pub_path.write_bytes(base64.b64decode(pub))
    for name in files:
        item = result / name
        signature = result / (name + ".sig")
        download("ccswitch-nas-candidate", RUN, name, item)
        download("ccswitch-nas-candidate", RUN, signature.name, signature)
        if digest(item) != published["files"][name] or digest(signature) != published["files"][signature.name]:
            raise ValueError("Published artifact checksum mismatch")
        decoded = result / (name + ".minisig")
        decoded.write_bytes(base64.b64decode(signature.read_bytes()))
        subprocess.run(["minisign", "-Vm", str(item), "-x", str(decoded), "-p", str(pub_path)], check=True)
    report = published
    path = ROOT / "nas-candidate-report.json"
    path.write_text(json.dumps(report, indent=2) + "\n")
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
