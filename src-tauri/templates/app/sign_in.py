"""Who may use the application: names, passwords and signed-in browsers.
Passwords are never stored, only what scrypt makes of them. The people are
kept in one file beside the data; signed-in browsers only in memory.
Managers look after the others. A forgotten password is replaced with a code
that a manager, or `--reset NAME` in the terminal, gives out once."""
import hashlib
import hmac
import json
import os
import re
import secrets
import time

HOURS, TRIES, WAIT, CODE_HOURS = 12, 5, 60, 24


def hashed(password, salt):
    return hashlib.scrypt(password.encode(), salt=bytes.fromhex(salt), n=16384, r=8, p=1, dklen=32).hex()


def same(text, kept):
    """Unknown names take as long as known ones and get the same answer."""
    kept = kept or {"salt": "00", "hash": "00" * 32}
    return hmac.compare_digest(hashed(str(text or ""), kept["salt"]), kept["hash"])


def secret(password):
    salt = secrets.token_hex(16)
    return {"salt": salt, "hash": hashed(str(password), salt)}


def short(password):
    return {"error": "A password has at least 8 characters."} if len(str(password or "")) < 8 else None


class Door:
    def __init__(self, file, open_):
        self.file = file
        self.people = json.loads(file.read_text("utf-8")) if file.exists() else {}
        # In a file from before there were roles, the first person is the manager.
        if self.people and not any(p.get("role") == "manager" for p in self.people.values()):
            next(iter(self.people.values()))["role"] = "manager"
        self.signed, self.failed = {}, {}
        # The first person is added on the page. From a network this needs the
        # code that only the terminal shows, so that no stranger can be first.
        self.code = "" if open_ or self.people else secrets.token_hex(6)
        if self.code:
            print(f"Code for the first person: {self.code}", flush=True)

    def first(self):
        return not self.people

    def needs_code(self):
        return bool(self.code) and not self.people

    def enter(self, name):
        key = secrets.token_hex(32)
        self.signed[key] = (name, time.time() + HOURS * 3600)
        return {"key": key, "name": name}

    def who(self, key):
        name, until = self.signed.get(key, ("", 0))
        if until > time.time():
            return name
        self.signed.pop(key, None)
        return ""

    def save(self, people):
        beside = self.file.with_name(self.file.name + ".new")
        beside.touch(mode=0o600)
        beside.write_text(json.dumps(people, indent=1), "utf-8")
        os.replace(beside, self.file)
        self.people = people

    def find(self, name):
        name = str(name or "").strip().lower()
        return next((p for p in self.people if p.lower() == name), None)

    def manager(self, name):
        return self.people.get(name, {}).get("role") == "manager"

    def leave(self, name):
        self.signed = {k: s for k, s in self.signed.items() if s[0] != name}

    def listed(self):
        return [{"name": n, "role": p.get("role", "member")} for n, p in self.people.items()]

    def add(self, name, password, role="member"):
        name = str(name or "").strip()
        if not 2 <= len(name) <= 40 or re.search(r"[\x00-\x1f\x7f]", name):
            return {"error": "A name has 2 to 40 letters."}
        if short(password):
            return short(password)
        if self.find(name):
            return {"error": "This name is taken."}
        self.save({**self.people, name: {"role": "manager" if role == "manager" else "member", **secret(password)}})
        return {"name": name}

    def reset(self, name):
        found = self.find(name)
        if not found:
            return {"error": "There is nobody with this name."}
        code = secrets.token_hex(8)
        self.save({**self.people, found: {**self.people[found], "reset": {**secret(code), "until": time.time() + CODE_HOURS * 3600}}})
        return {"name": found, "code": code}

    def change(self, name, role):
        """Only for managers; the server asks that before."""
        found = self.find(name)
        if not found:
            return {"error": "There is nobody with this name."}
        if role not in ("manager", "member", "removed"):
            return {"error": "There is no such role."}
        if self.manager(found) and role != "manager" and sum(self.manager(n) for n in self.people) == 1:
            return {"error": "One manager has to stay. Make somebody else a manager first."}
        if role == "removed":
            self.save({n: p for n, p in self.people.items() if n != found})
            self.leave(found)
        else:
            self.save({**self.people, found: {**self.people[found], "role": role}})
        return {"name": found}

    def tries(self, name):
        count, at = self.failed.get(name, (0, 0))
        return {"error": "Too many tries. Wait one minute."} if count >= TRIES and time.time() - at < WAIT else None

    def wrong(self, name, error):
        count = self.failed.get(name, (0, 0))[0]
        if len(self.failed) > 1000:
            self.failed.clear()
        self.failed[name] = (1 if count >= TRIES else count + 1, time.time())
        return {"error": error}

    def renew(self, name, password, code=None, old=None):
        """The new password, with the code that was given out or with the old one."""
        found, own = self.find(name), str(name or "").strip().lower()
        if self.tries(own):
            return self.tries(own)
        if short(password):
            return short(password)
        person = self.people.get(found, {})
        kept = person.get("reset")
        good = same(old, person if person else None) if old is not None else same(code, kept) and kept["until"] > time.time()
        if not found or not good:
            return self.wrong(own, "This name and code do not go together, or the code is too old." if old is None else "The old password is wrong.")
        self.save({**self.people, found: {"role": person.get("role", "member"), **secret(password)}})
        self.leave(found)
        self.failed.pop(own, None)
        return self.enter(found)

    def start(self, name, password, given):
        if self.people:
            return {"error": "There is a first person already. Sign in."}
        if self.code and given != self.code:
            return {"error": "The code from the terminal is needed."}
        made = self.add(name, password, "manager")
        return made if "error" in made else self.enter(made["name"])

    def sign_in(self, name, password):
        found, own = self.find(name), str(name or "").strip().lower()
        if self.tries(own):
            return self.tries(own)
        if not same(password, self.people.get(found)) or found is None:
            return self.wrong(own, "Name or password is wrong.")
        self.failed.pop(own, None)
        return self.enter(found)

    def out(self, key):
        self.signed.pop(key, None)
