"""Verify the complete executable, allowing only Tauri 2.12.4's documented MSI marker."""
from pathlib import Path
import hashlib
import sys


def verify(raw, packaged):
    original, actual = Path(raw).read_bytes(), Path(packaged).read_bytes()
    before, after = b'__TAURI_BUNDLE_TYPE_VAR_UNK', b'__TAURI_BUNDLE_TYPE_VAR_MSI'
    offset = original.find(before)
    if offset >= 0:
        expected = original[:offset] + after + original[offset + len(before):]
    elif after in original:
        expected = original
    else:
        raise ValueError('Official Tauri bundle marker absent')
    if actual != expected:
        raise ValueError('Executable differs beyond the official MSI marker')
    return hashlib.sha256(actual).hexdigest()


if __name__ == '__main__':
    print(verify(*sys.argv[1:3]))
