"""Isolated Windows fault fixture. No production authority, external targets or unlock."""
import ctypes as C
import mmap
import os
from pathlib import Path
import subprocess
import sys
import time
import uuid

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / 'f00')]
from guard import supervise, ROLES
from windows_job import WindowsJobProcess, Accounting, ProcessIds, checked

SLOTS = ROLES + ('stop', 'arm', 'work', 'leaf', 'fault', 'ack', 'expired', 'failure', 'watch_pid', 'super_pid', 'proceed')
LIMIT_MS = 2000
CLOCK = time.monotonic_ns


class Fixture:
    # Local, disposable coordination only. The runtime must use protected IPC.
    def __init__(self, token, mode):
        self.token = uuid.UUID(token).hex
        self.mode = mode
        self.mem = mmap.mmap(-1, 4096, tagname='Local\\DAKZOTrial' + self.token)

    def read(self, key):
        return C.c_int64.from_buffer(self.mem, 8*SLOTS.index(key)).value

    def set(self, key, value):
        C.c_int64.from_buffer(self.mem, 8*SLOTS.index(key)).value = value

    def argv(self, role):
        return [sys.executable, '-I', '-S', '-B', str(HERE / 'matrix.py'),
                role, self.token, self.mode]

    def spawn(self, role):
        env = {k: v for k, v in os.environ.items()
               if k.upper() in {'SYSTEMROOT','WINDIR','TEMP','TMP','SYSTEMDRIVE'}}
        return WindowsJobProcess(self.argv(role), env=env, cwd=str(HERE))

    def pulse(self, role):
        if self.read('fault') and self.mode.endswith('-' + role):
            if self.mode.startswith('kill-'):
                self.set('ack', CLOCK())
                os._exit(77)
            # Suspend only the disposable process executing this branch.
            suspend = C.WinDLL('ntdll').NtSuspendProcess
            suspend.argtypes = [C.c_void_p]
            suspend.restype = C.c_long
            self.set('ack', CLOCK())
            suspend(C.c_void_p(-1))
            self.set('failure', 1)
            raise RuntimeError('unexpected return from self-suspension')
        self.set(role, CLOCK())


def dispose(p):
    try:
        p.close(timeout=2)
    finally:
        p.stdout.close()
        p.stderr.close()


def role_main(ch, role):
    deadline = CLOCK() + 20_000_000_000
    if role in ('desktop','controller'):
        while CLOCK() < deadline:
            ch.pulse(role)
            time.sleep(.015)
        return
    if role == 'leaf':
        ch.set('leaf', os.getpid())
        while CLOCK() < deadline:
            sum(i*i for i in range(25000))
            time.sleep(.001)
        return
    if role == 'worker':
        # This fixed payload cannot choose any executable or access a real project.
        while not ch.read('arm') and CLOCK() < deadline:
            time.sleep(.005)
        if not ch.read('arm') or ch.read('stop'):
            return
        child = subprocess.Popen(ch.argv('leaf'), close_fds=True,
                                 creationflags=subprocess.CREATE_NO_WINDOW)
        ch.set('work', os.getpid())
        while CLOCK() < deadline and child.poll() is None:
            time.sleep(.01)
        return
    if role == 'watchdog':
        ch.set('watch_pid', os.getpid())
        while not ch.read('proceed'):
            if ch.read('stop') or CLOCK() >= deadline:
                return
            ch.pulse(role)
            time.sleep(.01)
    else:
        ch.set('super_pid', os.getpid())
    child_role = 'supervisor' if role == 'watchdog' else 'worker'
    supervise(role, ch, lambda: ch.pulse(role), lambda: ch.spawn(child_role),
              lambda: ch.set('arm', 1), lambda: ch.set('expired', CLOCK()),
              dispose, deadline)


def established(live, initial, watch, supervisor, worker, leaf):
    payload = {supervisor, worker, leaf}
    return bool(live and watch in initial and initial <= live and
                len(payload) == 3 and min(payload) > 0 and
                payload <= live - initial)


def snapshot(active, assigned, listed):
    if active != assigned or active != len(listed) or active > 8:
        return None
    result = set(listed)
    return result if 0 not in result and len(result) == active else None


def members(owner, report=False):
    a, ids = Accounting(), ProcessIds()
    for cls, value in ((1, a), (3, ids)):
        checked(owner.k.QueryInformationJobObject(owner.job, cls, C.byref(value),
                                                   C.sizeof(value), None), 'observer')
    if report:
        print('JOB active', a.ActiveProcesses, 'assigned', ids.assigned,
              'listed', ids.count, 'total', a.TotalProcesses, flush=True)
    return snapshot(a.ActiveProcesses, ids.assigned, list(ids.ids[:ids.count]))


def trial(mode):
    ch = Fixture(uuid.uuid4().hex, mode)
    jobs = []
    try:
        deadline = CLOCK() + 12_000_000_000
        for role in ('desktop','controller','watchdog'):
            p = ch.spawn(role)
            jobs.append(p)
            while not ch.read(role):
                if p.poll() is not None or CLOCK() >= deadline:
                    raise RuntimeError('startup ' + role)
                time.sleep(.01)
        # Capture only the watchdog and any launch helpers before allowing
        # supervisor creation. Nothing admitted later may survive a freeze.
        initial = members(p)
        watch = ch.read('watch_pid')
        if not initial or not {p.pid, watch} <= initial:
            raise RuntimeError('watchdog identity absent')
        time.sleep(.05)
        if members(p) != initial:
            raise RuntimeError('unstable watchdog baseline')
        ch.set('proceed', 1)
        while True:
            live = members(p)
            if established(live, initial, watch, ch.read('super_pid'),
                           ch.read('work'), ch.read('leaf')):
                break
            if p.poll() is not None or CLOCK() >= deadline:
                raise RuntimeError('worker tree not established')
            time.sleep(.01)
        print('TREE baseline', len(initial), 'loaded', len(live), flush=True)
        time.sleep(.1)
        if members(p) != live or ch.read('expired'):
            raise RuntimeError('premature shutdown')
        start = CLOCK()
        ch.set('stop' if mode == 'stop' else 'fault', start)
        # The observer never intervenes until the measurement ends. A frozen
        # watchdog may remain alone. Its supervisor and both workers must exit.
        expected = initial if mode == 'freeze-watchdog' else set()
        while CLOCK() - start < LIMIT_MS * 1_000_000:
            if members(p) == expected and (mode == 'stop' or ch.read('ack') >= start):
                if expected and not ch.read('expired'):
                    continue
                elapsed = (CLOCK() - start) / 1e6
                time.sleep(.1)
                if ch.read('failure'):
                    raise RuntimeError('fault injection failed')
                if mode.endswith(('-desktop', '-controller')):
                    victim = jobs[0 if mode.endswith('-desktop') else 1]
                    if victim.poll() != (77 if mode.startswith('kill-') else None):
                        raise RuntimeError('wrong fault outcome')
                if members(p) != expected or elapsed > LIMIT_MS:
                    raise RuntimeError('unstable readback')
                if mode == 'stop' and not ch.read('expired'):
                    raise RuntimeError('no positive termination readback')
                return elapsed
            time.sleep(.005)
        raise RuntimeError('STOP_UNCONFIRMED')
    except BaseException:
        if len(jobs) == 3:
            observed = members(jobs[2], report=True)
            for slot in ('watch_pid', 'super_pid', 'work', 'leaf'):
                value = ch.read(slot)
                print(slot, 'registered', bool(value), 'member',
                      observed is not None and value in observed, flush=True)
            print('armed', ch.read('arm'), 'guard exited', bool(ch.read('expired')),
                  'ack', bool(ch.read('ack')), 'failure', bool(ch.read('failure')), flush=True)
        for proc in jobs:
            if proc.poll() is not None:
                print('exit', proc.returncode, flush=True)
        raise
    finally:
        errors = []
        for proc in reversed(jobs):
            try:
                dispose(proc)
            except Exception as exc:
                errors.append(str(exc))
        ch.mem.close()
        if errors:
            raise RuntimeError('cleanup unconfirmed', errors)


if __name__ == '__main__':
    modes = ['stop'] + [f'{fault}-{r}' for fault in ('kill','freeze') for r in ROLES]
    if sys.platform != 'win32' or C.sizeof(C.c_void_p) != 8:
        raise SystemExit('requires 64-bit Windows')
    if len(sys.argv) == 4 and sys.argv[3] in modes and sys.argv[1] in ROLES + ('worker','leaf'):
        role_main(Fixture(sys.argv[2], sys.argv[3]), sys.argv[1])
    elif sys.argv[1:] == ['--disposable-matrix']:
        for i in range(1, 21):
            for mode in modes:
                print('BEGIN', i, mode, flush=True)
                elapsed = trial(mode)
                print('EMPTY', i, mode, elapsed, flush=True)
        print('COMPLETE 180 disposable trials')
    else:
        raise SystemExit('explicit disposable matrix argument required')
