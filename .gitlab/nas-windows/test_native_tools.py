import hashlib
from pathlib import Path
import tempfile
import unittest
from native_package import checked_tool


class NativeToolTests(unittest.TestCase):
    def test_only_reviewed_executable_bytes_can_be_selected(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/'tool.exe';path.write_bytes(b'fixture reviewed tool')
            expected=hashlib.sha256(path.read_bytes()).hexdigest()
            self.assertEqual(checked_tool(str(path),expected),str(path.resolve()))
            path.write_bytes(b'different executable')
            with self.assertRaisesRegex(ValueError,'reviewed toolchain'):checked_tool(str(path),expected)
            with self.assertRaisesRegex(ValueError,'reviewed toolchain'):checked_tool('relative.exe',expected)
