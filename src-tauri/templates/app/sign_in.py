"""Who may use the application: names, passwords and signed-in browsers.
Passwords are never stored, only what scrypt makes of them. The people are
kept in one file beside the data; signed-in browsers only in memory."""
import hashlib
import hmac
import json
import os
import re
import secrets
import time

HOURS, TRIES, WAIT = 12, 5, 60


def hashed(password, salt):
    return hashlib.scrypt(password.encode(), salt=bytes.fromhex(salt), n=16384, r=8, p=1, dklen=32).hex()


class Door:
    def __init__(self, file, open_):
        self.file = file
        self.people = json.loads(file.read_text("utf-8")) if file.exists() else {}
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

    def add(self, name, password):
        name, password = str(name or "").strip(), str(password or "")
        if not 2 <= len(name) <= 40 or re.search(r"[\x00-\x1f\x7f]", name):
            return {"error": "A name has 2 to 40 letters."}
        if len(password) < 8:
            return {"error": "A password has at least 8 characters."}
        if any(p.lower() == name.lower() for p in self.people):
            return {"error": "This name is taken."}
        salt = secrets.token_hex(16)
        people = {**self.people, name: {"salt": salt, "hash": hashed(password, salt)}}
        beside = self.file.with_name(self.file.name + ".new")
        beside.touch(mode=0o600)
        beside.write_text(json.dumps(people, indent=1), "utf-8")
        os.replace(beside, self.file)
        self.people = people
        return {"name": name}

    def start(self, name, password, given):
        if self.people:
            return {"error": "There is a first person already. Sign in."}
        if self.code and given != self.code:
            return {"error": "The code from the terminal is needed."}
        made = self.add(name, password)
        return made if "error" in made else self.enter(made["name"])

    def sign_in(self, name, password):
        name = str(name or "").strip().lower()
        count, at = self.failed.get(name, (0, 0))
        if count >= TRIES and time.time() - at < WAIT:
            return {"error": "Too many tries. Wait one minute."}
        found = next((p for p in self.people if p.lower() == name), None)
        person = self.people.get(found, {"salt": "00", "hash": "00" * 32})
        # Unknown names take as long as known ones and get the same answer.
        same = hmac.compare_digest(hashed(str(password or ""), person["salt"]), person["hash"])
        if found is None or not same:
            if len(self.failed) > 1000:
                self.failed.clear()
            self.failed[name] = (1 if count >= TRIES else count + 1, time.time())
            return {"error": "Name or password is wrong."}
        self.failed.pop(name, None)
        return self.enter(found)

    def out(self, key):
        self.signed.pop(key, None)
