"""tools/package.py の検査。"""

import hashlib
import json
import tempfile
import unittest
import zipfile
from pathlib import Path

from package import package

MANIFEST = {
    "id": "dev.example.ext",
    "version": "0.1.0",
    "requires": [{"contract": "snowfairy.extension", "minimum": "1.0.0", "maximum": "1.0.0"}],
    "files": ["v2.json", "bin/ext"],
}


def source(root: Path, manifest: dict) -> Path:
    (root / "bin").mkdir(parents=True)
    (root / "bin" / "ext").write_bytes(b"binary")
    (root / "v2.json").write_text("{}", encoding="utf-8")
    (root / "extension.json").write_text(json.dumps(manifest), encoding="utf-8")
    return root


class PackageTests(unittest.TestCase):
    def test_package_holds_manifest_with_hashes_and_the_declared_files(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = source(Path(temporary) / "src", MANIFEST)
            output = Path(temporary) / "dist" / "ext.snowfairy"
            package(root, output)
            with zipfile.ZipFile(output) as archive:
                self.assertEqual(sorted(archive.namelist()), ["bin/ext", "manifest.json", "v2.json"])
                manifest = json.loads(archive.read("manifest.json"))
            hashes = {entry["path"]: entry["sha256"] for entry in manifest["files"]}
            self.assertEqual(hashes["bin/ext"], hashlib.sha256(b"binary").hexdigest())
            self.assertNotIn("signature", manifest)

    def test_path_outside_the_source_is_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = source(Path(temporary) / "src", {**MANIFEST, "files": ["../secret"]})
            with self.assertRaises(ValueError):
                package(root, Path(temporary) / "ext.snowfairy")

    def test_reserved_id_is_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = source(Path(temporary) / "src", {**MANIFEST, "id": "snowfairy.core"})
            with self.assertRaises(ValueError):
                package(root, Path(temporary) / "ext.snowfairy")


if __name__ == "__main__":
    unittest.main()
