# DAKZO Phase 10F — bounded security lab candidate v2

Preparation for the existing roadmap's Phase 11A (security/permissions) and
11B (process/network containment). Not a new production release gate.

## Correction v2 — preserve failed run

The first Windows run `5b0803e5b8d446c5af2be74f9e2545eb` compiled successfully,
reopened the accepted 10E report, passed 209 ordinary regression tests (63
ignored) and 27 policy tests. Bounded file/environment, memory, CPU, timeout,
and launcher-crash controls passed. Its process-tree observation failed;
its network cases were skipped. Job lifetime total=4 does not establish
four live processes. Its original report remains failed/inconclusive.

Two definite defects in the v1 harness are corrected: a nonzero native exit
no longer mislabels an existing success marker as missing, and independent
network/cap/breakaway cases are no longer skipped solely due to a failed
previous assertion if the preceding processes are verified cleaned up.
Each loopback protocol/family is evaluated separately. The runner logs the
native exit code, missing markers and failed receiver controls separately;
if profile cleanup succeeded it still verifies the source pins and read-only
10E review even if a native test fails.

The actual v1 child-creation failure cause was not recorded. V2 uses detached
console-subsystem startup for the tree-specific launches to remove a possible
console initialization dependency, retaining the same AppContainer SID, zero
capabilities, suspended start, atomic Job assignment, memory and process-count
limits, no inherited handles and the same read-only permissions. This is a
candidate correction, not a confirmed root cause. Parent and leaf exit codes,
Win32 launch error (where available), token/job checks, executable identity,
parent PID relationship, and job accounting diagnostics are retained. The
two-process positive control, both exact termination codes, process-cap and
breakaway denials, empty job and all four receiver cases remain mandatory.
No failed or skipped test is accepted. The original evidence directory is
hashed before and after this run; no old profile, evidence or fixture is
removed or modified. Run once with this separately extracted kit, not by
editing the old kit. Do not elevate, disable firewall, add exemptions, or
relax any permissions if the test fails.

The portable policy tests were rerun successfully (27/27). Offline comparison
of exact expected markers against the supplied v1 log confirmed that the
reported host environment marker was present, while the tree/network success
markers were absent. V2 Windows native compilation and PowerShell execution
are untested in the authoring environment. If v2 fails, preserve both evidence
bundles and do not repeatedly retry.


## Source baseline

- Source bundle SHA-256: `7e8e087b58e39f2df6959ec6ac61a32ce1bc7503491912ca4e1b27db1f2d4a5d`.
- All 76 files independently matched the supplied source manifest.
- Worktree HEAD: `47c268bd73407e4dda2b611e1f1892768e45c144`.
- Accepted Phase 10E run: `a8e9ccaba0424cdd8535cb86f43f39f4`.
- Accepted final report SHA-256: `d938196108e6428ebf5d563eed6a7b3583e8e9b1abd7399acc424a7ad5453152`.
- `legacy-worker-probe.cpp` is an exact byte copy of the uploaded existing native worker probe; its old command dispatcher is not exposed by the new entrypoint. No source from the repository is executed by the restricted fixture.

## Owner run

Extract this ZIP into a fresh directory outside the primary and development checkouts (for example, Downloads). Do not copy it into the worktree: the existing 10E checkout binding includes untracked files. Use the ordinary Windows PowerShell account, with DAKZO closed, its dev server stopped, and no inherited GIT_/DAKZO_ variables. Existing MSVC x64 and Rust toolchains are required; nothing is downloaded or installed. Run only on a device where you are authorized to perform a local synthetic AppContainer test. The runner creates one unique profile and one fresh temporary fixture with a restricted DACL. No global ACL, firewall, VPN, DNS, security-audit setting, or loopback exemption is changed. No admin permission is requested.

```powershell
& "$env:USERPROFILE\Downloads\DAKZO-Phase10F-Owner-v2\Run-Phase10FSecurityLab.ps1" -SecurityLabConfirmed
```

The script validates the kit source pins, all 76 local source files, the exact retained 10E report bytes and original HEAD, and snapshots the original failed run evidence directory. It reruns the actual read-only 10E review, runs ordinary Rust regression tests (272 registered tests expected, no ignored owner test activation), compiles the disposable native probe and policy tests, and then runs the security fixture. On success it verifies unchanged fixture files, rechecks source/evidence hashes, and reruns the actual read-only 10E review. The original source and existing evidence are not replaced. Trusted Cargo/MSVC execution is deliberately outside the new restricted fixture; `--offline` is not OS network containment.

## Acceptance evidence

- 27/27 portable fixed policy tests: owner-only exact synthetic command, rejects repository/model/unknown origin and unsupported command syntax; restricts numeric endpoints to IPv4/IPv6 loopback. There is no model or repository-text dispatch API. This is a test-only policy, not authenticated human presence.
- Unknown native host command rejected before launching anything.
- Fresh AppContainer token/SID with no capabilities, assigned to a Job Object at process creation before resume; synthetic environment canary absent from restricted worker, only fixed fixture read access and no write/new-file access. Trusted file access control and original file hashes before/after.
- Existing synthetic memory allocation control/denial, CPU-time and wall deadline termination, launcher-crash cleanup. New two-process job test: root and direct child observed alive with same AppContainer SID, both in the exact job, both terminated with specified code, job empty afterward. Active-process limit and breakaway attempts must be denied; unexpected suspended child is terminated without execution. Job configuration includes per-process and aggregate committed-memory limits; only the existing per-process memory test has a behavioral allocation control.
- TCP/UDP IPv4/IPv6 loopback only, with working trusted sender/receiver controls before and after the restricted attempt. A local UDP send accepted by the socket stack is not called API denial; receiver non-delivery is the bounded observation. No external network target or DNS query is used by the new entrypoint.
- The probe fails closed on missing controls, unsupported descendant creation, missing IPv6 support, OS policy interference, or failed profile deletion. No automatic retry or relaxation is performed. A fixture can be retained on both success and failure for audit. Do not delete or alter an unresolved profile/fixture until reviewed.

Expected owner status:

`Status: PHASE_10F_BOUNDED_SECURITY_LAB_PASSED_PENDING_REVIEW`

The evidence report, SHA-256 sidecar and raw logs are written into a new local application evidence folder and a share ZIP in Downloads. Inspect the logs for personal paths before sharing. No previous evidence is included in the share ZIP, except the existing read-only 10E review's console output. If a stage fails, send the generated v2 evidence ZIP and terminal output rather than rerunning or elevating. Also retain/share the original v1 evidence ZIP, `DAKZO-Phase10F-evidence-5b0803e5b8d446c5af2be74f9e2545eb.zip`, if generated.

## Author-side checks and limits

The uploaded ZIP checksum and 76 individual source files were verified. The portable C++17 policy tests compiled with GCC `-Wall -Wextra -Werror` and passed 27/27. Windows C++ compilation, Windows PowerShell execution, OS enforcement, and the local 10E report reopening are **not** verified in the authoring environment; the owner runner tests these. Windows AppContainer child creation may be blocked by the OS/device policy, in which case the two-process test is inconclusive and must not be marked passed. There is no integration into normal DAKZO dispatch, Git/Cargo sandbox, unrestricted repository editing, all-path network isolation, protection against arbitrary malicious code, independent packet-level proof, general filesystem isolation, broker/IPC hardening, model invocation, live GitHub operation, or production release authorization. No actual Phase 11 gate is closed by this candidate. General dispatch remains locked.

Microsoft documentation: https://learn.microsoft.com/en-us/windows/win32/secauthz/implementing-an-appcontainer ; https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects ; https://learn.microsoft.com/en-us/windows/win32/secauthz/appcontainer-isolation .
