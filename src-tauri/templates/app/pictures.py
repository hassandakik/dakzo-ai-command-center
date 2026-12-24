"""Pictures arrive as text inside the request and are kept as files of their
own. Only real PNG, JPEG, GIF and WebP pictures are taken."""
import base64
import hashlib
import re

KINDS = {"png": "image/png", "jpg": "image/jpeg", "gif": "image/gif", "webp": "image/webp"}
NAME = re.compile(r"/pictures/([0-9a-f]{32}\.(png|jpg|gif|webp))")
SENT = re.compile(r"data:[\w/+.-]*;base64,([A-Za-z0-9+/=]+)")


def kind(b):
    starts = [(b"\x89PNG", "png"), (b"\xff\xd8\xff", "jpg"), (b"GIF8", "gif")]
    return "webp" if b[:4] == b"RIFF" and b[8:12] == b"WEBP" else next((k for s, k in starts if b.startswith(s)), "")


def taken(entered, fields):
    """Turns what the page sent into the name an action gets; the bytes are
    kept only once the action has accepted them."""
    after, found = dict(entered or {}), {}
    for key, _, what in (f.partition(":") for f in fields):
        m = what == "picture" and SENT.fullmatch(str(after.get(key) or ""))
        if not m:
            continue
        try:
            data = base64.b64decode(m[1])
        except ValueError:
            data = b""
        end = kind(data)
        if not end or len(data) > 2_000_000:
            after[key] = "no picture"
            continue
        name = f"{hashlib.sha256(data).hexdigest()[:32]}.{end}"
        found[name], after[key] = data, f"/pictures/{name}"

    def keep(folder):
        for name, data in found.items():
            folder.mkdir(parents=True, exist_ok=True)
            (folder / name).write_bytes(data)

    return after, keep


def kept(folder, path):
    """The bytes and the type of one kept picture, or nothing."""
    m = NAME.fullmatch(path)
    file = folder / m[1] if m else None
    return (file.read_bytes(), KINDS[m[2]]) if file and file.is_file() else None
