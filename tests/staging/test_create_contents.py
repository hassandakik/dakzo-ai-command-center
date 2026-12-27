"""Synthetic creation checks; never use the real staging root."""
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import uuid

spec = importlib.util.spec_from_file_location("staging", Path(__file__).resolve().parents[2] / "src-tauri/src/development/staging.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class CreateContents(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "runs"
        self.root.mkdir()
        self.install = str(uuid.uuid4())
        self.run = str(uuid.uuid4())
        self.name = uuid.uuid4().hex
        self.stage = self.root / self.name

    def create(self):
        return module.operate(str(self.root), "create", self.install, self.name, self.run)

    def test_new_stage_contains_only_original_owner(self):
        self.assertEqual(self.create(), [])
        self.assertEqual([p.name for p in self.stage.iterdir()], [module.OWNER])
        self.assertEqual((self.stage / module.OWNER).read_text(), f"v1 {self.install} {self.run} {self.name}")

    def test_preexisting_contents_are_not_claimed(self):
        original = module.os.open

        def populate_after_open(path, *args, **kwargs):
            fd = original(path, *args, **kwargs)
            if path == self.name:
                (self.stage / "keep.txt").write_text("fixture")
            return fd

        with patch.object(module.os, "open", side_effect=populate_after_open):
            with self.assertRaisesRegex(RuntimeError, "staging contents changed"):
                self.create()
        self.assertFalse((self.stage / module.OWNER).exists())
        self.assertEqual((self.stage / "keep.txt").read_text(), "fixture")

    def test_unexpected_contents_during_owner_sync_are_not_accepted(self):
        original = module.os.fsync
        changed = False

        def populate_after_sync(fd):
            nonlocal changed
            original(fd)
            owner = self.stage / module.OWNER
            if not changed and owner.exists() and module.os.path.samestat(module.os.fstat(fd), owner.stat()):
                changed = True
                (self.stage / "keep.txt").write_text("fixture")

        with patch.object(module.os, "fsync", side_effect=populate_after_sync):
            with self.assertRaisesRegex(RuntimeError, "staging contents changed"):
                self.create()
        self.assertTrue(changed)
        self.assertEqual((self.stage / "keep.txt").read_text(), "fixture")

    def test_contents_added_during_final_owner_read_are_not_accepted(self):
        original = module.read_owner

        def populate_after_read(fd, expected):
            data = original(fd, expected)
            (self.stage / "keep.txt").write_text("fixture")
            return data

        with patch.object(module, "read_owner", side_effect=populate_after_read):
            with self.assertRaisesRegex(RuntimeError, "staging contents changed"):
                self.create()
        self.assertEqual((self.stage / "keep.txt").read_text(), "fixture")


if __name__ == "__main__":
    unittest.main()
