import errno
import importlib.util
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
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
        with self.assertRaisesRegex(RuntimeError, "staging ownership unconfirmed"):
            self.call("recover")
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
        with self.assertRaisesRegex(ValueError, "staging ownership unconfirmed"):
            self.call("recover")
        self.assertTrue(owner.is_symlink() and (self.base / "saved").is_file())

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

    def test_failed_cleanup_preserves_owner_for_restart(self):
        owner = self.folder / module.OWNER
        (self.folder / "project").mkdir()
        (self.folder / "project" / "private.txt").write_text("fixture")
        real_remove = module.shutil.rmtree

        def fail_after_partial_removal(name, *, dir_fd):
            # Model a recursive remover that removes the owner first, then fails
            # while deleting the project. The new code must not give it that scope.
            if name == self.name:
                owner.unlink()
            raise PermissionError("injected removal failure")

        with patch.object(module.shutil, "rmtree", side_effect=fail_after_partial_removal) as remover:
            remover.avoids_symlink_attacks = real_remove.avoids_symlink_attacks
            with self.assertRaises(PermissionError):
                self.call("recover")
        self.assertTrue(owner.is_file())
        self.assertEqual(self.call("recover"), [])
        self.assertFalse(self.folder.exists())

    def test_unreadable_owner_refuses_recovery(self):
        owner = self.folder / module.OWNER
        real_open = module.os.open
        for error in (PermissionError(errno.EACCES, "injected denial"),
                      OSError(errno.EIO, "injected IO failure"),
                      FileNotFoundError(errno.ENOENT, "owner disappeared after stat")):
            def fail_owner(path, *args, **kwargs):
                if path == module.OWNER:
                    raise error
                return real_open(path, *args, **kwargs)

            with patch.object(module.os, "open", side_effect=fail_owner):
                with self.assertRaises(OSError):
                    self.call("recover")
            self.assertTrue(owner.is_file())
        self.assertEqual(self.call("recover"), [])

    def test_unreadable_directory_refuses_recovery(self):
        real_open = module.os.open

        def fail_stage(path, *args, **kwargs):
            if path == self.name:
                raise PermissionError(errno.EACCES, "injected denial")
            return real_open(path, *args, **kwargs)

        with patch.object(module.os, "open", side_effect=fail_stage):
            with self.assertRaises(PermissionError):
                self.call("recover")
        self.assertTrue((self.folder / module.OWNER).is_file())
        self.assertEqual(self.call("recover"), [])

    def test_changed_owner_bytes_before_cleanup_preserve_stage(self):
        owner = self.folder / module.OWNER
        project = self.folder / "project"
        project.mkdir()
        sentinel = project / "keep.txt"
        sentinel.write_text("fixture")
        old_identity = owner.stat()
        original = module.remove_verified
        foreign = str(uuid.uuid4())

        def replace_contents(*args, **kwargs):
            owner.chmod(0o600)
            owner.write_text(f"v1 {foreign} {self.run} {self.name}")
            self.assertTrue(os.path.samestat(old_identity, owner.stat()))
            return original(*args, **kwargs)

        with patch.object(module, "remove_verified", side_effect=replace_contents):
            with self.assertRaisesRegex(RuntimeError, "staging owner changed"):
                self.call("recover")
        self.assertEqual(sentinel.read_text(), "fixture")
        self.assertEqual(owner.read_text(), f"v1 {foreign} {self.run} {self.name}")

    def test_owner_hardlink_added_before_cleanup_preserves_stage(self):
        owner = self.folder / module.OWNER
        project = self.folder / "project"
        project.mkdir()
        sentinel = project / "keep.txt"
        sentinel.write_text("fixture")
        other_link = self.base / "owner-link"
        original = module.remove_verified

        def add_link(*args, **kwargs):
            os.link(owner, other_link)
            return original(*args, **kwargs)

        with patch.object(module, "remove_verified", side_effect=add_link):
            with self.assertRaisesRegex(RuntimeError, "staging owner changed"):
                self.call("recover")
        self.assertEqual(sentinel.read_text(), "fixture")
        self.assertTrue(owner.exists() and other_link.exists())

    def test_oversized_inventory_refuses_before_removal(self):
        # Count the actual fixture plus 4096 additional entries.
        for i in range(4096):
            (self.root / f"extra-{i}").touch()
        with patch.object(module.os, "listdir", side_effect=AssertionError("unbounded listing")):
            with self.assertRaisesRegex(RuntimeError, "staging inventory oversized"):
                self.call("recover")
        self.assertTrue((self.folder / module.OWNER).is_file())

    def test_create_refuses_detached_stage_before_owner_write(self):
        name = uuid.uuid4().hex
        stage = self.root / name
        moved = self.base / "detached-create"
        original = module.os.open

        def move_after_open(path, *args, **kwargs):
            fd = original(path, *args, **kwargs)
            if path == name:
                stage.rename(moved)
                stage.mkdir()
                (stage / "keep.txt").write_text("fixture")
            return fd

        with patch.object(module.os, "open", side_effect=move_after_open):
            with self.assertRaisesRegex(RuntimeError, "staging identity changed"):
                module.operate(str(self.root), "create", self.install, name, self.run)
        self.assertFalse((moved / module.OWNER).exists())
        self.assertEqual((stage / "keep.txt").read_text(), "fixture")

    def test_create_refuses_stage_replaced_during_sync(self):
        name = uuid.uuid4().hex
        stage = self.root / name
        moved = self.base / "detached-synced"
        original = module.os.fsync

        def move_after_sync(fd):
            original(fd)
            if stage.exists() and os.path.samestat(os.fstat(fd), stage.stat()):
                stage.rename(moved)
                stage.mkdir()
                (stage / "keep.txt").write_text("fixture")

        with patch.object(module.os, "fsync", side_effect=move_after_sync):
            with self.assertRaisesRegex(RuntimeError, "staging identity changed"):
                module.operate(str(self.root), "create", self.install, name, self.run)
        self.assertTrue((moved / module.OWNER).is_file())
        self.assertEqual((stage / "keep.txt").read_text(), "fixture")

    def test_create_refuses_replaced_owner_after_sync(self):
        name = uuid.uuid4().hex
        stage = self.root / name
        owner = stage / module.OWNER
        original = module.os.fsync

        def replace_after_sync(fd):
            original(fd)
            if owner.exists() and os.path.samestat(os.fstat(fd), owner.stat()):
                saved = self.base / "detached-owner"
                owner.rename(saved)
                owner.write_bytes(saved.read_bytes())

        with patch.object(module.os, "fsync", side_effect=replace_after_sync):
            with self.assertRaisesRegex(RuntimeError, "staging owner changed"):
                module.operate(str(self.root), "create", self.install, name, self.run)
        self.assertTrue(owner.exists() and (self.base / "detached-owner").exists())

    def test_stage_moved_after_open_preserves_detached_contents(self):
        (self.folder / "keep.txt").write_text("fixture")
        moved = self.base / "moved"
        original = module.os.open
        calls = 0

        def move_after_open(path, *args, **kwargs):
            nonlocal calls
            fd = original(path, *args, **kwargs)
            if path == self.name:
                calls += 1
                if calls == 2:
                    self.folder.rename(moved)
                    self.folder.mkdir()
            return fd

        with patch.object(module.os, "open", side_effect=move_after_open):
            with self.assertRaisesRegex(RuntimeError, "staging identity changed"):
                self.call("recover")
        self.assertEqual((moved / "keep.txt").read_text(), "fixture")
        self.assertTrue((moved / module.OWNER).is_file())
        self.assertTrue(self.folder.is_dir())

    def test_owner_changed_during_inventory_preserves_contents(self):
        owner = self.folder / module.OWNER
        (self.folder / "keep.txt").write_text("fixture")
        original = module.os.scandir
        folder_identity = self.folder.stat()
        foreign = str(uuid.uuid4())
        changed = False

        def change_on_scan(fd):
            nonlocal changed
            if isinstance(fd, int) and os.path.samestat(os.fstat(fd), folder_identity) and not changed:
                changed = True
                owner.chmod(0o600)
                owner.write_text(f"v1 {foreign} {self.run} {self.name}")
            return original(fd)

        with patch.object(module.os, "scandir", side_effect=change_on_scan):
            with self.assertRaisesRegex(RuntimeError, "staging owner changed"):
                self.call("recover")
        self.assertEqual((self.folder / "keep.txt").read_text(), "fixture")
        self.assertTrue(owner.is_file())

    def test_root_moved_during_inventory_refuses_cleanup(self):
        (self.folder / "keep.txt").write_text("fixture")
        moved = self.base / "moved"
        original = module.bounded_inventory

        def move_root(fd):
            names = original(fd)
            self.root.rename(moved)
            self.root.mkdir()
            return names

        with patch.object(module, "bounded_inventory", side_effect=move_root):
            with self.assertRaisesRegex(RuntimeError, "staging root identity changed"):
                self.call("recover")
        self.assertEqual((moved / self.name / "keep.txt").read_text(), "fixture")
        self.assertTrue((moved / self.name / module.OWNER).is_file())

    def test_detached_parent_cannot_prove_missing_root(self):
        parent = self.base / "parent"
        parent.mkdir()
        moved = self.base / "moved-parent"
        original = module.os.open
        changed = False

        def move_parent(path, *args, **kwargs):
            nonlocal changed
            fd = original(path, *args, **kwargs)
            if path == parent.name and not changed:
                changed = True
                parent.rename(moved)
                parent.mkdir()
                (parent / "runs").mkdir()
                (parent / "runs" / "sentinel").write_text("fixture")
            return fd

        with patch.object(module.os, "open", side_effect=move_parent):
            with self.assertRaisesRegex(RuntimeError, "staging root identity changed"):
                module.operate(str(parent / "runs"), "recover", self.install)
        self.assertEqual((parent / "runs" / "sentinel").read_text(), "fixture")

    def test_interrupted_final_rmdir_remains_blocked_on_recovery(self):
        # A failed final rmdir leaves a real stage without its ownership record.
        # The next startup must not treat that uncertainty as a harmless notice.
        with patch.object(module.os, "rmdir", side_effect=PermissionError("injected final removal failure")):
            with self.assertRaises(PermissionError):
                self.call("remove")
        self.assertTrue(self.folder.is_dir())
        self.assertFalse((self.folder / module.OWNER).exists())
        (self.folder / "keep.txt").write_text("fixture")
        for _ in range(2):
            with self.assertRaisesRegex(RuntimeError, "staging ownership unconfirmed"):
                self.call("recover")
            self.assertEqual((self.folder / "keep.txt").read_text(), "fixture")

    def test_malformed_foreign_binding_cannot_clear_recovery(self):
        owner = self.folder / module.OWNER
        owner.chmod(0o600)
        owner.write_text(f"v1 {uuid.uuid4()} {self.run} {uuid.uuid4().hex}")
        (self.folder / "keep.txt").write_text("fixture")
        with self.assertRaisesRegex(ValueError, "staging ownership unconfirmed"):
            self.call("recover")
        self.assertTrue(owner.is_file())
        self.assertEqual((self.folder / "keep.txt").read_text(), "fixture")

if __name__ == "__main__":
    unittest.main()
