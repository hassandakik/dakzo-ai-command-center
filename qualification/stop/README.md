# Disposable Windows stop enforcement

Engineering fixture for STOP-1 and STOP-2. No service registration, administrator
access, real work, persistent admission, unlock or qualification. The desktop
application does not start this fixture. It cannot be used to authorize AI work.

Run the portable checks with `python -I -S -B qualification/stop/test_guard.py`.
Also run `python -I -S -B qualification/stop/test_observer.py`.
On an authorized ordinary x64 Windows test session only, run
`python -I -S -B qualification/stop/matrix.py --disposable-matrix`. This creates,
suspends and terminates only its disposable test processes. No target arguments
are accepted. The harness imports the unchanged job wrapper from the F00 source
directory without running the collector.

The watchdog owns the supervisor job. The supervisor owns a nested worker job.
The worker starts one busy descendant. Job membership is established at process
creation with breakaway disabled. Either guard can terminate the workload without
the desktop or controller. Each guard checks all four heartbeats, rejects gaps
of 500 ms or more and ends its one-shot admission on failure. Losing a guard
also closes its job handle. Native kill is attempted before any reporting.

The observer checks Windows Job accounting and process identifiers against
the live tree before fault injection, then requires matching readbacks twice,
100 ms apart. Before starting the supervisor, the observer records
the watchdog and its existing launch helpers. Startup requires distinct
supervisor, worker and leaf IDs in addition to this baseline. Only watchdog
suspension permits that exact baseline to remain until cleanup. All other
cases require the entire job to be empty. Observer cleanup cannot turn a failed observation into
a pass. The provisional two-second budget runs from injection request to the
first verified empty workload. Twenty repetitions cover direct stop and crash
or suspension of each role. Keep raw results private.

This uses same-account processes, synthetic desktop and controller heartbeats,
a disposable shared mapping and fixed Python workers. A privileged or same-user
adversary can manipulate the fixture. The stop input is volatile. Do not use
the mapping as protected IPC. Windows Job coverage cannot establish absence of
WSL or Podman workloads. Production needs protected identities and independent
service control, authenticated leases, durable latch and witness continuity,
a runtime-specific kill and absence check, and verified routing of all launches
through that authority. Preserve existing denials until those conditions hold.

## Windows observation on 2026-12-22

The owner-run x64 Python 3.14.10 retry at
`5ac7dce94e31da8be15c369755df95ff0788b46c` matched all five source hashes.
All 180 begin, loaded-tree and empty-workload observations paired by scenario
and iteration. Each tree had two baseline members and eight loaded members.
The earlier four-member assumption would reject every observed loaded tree.
The earlier attempt did not reach fault injection and contributes no passes.

| Fault | Trials | Worst time to observed empty workload (ms) |
| --- | ---: | ---: |
| Direct stop | 20 | 77.6605 |
| Desktop exit | 20 | 598.3396 |
| Controller exit | 20 | 568.2611 |
| Watchdog exit | 20 | 81.7647 |
| Supervisor exit | 20 | 99.1034 |
| Desktop suspension | 20 | 602.8766 |
| Controller suspension | 20 | 598.7232 |
| Watchdog suspension | 20 | 559.4527 |
| Supervisor suspension | 20 | 670.4576 |

The two-second development budget includes heartbeat expiry. A 500 ms lease
is not a 500 ms end-to-end termination guarantee. These results cover a single
fault at a time in an already loaded disposable tree. They establish neither
protection against same-account tampering nor production worker coverage.
No release, installation, restart authorization or G02 status changes follow.
