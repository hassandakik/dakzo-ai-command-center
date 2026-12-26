"""Controlled missing-root races, using temporary directories only."""
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import uuid

spec = importlib.util.spec_from_file_location("staging", Path(__file__).resolve().parents[2] / "src-tauri/src/development/staging.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class MissingRoot(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.parent = self.base / "parent"
        self.parent.mkdir()
        self.root = self.parent / "runs"
        self.install = str(uuid.uuid4())

    def recover(self):
        return module.operate(str(self.root), "recover", self.install)

    def test_stable_absent_root(self):
        self.assertEqual(self.recover(), [])
        self.assertFalse(self.root.exists())

    def test_parent_replaced_during_absence_confirmation(self):
        original = module.os.stat

        def replace_parent(path, *args, **kwargs):
            try:
                return original(path, *args, **kwargs)
            except FileNotFoundError:
                if path == self.root.name and kwargs.get("dir_fd") is not None:
                    self.parent.rename(self.base / "detached")
                    self.parent.mkdir()
                    self.root.mkdir()
                    (self.root / "keep.txt").write_text("fixture")
                raise

        with patch.object(module.os, "stat", side_effect=replace_parent):
            with self.assertRaisesRegex(RuntimeError, "staging root identity changed"):
                self.recover()
        self.assertEqual((self.root / "keep.txt").read_text(), "fixture")

    def test_root_appears_during_absence_confirmation(self):
        original = module.os.stat

        def create_root(path, *args, **kwargs):
            try:
                return original(path, *args, **kwargs)
            except FileNotFoundError:
                if path == self.root.name and kwargs.get("dir_fd") is not None:
                    self.root.mkdir()
                    (self.root / "keep.txt").write_text("fixture")
                raise

        with patch.object(module.os, "stat", side_effect=create_root):
            with self.assertRaisesRegex(RuntimeError, "staging root identity changed"):
                self.recover()
        self.assertEqual((self.root / "keep.txt").read_text(), "fixture")


if __name__ == "__main__":
    unittest.main()
