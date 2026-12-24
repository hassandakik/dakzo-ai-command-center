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
