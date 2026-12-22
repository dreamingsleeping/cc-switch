"""Verify actual extracted installer license texts, never just repository links."""
import hashlib
import json
import re
import sys
from pathlib import Path


def verify(source, installed):
    source, installed = Path(source), Path(installed)
    for name in ("LICENSE", "LICENSE-MITNC-1.0", "LICENSING.md"):
        if (source / name).read_bytes() != (installed / name).read_bytes():
            raise ValueError(f"Installer license differs from source: {name}")
    result = {"main_license_files": 3, "dependencies": {}}
    for group in ("frontend", "rust", "sdk"):
        directory = installed / "licenses" / group
        inventory = json.loads((directory / "inventory.json").read_text(encoding="utf-8"))
        if not inventory:
            raise ValueError(f"Empty {group} license inventory")
        for record in inventory.values():
            digest = record["sha256"]
            if not re.fullmatch(r"[a-f0-9]{64}", digest) or record["file"] != f"texts/{digest}.txt":
                raise ValueError("Invalid license inventory reference")
            if hashlib.sha256((directory / record["file"]).read_bytes()).hexdigest() != digest:
                raise ValueError(f"Modified {group} license text")
        result["dependencies"][group] = len(inventory)
    runtime_source = source / "src-tauri/distribution-licenses/runtimes"
    for item in runtime_source.iterdir():
        if item.is_file() and item.read_bytes() != (installed / "licenses/runtimes" / item.name).read_bytes():
            raise ValueError(f"Runtime notice differs from source: {item.name}")
    result["runtime_notices_match_source"] = True
    return result


if __name__ == "__main__":
    print(json.dumps(verify(*sys.argv[1:]), sort_keys=True))
