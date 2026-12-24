import unittest

from app.actions import ACTIONS
from app.answers import act, shown
from app.replies import done, refuse


class App(unittest.TestCase):
    def test_the_page_is_told_every_action(self):
        self.assertEqual([a["title"] for a in shown()["actions"]], list(ACTIONS))

    def test_an_unknown_action_is_refused(self):
        with self.assertRaises(KeyError):
            act("no such action")

    def test_a_refused_action_changes_nothing(self):
        def run(entered, data):
            data["n"] = 2
            return done(data["n"]) if entered["a"] else refuse("no")

        data = {"n": 1}
        ACTIONS["probe"] = {"fields": ["a"], "run": run}
        try:
            self.assertEqual((act("probe", {"a": " "}, data)["ok"], data["n"]), (False, 1))
            self.assertEqual((act("probe", {"a": "x"}, data)["ok"], data["n"]), (True, 2))
            ACTIONS["probe"] = {"fields": ["a:number"], "run": lambda entered, data: done(entered["a"] + 1)}
            self.assertEqual([act("probe", {"a": "2.5"})["ok"], act("probe", {"a": "x"})["ok"], act("probe", {})["ok"]], [True, False, False])
        finally:
            del ACTIONS["probe"]
