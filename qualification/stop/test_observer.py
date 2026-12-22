import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from matrix import established, snapshot


class ObserverTests(unittest.TestCase):
    def test_extra_members_are_retained(self):
        live = snapshot(6, 6, [1, 2, 3, 4, 5, 6])
        self.assertTrue(established(live, {1, 2}, 1, 3, 4, 5))
        self.assertEqual(live - {1, 2}, {3, 4, 5, 6})

    def test_substitution(self):
        self.assertFalse(established({1, 2, 3, 9}, {1}, 1, 2, 3, 4))

    def test_distinct_roles(self):
        for bad in (0, 1, 2, 3, 4):
            self.assertFalse(established({1, 2, 3, 4, 5}, {1, 2}, 1, 3, 4, bad))

    def test_initial_members_remain(self):
        self.assertFalse(established({1, 3, 4, 5}, {1, 2}, 1, 3, 4, 5))

    def test_inconsistent_counts(self):
        for args in [(1, 2, [1, 2]), (2, 1, [1, 2]), (2, 2, [1, 1]),
                     (1, 1, [0]), (9, 9, list(range(1, 10)))]:
            self.assertIsNone(snapshot(*args))
        self.assertEqual(snapshot(0, 0, []), set())


if __name__ == '__main__':
    unittest.main()
