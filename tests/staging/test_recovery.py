import importlib.util
import os
from pathlib import Path
import tempfile
import unittest
import uuid

spec = importlib.util.spec_from_file_location("staging", Path(__file__).resolve().parents[2] / "src-tauri/src/development/staging.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class Recovery(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.root = self.base / "runs"
        self.install = str(uuid.uuid4())
        self.run = str(uuid.uuid4())
        self.name = uuid.uuid4().hex
        self.call("create")
        self.folder = self.root / self.name

    def call(self, mode):
        return module.operate(str(self.root), mode, self.install, self.name, self.run)

    def test_owned_and_other(self):
        other = uuid.uuid4().hex
        module.operate(str(self.root), "create", str(uuid.uuid4()), other, self.run)
        self.assertEqual(self.call("recover"), [other])
        self.assertFalse(self.folder.exists())
        self.assertTrue((self.root / other).exists())

    def test_link_and_missing(self):
        link = self.root / uuid.uuid4().hex
        link.symlink_to(self.base)
        (self.folder / module.OWNER).unlink()
        self.assertEqual(len(self.call("recover")), 2)
        self.assertTrue(link.is_symlink() and self.folder.exists())

    def test_redirected_root(self):
        self.root.rename(self.base / "real")
        self.root.symlink_to(self.base / "real")
        with self.assertRaises(OSError):
            self.call("recover")
        self.assertTrue(self.folder.exists())

    def test_redirected_owner(self):
        owner = self.folder / module.OWNER
        owner.rename(self.base / "saved")
        owner.symlink_to(self.base / "saved")
        self.assertEqual(self.call("recover"), [self.name])

    def test_nested_link(self):
        sentinel = self.base / "sentinel"
        sentinel.write_text("safe")
        (self.folder / "link").symlink_to(sentinel)
        self.call("remove")
        self.assertFalse(self.folder.exists())
        self.assertEqual(sentinel.read_text(), "safe")

    def test_damaged_owner(self):
        owner = self.folder / module.OWNER
        owner.unlink()
        owner.write_text("bad")
        with self.assertRaises(ValueError):
            self.call("remove")
        self.assertTrue(owner.exists())

if __name__ == "__main__":
    unittest.main()
