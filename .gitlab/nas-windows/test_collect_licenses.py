import tempfile
import unittest
import zipfile
from pathlib import Path

from collect_licenses import collect


class LicenseCollectionTests(unittest.TestCase):
    def test_preserves_bytes_notices_and_deduplicates_without_collecting_configuration(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / "runtime.zip"
            with zipfile.ZipFile(archive, "w") as bundle:
                bundle.writestr("a/LICENSE", b"fixture license\r\n")
                bundle.writestr("b/LICENSE", b"fixture license\r\n")
                bundle.writestr("b/NOTICE.txt", b"fixture notice\n")
                bundle.writestr("auth.json", b"excluded fixture")
            inventory = collect(archive, root / "out")
            self.assertEqual(len(inventory), 3)
            self.assertEqual(inventory["a/LICENSE"], inventory["b/LICENSE"])
            self.assertEqual((root / "out" / inventory["a/LICENSE"]["file"]).read_bytes(), b"fixture license\r\n")
            self.assertEqual(len(list((root / "out/texts").iterdir())), 2)

    def test_rejects_archive_traversal_even_for_notice_names(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with zipfile.ZipFile(root / "bad.zip", "w") as bundle:
                bundle.writestr("../LICENSE", b"fixture")
            with self.assertRaises(ValueError):
                collect(root / "bad.zip", root / "out")


if __name__ == "__main__":
    unittest.main()
