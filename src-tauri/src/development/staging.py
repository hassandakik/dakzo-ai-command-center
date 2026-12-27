"""Fixed WSL staging maintenance. Never follow a path supplied by a project."""
import os
import re
import shutil
import stat
import sys
import uuid

ROOT = "/home/dakzo/.local/share/dakzo/executions"
DIRECTORY = os.O_DIRECTORY | os.O_NOFOLLOW | os.O_RDONLY
OWNER = ".dakzo-owner"
MAX_STAGES = 4096


def valid(value):
    try:
        parsed = uuid.UUID(value)
        return parsed.version == 4 and str(parsed) == value
    except ValueError:
        return False


def bounded_inventory(fd):
    names = []
    with os.scandir(fd) as entries:
        for entry in entries:
            if len(names) == MAX_STAGES:
                raise RuntimeError("staging inventory oversized")
            names.append(entry.name)
    return names


def read_owner(directory, expected):
    def matches(actual):
        return (os.path.samestat(expected, actual) and stat.S_ISREG(actual.st_mode)
                and actual.st_nlink == 1 and actual.st_size == 109
                and actual.st_ctime_ns == expected.st_ctime_ns
                and actual.st_mtime_ns == expected.st_mtime_ns)

    owner = os.open(OWNER, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory)
    with os.fdopen(owner, "rb") as src:
        if not matches(os.fstat(src.fileno())):
            raise RuntimeError("staging owner changed")
        data = src.read(110)
        if (len(data) != 109 or not matches(os.fstat(src.fileno()))
                or not matches(os.stat(OWNER, dir_fd=directory, follow_symlinks=False))):
            raise RuntimeError("staging owner changed")
    return data


def remove_verified(fd, name, before, owner_info, owner_bytes, verify_root):
    # Keep the ownership record until all source and tools are removed. A
    # partial deletion must not turn a known stage into an unowned orphan.
    directory = os.open(name, DIRECTORY, dir_fd=fd)
    try:
        def revalidate():
            verify_root()
            if (not os.path.samestat(before, os.fstat(directory))
                    or not os.path.samestat(before, os.stat(name, dir_fd=fd, follow_symlinks=False))):
                raise RuntimeError("staging identity changed")
            if read_owner(directory, owner_info) != owner_bytes:
                raise RuntimeError("staging owner changed")

        revalidate()
        with os.scandir(directory) as entries:
            for entry in entries:
                if entry.name == OWNER:
                    continue
                # An open directory descriptor can survive a rename. Refuse
                # observed detachment or changed ownership before each child,
                # rather than discovering it only after destructive cleanup.
                revalidate()
                if entry.is_dir(follow_symlinks=False):
                    shutil.rmtree(entry.name, dir_fd=directory)
                else:
                    os.unlink(entry.name, dir_fd=directory)
        # Confirm the directory is empty except for its original owner record.
        with os.scandir(directory) as entries:
            if any(entry.name != OWNER for entry in entries):
                raise RuntimeError("staging contents remain")
        revalidate()
        os.fsync(directory)
        # Recheck at the final removal boundary, not merely at discovery.
        revalidate()
        os.unlink(OWNER, dir_fd=directory)
        os.fsync(directory)
        verify_root()
        if not os.path.samestat(before, os.stat(name, dir_fd=fd, follow_symlinks=False)):
            raise RuntimeError("staging identity changed")
        os.rmdir(name, dir_fd=fd)
        os.fsync(fd)
    finally:
        os.close(directory)


def operate(root, mode, install, ident="", run=""):
    if not valid(install) or mode not in ("create", "recover", "remove"):
        raise ValueError("invalid staging scope")
    if mode != "recover" and not re.fullmatch("[0-9a-f]{32}", ident):
        raise ValueError("invalid staging name")
    if mode == "create" and not valid(run):
        raise ValueError("invalid run")
    fd = os.open("/", DIRECTORY)
    opened = [fd]
    chain = []

    def verify_root():
        # An fd remains usable after any ancestor is renamed. Verify every
        # retained link from / before trusting absence or mutating a stage.
        for parent, part, child in chain:
            try:
                current = os.stat(part, dir_fd=parent, follow_symlinks=False)
            except FileNotFoundError as error:
                raise RuntimeError("staging root identity changed") from error
            if not os.path.samestat(current, os.fstat(child)):
                raise RuntimeError("staging root identity changed")

    try:
        for part in root.strip("/").split("/"):
            try:
                child = os.open(part, DIRECTORY, dir_fd=fd)
            except FileNotFoundError:
                if mode == "recover":
                    verify_root()
                    parent_before = os.fstat(fd)
                    try:
                        os.stat(part, dir_fd=fd, follow_symlinks=False)
                    except FileNotFoundError:
                        # Absence in a detached or concurrently changed parent
                        # is not evidence that the staging root is absent.
                        verify_root()
                        parent_after = os.fstat(fd)
                        if (parent_after.st_mtime_ns != parent_before.st_mtime_ns
                                or parent_after.st_ctime_ns != parent_before.st_ctime_ns):
                            raise RuntimeError("staging root identity changed")
                        return []
                    raise RuntimeError("staging root identity changed")
                if mode != "create":
                    raise
                verify_root()
                os.mkdir(part, 0o700, dir_fd=fd)
                child = os.open(part, DIRECTORY, dir_fd=fd)
            opened.append(child)
            chain.append((fd, part, child))
            fd = child
        verify_root()
        if mode == "create":
            os.mkdir(ident, 0o700, dir_fd=fd)
            before = os.stat(ident, dir_fd=fd, follow_symlinks=False)
            directory = os.open(ident, DIRECTORY, dir_fd=fd)
            try:
                def verify_created():
                    verify_root()
                    if (not os.path.samestat(before, os.fstat(directory))
                            or not os.path.samestat(before, os.stat(ident, dir_fd=fd, follow_symlinks=False))):
                        raise RuntimeError("staging identity changed")

                def verify_contents(expected, snapshot):
                    # New stages are empty until we write the owner record.
                    # Do not adopt unexpected source/tools or acknowledge a
                    # stage that acquired other entries during initialization.
                    with os.scandir(directory) as entries:
                        for entry in entries:
                            if entry.name != expected:
                                raise RuntimeError("staging contents changed")
                    verify_created()
                    current = os.fstat(directory)
                    if (current.st_mtime_ns != snapshot.st_mtime_ns
                            or current.st_ctime_ns != snapshot.st_ctime_ns):
                        raise RuntimeError("staging contents changed")

                # Do not write ownership into an already detached or populated
                # stage, or acknowledge creation after its identity changes.
                verify_created()
                verify_contents(None, os.fstat(directory))
                owner_bytes = f"v1 {install} {run} {ident}".encode()
                owner = os.open(OWNER, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                                0o400, dir_fd=directory)
                with os.fdopen(owner, "wb") as out:
                    out.write(owner_bytes)
                    out.flush()
                    os.fsync(out.fileno())
                    owner_info = os.fstat(out.fileno())
                os.fsync(directory)
                os.fsync(fd)
                verify_created()
                snapshot = os.fstat(directory)
                if read_owner(directory, owner_info) != owner_bytes:
                    raise RuntimeError("staging owner changed")
                verify_contents(OWNER, snapshot)
            finally:
                os.close(directory)
            return []
        if not shutil.rmtree.avoids_symlink_attacks:
            raise RuntimeError("unsafe removal unavailable")
        skipped = []
        skipped_entries = {}
        names = bounded_inventory(fd) if mode == "recover" else [ident]
        for name in names:
            verify_root()
            if not re.fullmatch("[0-9a-f]{32}", name):
                skipped.append("invalid-name")
                skipped_entries[name] = None
                continue
            # Only known non-directory or missing entries may be skipped.
            # Permission and IO failures mean ownership could not be checked.
            try:
                directory = os.open(name, DIRECTORY, dir_fd=fd)
            except FileNotFoundError:
                if mode == "remove":
                    raise
                skipped.append(name)
                continue
            except NotADirectoryError:
                if mode == "remove":
                    raise
                current = os.stat(name, dir_fd=fd, follow_symlinks=False)
                if stat.S_ISDIR(current.st_mode):
                    raise RuntimeError("staging inventory changed")
                skipped.append(name)
                skipped_entries[name] = (current, None, None)
                continue
            try:
                before = os.fstat(directory)
                try:
                    info = os.stat(OWNER, dir_fd=directory, follow_symlinks=False)
                except FileNotFoundError as error:
                    # A crash or failed final rmdir may leave a stage after its
                    # owner record was removed. Do not clear recovery on it.
                    raise RuntimeError("staging ownership unconfirmed") from error
                if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or info.st_size != 109:
                    raise ValueError("staging ownership unconfirmed")
                owner_bytes = read_owner(directory, info)
                try:
                    version, key, job, tag = owner_bytes.decode("ascii").split(" ")
                except ValueError as error:
                    raise ValueError("staging ownership unconfirmed") from error
                if version != "v1" or tag != name or not valid(key) or not valid(job):
                    raise ValueError("staging ownership unconfirmed")
                verify_root()
                if not os.path.samestat(before, os.stat(name, dir_fd=fd, follow_symlinks=False)):
                    raise RuntimeError("staging identity changed")
                if key != install:
                    if mode == "remove":
                        raise ValueError("staging owner mismatch")
                    skipped.append(name)
                    skipped_entries[name] = (before, info, owner_bytes)
                    continue
            finally:
                os.close(directory)
            remove_verified(fd, name, before, info, owner_bytes, verify_root)
            snapshot = os.fstat(fd) if mode == "remove" else None
            try:
                os.stat(name, dir_fd=fd, follow_symlinks=False)
            except FileNotFoundError:
                if mode == "remove":
                    # Absence is not a successful removal if the staging root
                    # changed while that absence was being verified.
                    verify_root()
                    current = os.fstat(fd)
                    if (current.st_mtime_ns != snapshot.st_mtime_ns
                            or current.st_ctime_ns != snapshot.st_ctime_ns):
                        raise RuntimeError("staging removal unconfirmed")
                    return []
                continue
            raise RuntimeError("staging removal unconfirmed")
        verify_root()
        if mode == "recover":
            # A successful cleanup is not proof that the initial inventory is
            # still complete. Recheck all remaining entries without deleting
            # anything that appeared or changed during recovery.
            snapshot = os.fstat(fd)
            for name in bounded_inventory(fd):
                if name not in skipped_entries:
                    raise RuntimeError("staging inventory changed")
                entry = skipped_entries[name]
                if entry is None:  # Previously observed invalid stage name.
                    continue
                before, owner_info, owner_bytes = entry
                current = os.stat(name, dir_fd=fd, follow_symlinks=False)
                if (not os.path.samestat(before, current)
                        or stat.S_IFMT(before.st_mode) != stat.S_IFMT(current.st_mode)):
                    raise RuntimeError("staging inventory changed")
                if owner_info is not None:
                    directory = os.open(name, DIRECTORY, dir_fd=fd)
                    try:
                        if not os.path.samestat(before, os.fstat(directory)):
                            raise RuntimeError("staging inventory changed")
                        if read_owner(directory, owner_info) != owner_bytes:
                            raise RuntimeError("staging owner changed")
                        if not os.path.samestat(before, os.stat(name, dir_fd=fd, follow_symlinks=False)):
                            raise RuntimeError("staging inventory changed")
                    finally:
                        os.close(directory)
            verify_root()
            current = os.fstat(fd)
            if (current.st_mtime_ns != snapshot.st_mtime_ns
                    or current.st_ctime_ns != snapshot.st_ctime_ns):
                raise RuntimeError("staging inventory changed")
        return skipped
    finally:
        for directory_fd in reversed(opened):
            os.close(directory_fd)


if __name__ == "__main__":
    for item in operate(ROOT, *sys.argv[1:]):
        print(item)
