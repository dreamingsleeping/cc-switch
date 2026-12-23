import tempfile
from pathlib import Path
import unittest
from verify_executable_payload import verify


class ExecutablePayloadTests(unittest.TestCase):
    def test_only_official_metadata_change_is_accepted(self):
        with tempfile.TemporaryDirectory() as directory:
            raw, packed = Path(directory)/'raw', Path(directory)/'packed'
            raw.write_bytes(b'MZ-code-__TAURI_BUNDLE_TYPE_VAR_UNK-body')
            packed.write_bytes(b'MZ-code-__TAURI_BUNDLE_TYPE_VAR_MSI-body')
            self.assertEqual(len(verify(raw,packed)),64)
            raw.write_bytes(packed.read_bytes());verify(raw,packed)
            packed.write_bytes(packed.read_bytes()+b'changed')
            with self.assertRaisesRegex(ValueError,'differs'):verify(raw,packed)
            raw.write_bytes(b'no marker')
            with self.assertRaisesRegex(ValueError,'marker absent'):verify(raw,packed)
