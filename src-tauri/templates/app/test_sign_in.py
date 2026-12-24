import pathlib
import tempfile
import unittest

from app.sign_in import Door


class SignIn(unittest.TestCase):
    def test_only_people_with_the_right_password_come_in(self):
        with tempfile.TemporaryDirectory() as folder:
            file = pathlib.Path(folder) / "people.json"
            d = Door(file, True)
            self.assertTrue(d.first() and d.start("Ada", "short", None).get("error") and d.sign_in("Ada", "long enough").get("error"))
            key = d.start("Ada", "long enough", None)["key"]
            self.assertEqual((d.who(key), d.who("other"), d.first()), ("Ada", "", False))
            self.assertTrue(d.start("Eve", "long enough", None).get("error") and d.add("ada", "long enough").get("error"))
            self.assertNotIn("long enough", file.read_text("utf-8"))
            # After a new start the people are known, the signed-in browsers are not.
            again = Door(file, False)
            self.assertEqual((again.needs_code(), again.who(key)), (False, ""))
            self.assertEqual(again.who(again.sign_in("ADA ", "long enough")["key"]), "Ada")
            for _ in range(5):
                self.assertIn("wrong", again.sign_in("Ada", "wrong")["error"])
            self.assertIn("Too many", again.sign_in("Ada", "long enough")["error"])
            d.out(key)
            self.assertEqual(d.who(key), "")

    def test_managers_look_after_the_others_and_one_always_stays(self):
        with tempfile.TemporaryDirectory() as folder:
            file = pathlib.Path(folder) / "people.json"
            d = Door(file, True)
            ada = d.start("Ada", "long enough", None)["key"]
            d.add("Ben", "long enough")
            d.add("Eve", "long enough", "manager")
            self.assertEqual([p["role"] for p in d.listed()], ["manager", "member", "manager"])
            ben = d.sign_in("ben", "long enough")["key"]
            self.assertTrue(not d.manager("Ben") and d.change("Ben", "king").get("error") and d.change("Zoe", "member").get("error"))
            d.change("Eve", "member")
            for role in ("member", "removed"):
                self.assertIn("has to stay", d.change("Ada", role)["error"])
            # A code works once and ends every sign-in made with the old password.
            code = d.reset("ben")["code"]
            self.assertNotIn(code, file.read_text("utf-8"))
            for name, given, password in (("Ben", "guess", "another one"), ("Eve", code, "another one"), ("Ben", code, "short")):
                self.assertIn("error", d.renew(name, password, code=given))
            again = d.renew("Ben", "another one", code=code)["key"]
            self.assertEqual((d.who(ben), d.who(again)), ("", "Ben"))
            self.assertTrue("error" in d.renew("Ben", "a third one", code=code) and "error" in d.sign_in("Ben", "long enough"))
            self.assertTrue("error" in d.renew("Ben", "a third one", old="wrong one") and "key" in d.renew("Ben", "a third one", old="another one"))
            # Whoever is removed is out at once.
            last = d.sign_in("Ben", "a third one")["key"]
            d.change("Ben", "removed")
            self.assertEqual((d.who(last), d.who(ada), len(d.listed())), ("", "Ada", 2))
            self.assertIn("error", d.sign_in("Ben", "a third one"))
