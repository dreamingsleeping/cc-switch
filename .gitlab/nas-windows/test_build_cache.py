import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('build_cache', Path(__file__).with_name('build_cache.py'))
cache = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cache)


class BuildCacheTests(unittest.TestCase):
    def test_restore_checks_every_payload_and_notice_before_copy(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            exe = root / 'app.exe'; exe.write_bytes(b'MZ-synthetic-executable')
            licenses = root / 'notices'; licenses.mkdir()
            (licenses / 'inventory.json').write_text('{}')
            (licenses / 'LICENSE').write_text('fixture license')
            cache.save(root / 'cache', 'input', exe, licenses, 'source')
            self.assertTrue(cache.restore(root / 'cache', 'input', root / 'output'))
            self.assertEqual((root / 'output/cc-switch.exe').read_bytes(), exe.read_bytes())
            self.assertFalse(cache.restore(root / 'cache', 'other-input', root / 'miss'))
            (root / 'cache/input/licenses-rust/LICENSE').write_text('changed')
            with self.assertRaisesRegex(ValueError, 'checksum'):
                cache.restore(root / 'cache', 'input', root / 'rejected')
            self.assertFalse((root / 'rejected').exists())

    def test_manifest_rejects_parent_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory); entry = root / 'key'; entry.mkdir()
            (entry / 'manifest.json').write_text(json.dumps({'input_hash':'key','files':{'../outside':'x','cc-switch.exe':'x','licenses-rust/inventory.json':'x'}}))
            with self.assertRaisesRegex(ValueError, 'path'):
                cache.restore(root, 'key', root / 'out')

    def test_key_changes_with_source_renderer_compiler_and_compile_script(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in ['src/main.rs', 'dist/index.js', *['.gitlab/nas-windows/' + name for name in ['compile.sh','build_cache.py','phases.sh','collect_licenses.py','package_io.py','sidecar-input.json']]]:
                file = root / name; file.parent.mkdir(parents=True, exist_ok=True); file.write_text(name)
            subprocess.run(['git','init','--initial-branch=main','--quiet'],cwd=root,check=True)
            subprocess.run(['git','add','.'],cwd=root,check=True)
            original = cache.input_key(root, root, 'compiler-1')
            self.assertNotEqual(original, cache.input_key(root, root, 'compiler-2'))
            for name in ['src/main.rs','dist/index.js','.gitlab/nas-windows/compile.sh','.gitlab/nas-windows/collect_licenses.py']:
                file = root / name; before = file.read_text(); file.write_text('changed')
                self.assertNotEqual(original,cache.input_key(root,root,'compiler-1'))
                file.write_text(before)


if __name__ == '__main__':
    unittest.main()
