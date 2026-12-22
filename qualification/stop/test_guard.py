import sys
from pathlib import Path
import unittest
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
from guard import Guard, ROLES, LEASE_NS, EMPTY, UNCONFIRMED


class TestGuard(unittest.TestCase):
    def setUp(self):
        self.now = 10**10
        self.data = dict.fromkeys(ROLES, self.now)
        self.data['stop'] = 0
        self.g = Guard('supervisor')

    def read(self, role):
        return self.data[role]

    def clock(self):
        return self.now

    def test_one_admission(self):
        self.assertFalse(Guard('watchdog').admit_once(self, self.clock))
        self.assertTrue(self.g.admit_once(self, self.clock))
        self.assertFalse(self.g.admit_once(self, self.clock))

    def test_each_failure_is_sticky(self):
        for role in ROLES:
            for invalid in [0, None, True, self.now + 1, self.now - 1, self.now - LEASE_NS]:
                g = Guard('watchdog')
                self.assertTrue(g.healthy(self, self.clock))
                self.data[role] = invalid
                self.assertFalse(g.healthy(self, self.clock))
                self.data[role] = self.now
                self.assertFalse(g.healthy(self, self.clock))

    def test_missing(self):
        del self.data['controller']
        self.assertFalse(self.g.admit_once(self, self.clock))

    def test_resume_cannot_hide_gap(self):
        self.assertTrue(self.g.healthy(self, self.clock))
        self.now += LEASE_NS
        self.data.update(dict.fromkeys(ROLES, self.now))
        self.assertFalse(self.g.healthy(self, self.clock))

    def test_stop_during_start(self):
        self.data['stop'] = 1
        self.assertFalse(self.g.admit_once(self, self.clock))
        self.data['stop'] = 0
        self.assertFalse(self.g.admit_once(self, self.clock))

    def test_query_failure(self):
        job = Mock()
        job.tree_empty.side_effect = OSError()
        self.assertEqual(self.g.stop(job), UNCONFIRMED)
        job.kill.assert_called_once()
        self.assertFalse(self.g.admit_once(self, self.clock))

    def test_kill_failure(self):
        job = Mock()
        job.kill.side_effect = OSError()
        self.assertEqual(self.g.stop(job), UNCONFIRMED)
        job.tree_empty.assert_not_called()

    def test_timeout(self):
        job = Mock()
        job.tree_empty.return_value = False
        def advance(_):
            self.now += 250_000_000
        self.assertEqual(self.g.stop(job, self.clock, advance), UNCONFIRMED)
        self.assertEqual(job.tree_empty.call_count, 3)

    def test_confirmed(self):
        job = Mock()
        job.tree_empty.side_effect = [False, True]
        self.assertEqual(self.g.stop(job), EMPTY)
        self.assertFalse(self.g.healthy(self, self.clock))


    def exercise(self, role, fault, on_launch=None):
        from guard import supervise
        job = Mock()
        job.poll.return_value = None
        job.tree_empty.return_value = True
        log = []
        def launch():
            log.append('launch')
            if on_launch:
                on_launch()
            return job
        def tick(_):
            self.now += 10_000_000
            for r in ROLES:
                if r != fault:
                    self.data[r] = self.now
            if fault == 'stop':
                self.data['stop'] = 1
        job.kill.side_effect = lambda: log.append('kill')
        supervise(role, self, lambda: None, launch, lambda: log.append('release'),
                  lambda: log.append('empty'), lambda j: log.append('closed'),
                  self.now + 3_000_000_000, self.clock, tick)
        return log

    def test_watchdog_independent_path(self):
        start = self.now
        self.assertEqual(self.exercise('watchdog','supervisor'),
                         ['launch','kill','empty','closed'])
        self.assertEqual(self.now - start, LEASE_NS)

    def test_supervisor_independent_path(self):
        start = self.now
        self.assertEqual(self.exercise('supervisor','watchdog'),
                         ['launch','release','kill','empty','closed'])
        self.assertEqual(self.now - start, LEASE_NS)

    def test_stop_before_release(self):
        self.assertEqual(self.exercise('supervisor','stop',lambda: self.data.update(stop=1)),
                         ['launch','kill','empty','closed'])

    def test_stop_after_release(self):
        self.assertEqual(self.exercise('supervisor','stop'),
                         ['launch','release','kill','empty','closed'])

    def test_no_launch_while_stopped(self):
        self.data['stop'] = 1
        for role in ('supervisor','watchdog'):
            self.assertEqual(self.exercise(role,'stop'), [])


if __name__ == '__main__':
    unittest.main()
