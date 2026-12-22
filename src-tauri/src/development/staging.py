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


def valid(value):
    try:
        parsed = uuid.UUID(value)
        return parsed.version == 4 and str(parsed) == value
    except ValueError:
        return False


def operate(root, mode, install, ident="", run=""):
    if not valid(install) or mode not in ("create", "recover", "remove"):
        raise ValueError("invalid staging scope")
    if mode != "recover" and not re.fullmatch("[0-9a-f]{32}", ident):
        raise ValueError("invalid staging name")
    if mode == "create" and not valid(run):
        raise ValueError("invalid run")
    fd = os.open("/", DIRECTORY)
    try:
        for part in root.strip("/").split("/"):
            try:
                child = os.open(part, DIRECTORY, dir_fd=fd)
            except FileNotFoundError:
                if mode == "recover":
                    return []
                if mode != "create":
                    raise
                os.mkdir(part, 0o700, dir_fd=fd)
                child = os.open(part, DIRECTORY, dir_fd=fd)
            os.close(fd)
            fd = child
        if mode == "create":
            os.mkdir(ident, 0o700, dir_fd=fd)
            directory = os.open(ident, DIRECTORY, dir_fd=fd)
            try:
                owner = os.open(OWNER, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                                0o400, dir_fd=directory)
                with os.fdopen(owner, "wb") as out:
                    out.write(f"v1 {install} {run} {ident}".encode())
                    out.flush()
                    os.fsync(out.fileno())
                os.fsync(directory)
                os.fsync(fd)
            finally:
                os.close(directory)
            return []
        if not shutil.rmtree.avoids_symlink_attacks:
            raise RuntimeError("unsafe removal unavailable")
        skipped = []
        names = os.listdir(fd) if mode == "recover" else [ident]
        if len(names) > 4096:
            raise RuntimeError("staging inventory oversized")
        for name in names:
            if not re.fullmatch("[0-9a-f]{32}", name):
                skipped.append("invalid-name")
                continue
            try:
                directory = os.open(name, DIRECTORY, dir_fd=fd)
                try:
                    before = os.fstat(directory)
                    info = os.stat(OWNER, dir_fd=directory, follow_symlinks=False)
                    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or info.st_size != 109:
                        raise ValueError()
                    owner = os.open(OWNER, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory)
                    with os.fdopen(owner, "rb") as src:
                        if not os.path.samestat(info, os.fstat(src.fileno())):
                            raise ValueError()
                        version, key, job, tag = src.read(110).decode("ascii").split(" ")
                    if (version, key, tag) != ("v1", install, name) or not valid(job):
                        raise ValueError()
                finally:
                    os.close(directory)
            except (OSError, ValueError):
                if mode == "remove":
                    raise
                skipped.append(name)
                continue
            if not os.path.samestat(before, os.stat(name, dir_fd=fd, follow_symlinks=False)):
                raise RuntimeError("staging identity changed")
            shutil.rmtree(name, dir_fd=fd)
            try:
                os.stat(name, dir_fd=fd, follow_symlinks=False)
            except FileNotFoundError:
                continue
            raise RuntimeError("staging removal unconfirmed")
        return skipped
    finally:
        os.close(fd)


if __name__ == "__main__":
    for item in operate(ROOT, *sys.argv[1:]):
        print(item)
