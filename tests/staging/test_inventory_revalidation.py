"""Controlled staging recovery inventory races; never use the real root."""
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import uuid

spec = importlib.util.spec_from_file_location("staging", Path(__file__).resolve().parents[2] / "src-tauri/src/development/staging.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class InventoryRevalidation(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.root = self.base / "runs"
        self.install = str(uuid.uuid4())
        self.run = str(uuid.uuid4())
        self.name = uuid.uuid4().hex
        self.create(self.name)

    def create(self, name, install=None):
        module.operate(str(self.root), "create", install or self.install, name, self.run)

    def recover(self):
        return module.operate(str(self.root), "recover", self.install)

    def test_new_stage_after_inventory_blocks_recovery(self):
        name = uuid.uuid4().hex
        original = module.bounded_inventory
        changed = False

        def add_stage(fd):
            nonlocal changed
            names = original(fd)
            if not changed:
                changed = True
                self.create(name)
            return names

        with patch.object(module, "bounded_inventory", side_effect=add_stage):
            with self.assertRaisesRegex(RuntimeError, "staging inventory changed"):
                self.recover()
        self.assertTrue((self.root / name / module.OWNER).is_file())

    def test_removed_stage_reappears_after_absence_check(self):
        name = uuid.uuid4().hex
        self.create(name)
        original = module.remove_verified
        calls = 0

        def reappear_on_second_removal(*args, **kwargs):
            nonlocal calls
            original(*args, **kwargs)
            calls += 1
            if calls == 1:
                self.removed = args[1]
            else:
                self.create(self.removed)

        with patch.object(module, "remove_verified", side_effect=reappear_on_second_removal):
            with self.assertRaisesRegex(RuntimeError, "staging inventory changed"):
                self.recover()
        self.assertTrue((self.root / self.removed / module.OWNER).is_file())

    def test_foreign_stage_preserved_on_stable_inventory(self):
        name = uuid.uuid4().hex
        self.create(name, str(uuid.uuid4()))
        self.assertEqual(self.recover(), [name])
        self.assertTrue((self.root / name / module.OWNER).is_file())
        self.assertFalse((self.root / self.name).exists())

    def test_foreign_owner_changes_after_skip(self):
        name = uuid.uuid4().hex
        self.create(name, str(uuid.uuid4()))
        owner = self.root / name / module.OWNER
        original = module.read_owner
        changed = False

        def replace_after_read(fd, expected):
            nonlocal changed
            result = original(fd, expected)
            if not changed and result.decode().endswith(name):
                changed = True
                owner.chmod(0o600)
                owner.write_text(f"v1 {self.install} {self.run} {name}")
            return result

        with patch.object(module, "read_owner", side_effect=replace_after_read):
            with self.assertRaisesRegex(RuntimeError, "staging owner changed"):
                self.recover()
        self.assertTrue(owner.is_file())

    def test_nondirectory_replaced_before_final_inventory(self):
        name = uuid.uuid4().hex
        path = self.root / name
        path.touch()
        original = module.os.open
        changed = False

        def replace_after_open_failure(p, *args, **kwargs):
            nonlocal changed
            try:
                return original(p, *args, **kwargs)
            except NotADirectoryError:
                if p == name and not changed:
                    changed = True
                    path.unlink()
                    self.create(name)
                raise

        with patch.object(module.os, "open", side_effect=replace_after_open_failure):
            with self.assertRaisesRegex(RuntimeError, "staging inventory changed"):
                self.recover()
        self.assertTrue((path / module.OWNER).is_file())


if __name__ == "__main__":
    unittest.main()
