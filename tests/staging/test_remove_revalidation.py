"""Synthetic single-stage removal checks; never use the real root."""
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import uuid

spec = importlib.util.spec_from_file_location("staging", Path(__file__).resolve().parents[2] / "src-tauri/src/development/staging.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class RemoveRevalidation(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "runs"
        self.install = str(uuid.uuid4())
        self.run = str(uuid.uuid4())
        self.name = uuid.uuid4().hex
        self.stage = self.root / self.name
        module.operate(str(self.root), "create", self.install, self.name, self.run)

    def remove(self):
        return module.operate(str(self.root), "remove", self.install, self.name, self.run)

    def test_stable_absence_is_success(self):
        self.assertEqual(self.remove(), [])
        self.assertFalse(self.stage.exists())

    def test_recreated_stage_after_absence_observation_is_not_removed_or_accepted(self):
        original = module.os.stat
        changed = False

        def reappear(path, *args, **kwargs):
            nonlocal changed
            try:
                return original(path, *args, **kwargs)
            except FileNotFoundError:
                if path == self.name and kwargs.get("dir_fd") is not None and not changed:
                    changed = True
                    self.stage.mkdir()
                    (self.stage / "keep.txt").write_text("fixture")
                raise

        with patch.object(module.os, "stat", side_effect=reappear):
            with self.assertRaisesRegex(RuntimeError, "staging removal unconfirmed"):
                self.remove()
        self.assertTrue(changed)
        self.assertEqual((self.stage / "keep.txt").read_text(), "fixture")

    def test_transient_root_mutation_during_absence_observation_is_not_accepted(self):
        original = module.os.stat
        changed = False

        def change_root(path, *args, **kwargs):
            nonlocal changed
            try:
                return original(path, *args, **kwargs)
            except FileNotFoundError:
                if path == self.name and kwargs.get("dir_fd") is not None and not changed:
                    changed = True
                    before = original(self.root)
                    self.stage.mkdir()
                    self.stage.rmdir()
                    # Set an unambiguously different mtime even on a coarse clock.
                    module.os.utime(self.root, ns=(before.st_atime_ns, before.st_mtime_ns - 1000000000))
                raise

        with patch.object(module.os, "stat", side_effect=change_root):
            with self.assertRaisesRegex(RuntimeError, "staging removal unconfirmed"):
                self.remove()
        self.assertTrue(changed)
        self.assertFalse(self.stage.exists())


if __name__ == "__main__":
    unittest.main()
