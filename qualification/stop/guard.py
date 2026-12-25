"""Single-run enforcement. Admission and durable custody belong outside this module."""
import time

ROLES = ('desktop', 'controller', 'watchdog', 'supervisor')
LEASE_NS = 500_000_000
UNCONFIRMED = 'STOP_UNCONFIRMED'
EMPTY = 'OWNED_JOB_EMPTY'


class Guard:
    """An expired or uncertain lease permanently closes this instance."""
    def __init__(self, role):
        if role not in ('watchdog', 'supervisor'):
            raise ValueError('invalid guard role')
        self.role = role
        self.previous = {}
        self.closed = False
        self.started = False

    def healthy(self, channel, clock=time.monotonic_ns):
        if self.closed:
            return False
        self.closed = True
        try:
            beats = {r: channel.read(r) for r in ROLES}
            now = clock()
            if channel.read('stop') != 0:
                return False
            for r, stamp in beats.items():
                old = self.previous.get(r, stamp)
                if (type(stamp) is not int or stamp <= 0 or stamp < old or
                        not 0 <= now - stamp < LEASE_NS or now - old >= LEASE_NS):
                    return False
            self.previous = beats
            self.closed = False
            return True
        except Exception:
            return False

    def admit_once(self, channel, clock=time.monotonic_ns):
        if self.role != 'supervisor' or self.started or not self.healthy(channel, clock):
            return False
        self.started = True
        return True

    def stop(self, owned, clock=time.monotonic_ns, sleep=time.sleep):
        # No log, disk access or acknowledgement before native termination.
        self.closed = True
        deadline = clock() + 750_000_000
        try:
            owned.kill()
            while clock() < deadline:
                if owned.tree_empty() is True:
                    return EMPTY if clock() < deadline else UNCONFIRMED
                sleep(.005)
        except Exception:
            return UNCONFIRMED
        return UNCONFIRMED

def supervise(role, ch, pulse, launch, release, confirm, dispose, deadline,
              clock=time.monotonic_ns, sleep=time.sleep):
    """One guard per process. Launch a fixed, contained child waiting on release.

    The watchdog owns the outer job and the supervisor owns the inner job.
    Channels and callbacks must be bounded. Neither guard may renew its peer.
    The caller supplies a fresh channel and an independently authorized launch.
    """
    if clock() >= deadline:
        return
    guard = Guard(role)
    pulse()
    owned = None
    try:
        if role == 'watchdog':
            if ch.read('stop') != 0:
                return
            owned = launch()
            while not ch.read('supervisor'):
                if ch.read('stop') or owned.poll() is not None or clock() >= deadline:
                    return
                pulse()
                sleep(.01)
        else:
            if not guard.admit_once(ch, clock):
                return
            owned = launch()
            if clock() >= deadline or not guard.healthy(ch, clock) or owned.poll() is not None:
                return
            release()
        while clock() < deadline:
            pulse()
            if not guard.healthy(ch, clock) or owned.poll() is not None:
                break
            sleep(.01)
    finally:
        if owned is not None:
            result = guard.stop(owned, clock, sleep)
            try:
                if result != EMPTY:
                    raise RuntimeError('STOP_UNCONFIRMED')
                confirm()
            finally:
                dispose(owned)
