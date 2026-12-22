"""Preserve dependency license/NOTICE files byte-for-byte with a hash inventory."""
import hashlib
import json
import os
import sys
import zipfile
from pathlib import Path, PurePosixPath


def is_notice(name):
    return name.lower().startswith(("license", "licence", "notice", "copying", "copyright")) and Path(name).suffix.lower() not in (".js", ".ts", ".tsx", ".map", ".py", ".rs", ".so", ".dll", ".exe")


def collect(source, destination):
    source, destination = Path(source), Path(destination)
    destination.mkdir(parents=True, exist_ok=True)
    files = {}

    def save(name, data):
        relative = PurePosixPath(name)
        if relative.is_absolute() or ".." in relative.parts or "\\" in name:
            raise ValueError("Invalid dependency notice path")
        digest = hashlib.sha256(data).hexdigest()
        filename = "texts/" + digest + ".txt"
        target = destination / filename
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        files[name] = {"file": filename, "sha256": digest}

    if source.is_file():
        with zipfile.ZipFile(source) as archive:
            for item in archive.infolist():
                if not item.is_dir() and is_notice(PurePosixPath(item.filename).name):
                    save(item.filename, archive.read(item))
    else:
        if not source.is_dir():
            raise ValueError("Dependency source unavailable")
        for directory, children, filenames in os.walk(source, followlinks=False):
            children[:] = [name for name in children if name != ".git"]
            for name in filenames:
                item = Path(directory) / name
                if is_notice(name) and not item.is_symlink():
                    save(item.relative_to(source).as_posix(), item.read_bytes())
    if not files:
        raise ValueError("Dependency license/NOTICE inventory is empty")
    (destination / "inventory.json").write_text(json.dumps(files, sort_keys=True, indent=2) + "\n", encoding="utf-8")
    print(f"Preserved {len(files)} dependency license/NOTICE files")
    return files


if __name__ == "__main__":
    collect(*sys.argv[1:])
