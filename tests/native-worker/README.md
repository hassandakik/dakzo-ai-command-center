# Native worker containment test (synthetic-only)
This candidate is based on the tested supervisor commit. It adds a standalone Windows C++ probe in the application repository; it is not invoked by the Tauri UI or Rust controller. Normal dispatch remains locked. No dependency or migration changes.

Run in normal Windows PowerShell from the repository root:
```powershell
& .\tests\native-worker\Run-WorkerLab.ps1
```
If the script is blocked, stop and report the error. Do not alter execution policy or disable security software. Existing Visual Studio Build Tools and SDK are required. The script creates a fresh temporary ACL-protected fixture, compiles locally, grants a newly created AppContainer only read/execute access to the probe and read-only fixture, and launches two workers using security-capability and job-list attributes at creation. Before resume it verifies actual token SID, AppContainer flag, zero capabilities, and job membership. The count worker reads three known synthetic files and checks denial of protected reads/writes and workspace writes. Its success code encodes count 3. The hold worker waits; the host observes it still running and closes the sole kill-on-close Job Object handle, then confirms termination. The host verifies fixture hashes and absence of unexpected files, deletes the AppContainer profile through the native launcher, and removes temporary fixtures. No network connections, arbitrary commands, user data, credentials, AI, GitHub writes, or task DB modifications.

Expected native smoke status: NATIVE_SMOKE_PASSED_PENDING_REVIEW. Share the generated F04A-WORKER-SHARE JSON. If compilation fails or a check fails, share the console error. A failure is not permission to relax ACLs. In a hard crash the unique fixture/profile may remain; do not delete unrelated profiles. The report does not establish actual network enforcement, parent-crash recovery, integrated emergency stop, authenticated IPC, general descendant containment, code trust or production security. The fixture is trusted and the exit-code result is not cryptographic authentication. No actual integrated task execution or completion is implemented in this commit. Native build and runtime have not been run in the authoring environment.

## Error 203 correction
The first Windows run compiled but returned `ERROR_ENVVAR_NOT_FOUND` during CreateProcessW. The original custom environment contained only SystemRoot. This revision explicitly adds LOCALAPPDATA, required for AppContainer profile initialization in observed Windows implementations. The environment remains allowlisted; no full environment inheritance, new capabilities, ACL expansion or security-policy changes. The diagnostic prints variable names only, not values. The cause is strongly suspected but not confirmed on the target machine until the rerun succeeds. Native execution remains unverified for this revision.


## Phase 6B — explicit native lifecycle/resource lab

Run with DAKZO and its development server closed, in normal non-admin PowerShell:

```powershell
& .\tests\native-worker\Run-WorkerLab.ps1 -Lifecycle
```

The original lab (without the switch) and the Rust integration test retain their original success-output contract. This new switch invokes only fixed synthetic test modes; there is no new application IPC or task launch endpoint.

The lab uses Windows Job Objects, read-back of configured limits and AppContainer token/job checks before worker resume. It runs these sequential tests, stopping at the first failure:

1. Memory positive control: commit 8 MiB then 80 MiB under a 128 MiB process-commit cap. The same allocation must fail under a 64 MiB process-commit cap; the 8 MiB allocation must still succeed. Allocations are released. This measures commit, not working-set RAM or GPU memory.
2. User-mode CPU-time budget: one second of cumulative process user time (not CPU percentage); a fixed busy loop must be terminated by the job, with measured process user time and job limit-termination accounting, within a bounded 12-second observation window.
3. Wall deadline: a live hold worker must be terminated with the designated job termination code after a 1-second wait, with elapsed time printed. This is a test watchdog, not an independently running production watchdog.
4. Forced launcher death: a separate trusted launcher owns an inner kill-on-close job and reports its verified, resumed AppContainer worker PID through a fresh owner-only fixture file. The observer obtains a process handle, checks token, outer-job membership and liveness, force-terminates only the launcher, then observes worker exit while keeping the outer guard job open. Finally it verifies the guard's active-process count reaches zero. The outer job is a cleanup fallback, not the mechanism credited for the passing inner-job test.

Every resource worker uses a one-process job with no breakaway flags. The crash observer uses a nested guard job (requires compatible Windows job nesting). The limits are explicit provisional synthetic lab choices, not production policy. This does not test every descendant creation mechanism, arbitrary code, creation-time crash windows, application-controller death, UI or system crash, profile cleanup after the observer itself dies, or TCB/IPC authentication. No networking is attempted. No production or real data is accessed. No release gate is closed.

Expected status: NATIVE_LIFECYCLE_PASSED_PENDING_REVIEW. A shareable F06B-LIFECYCLE-SHARE JSON is written to the home directory with source commit/hash, helper hash, before/after fixture hashes, native outputs and cleanup flags. If checks fail, a started fixture is retained for review; preserve the console and report and do not rerun, delete unrelated profiles, or relax security settings. Native compilation and Windows behavior are not verified by the authoring environment.

### Phase 6B Windows compile correction

The first owner integration run of `e3e08a9` failed at C++ lines 249–254 before any native worker launched. The Windows RPC headers define `small` as a macro; the memory-test allocation locals are renamed to avoid this collision. The two owner scripts now retry cleanup of only their own freshly created fixtures up to five times, and retain/report a locked fixture rather than masking the original compilation error. No ACLs, resource budgets, test acceptance criteria, integration output or application dispatch settings are relaxed. The exact reason for the observed directory lock is not established. Earlier failed fixture paths are not automatically removed. Windows compile and runtime verification remain pending.


## Phase 6C — live supervisor/worker stop lab

The verified 6B result observed three seconds of CPU time before a one-second kernel Job Object CPU limit terminated the process. This increment tests a host-side polling watchdog with a five-second kernel CPU budget as backup, not a real-time guarantee. Normal app dispatch and resume remain disabled. No migration, lockfile, capability, dependency or old integration evidence changes.

Run with DAKZO and the dev server closed, in non-admin PowerShell from the repository root:

```powershell
& .\tests\native-worker\Run-Integration.ps1
npm run build
& .\tests\native-worker\Run-Integration.ps1 -StopLab
```

Both integration commands run the regular Rust tests (expected 24 passed, 2 ignored); each then selects its own ignored native integration test. The first must retain INTEGRATION_TEST_PASSED_PENDING_REVIEW. The stop-lab test launches three separate native host invocations in a fresh owner-prepared fixture, validating exit code and exact output after each:

- CPU watchdog: poll process user time every 20 ms; kill the Job Object with a designated exit code at one second. Require observed final user CPU time in [1.0, 1.5] seconds, confirmed process exit, zero active processes and an empty job PID list. The verified one-active-process limit is unchanged; lifetime association count is recorded separately. The busy-loop case has a 10-second wall backup. The backup kernel limit remains separately configured and read back.
- Wall watchdog: kill a live hold worker after a one-second monotonic elapsed deadline, require designated termination code, empty job and observed completion within two seconds.
- Loss of supervisor pipe: observe a live AppContainer worker; close the dedicated inherited anonymous stdin control pipe; require EOF detection, designated termination code, confirmed process exit and empty job. No named listener, network or arbitrary command input.
- Durable stop: create one test task, boot-bound lease and PREPARED/SENT journal in an isolated new SQLite database. Observe the live hold worker, use the real supervisor emergency_stop transaction on a separate SQLite connection, then send the fixed stop byte on the dedicated control pipe (even on DB failure, with no success acknowledgment on failure). Require native termination proof and empty job within 2 seconds measured from the durable-stop attempt, successful host exit and profile deletion.
- Reject a stale send and a new test launch; leave the original operation UNKNOWN, task RECOVERING and no active leases. Reopen the same database, verify stop generation/latch, state and continued launch denial. Record a distinct termination-confirmation event bound to the report hash and verify persisted artifact bytes and event payload hash.

The test prints stop_lab_directory, stop_evidence and stop_evidence_sha256. The report and raw native logs are retained in an individual run directory under the app-local stop-lab directory. The old integration-lab and main application databases are not used or reset. An intentionally unresolved test record is retained; future explicit independent experiments use fresh per-test databases, not replay of that record. A failed run is not permission to rerun until reviewed. On failure, retain fixture, logs, database and console; do not disable security controls, manually resolve unknown work, or delete other profiles. On success, fixture and profile cleanup are verified.

Expected status STOP_LAB_PASSED_PENDING_REVIEW, with stop_evidence_verified=1. The 2-second latency and 1.5-second CPU ceiling are provisional lab acceptance targets, not production SLOs. This proves the supervisor/native stop path only under tested lab conditions; it does not prove out-of-band UI stop of a real application-dispatched worker, concurrency under load, database-failure runtime behavior, general orphan recovery, real network isolation, or approval authentication. Wiring an application-owned live worker to this control path and verifying UI stop during dispatch remains part of 6E. No normal execution is unlocked, and no release gate is closed. Windows build and runtime are pending owner verification.

### Phase 6C termination verification correction

The first owner stop-lab run reached a pre-termination CPU sample of 1.015625 seconds, then failed the composite termination check; it did not reach the wall or stop tests. The original output cannot distinguish a termination API failure, exit-code mismatch, or job-accounting mismatch. This correction checks the designated exit code and final CPU sample before releasing the retained thread/process handles, then verifies zero active processes and a zero-entry job PID list. Windows documents lifetime association count separately from active processes; a lifetime total greater than one does not by itself imply that a process is still running. Lifetime total is now reported and must be nonzero, rather than exactly one. The verified active-process cap of one is unchanged; this does not certify lifetime exclusivity. CPU and latency bounds, exact exit codes, fixture cleanup, and supervisor state checks remain unchanged. Failure-specific diagnostics identify API and accounting failures. Rust validators require the new explicit exit-code and empty-job proof lines, including negative tests. Existing Phase 6A/6B evidence and original integration output remain unchanged. Preserve the earlier failed fixture and logs. A new explicitly owner-run stop-lab experiment can be performed on this revision; Windows runtime acceptance remains pending.


## Phase 6D — native network isolation experiment

Based on the accepted 6C stop-lab evidence. Normal application dispatch remains locked. With DAKZO and its development server closed, use normal, non-admin PowerShell from the repository root:

```powershell
& .\tests\native-worker\Run-Integration.ps1
& .\tests\native-worker\Run-Integration.ps1 -StopLab
& .\tests\native-worker\Run-Integration.ps1 -NetworkLab
npm run build
```

Regular tests: expected 25 passed, three ignored; each explicit native lab runs exactly one ignored test. The network lab is the ONLY new mode that contacts public endpoints. It uses the existing zero-capability AppContainer token, memory and process-count limits, pre-resume job/token checks, non-inherited handles, bounded probes, job exit and empty-job verification. Each case uses separate trusted (non-AppContainer) control processes and a restricted process, running the same fixed probe, with before/after positive controls. No network permission, firewall rule, loopback exemption, capability, DNS setting or security software setting is changed.

| Case | Required evidence |
| --- | --- |
| IPv4 / IPv6 loopback TCP (two) | Host connection accepted before and after; restricted permission denial or connection timeout with no accepted connection queued during restricted trial and post-control observation. This is bounded connection non-establishment, not an explicit permission-denial claim |
| IPv4 / IPv6 loopback UDP (two) | Host marker received before and after; restricted permission denial or send accepted by socket stack with no restricted marker delivered to the controlled receiver during bounded observation. Restricted datagrams use a distinct fixed marker; post-control observation must also remain empty |
| Same-machine private IPv4 TCP and UDP (two) | Same controls on a selected active Ethernet/Wi-Fi interface with an RFC1918 IPv4 address, bound to that exact address and ephemeral port, never wildcard; this is NOT a second LAN machine test |
| Public IPv4 TCP (one) | Trusted positive connection to 1.1.1.1:443 before and after, no TLS/HTTP payload; restricted explicit permission denial |
| Direct public IPv4 DNS UDP (one) | Trusted positive response to fixed example.com A query at 1.1.1.1:53 before and after; restricted explicit denial at socket/connect/send; send accepted with no valid response is an incomplete gate requiring separately reviewed packet evidence, never an API-denial pass |
| Windows DNS resolution (one) | Trusted positive A resolution before/after with cache/hosts/NetBT/multicast avoidance flags, restricted explicit denial or no-answer status; resolution outcome only, not wire-capture proof |

The public target is Cloudflare's public DNS resolver. Only the fixed synthetic DNS name example.com is sent; no credentials, repository data, user-supplied hostnames or private content. Public positive controls inherently disclose normal connection metadata such as source IP to the network/resolver. A private-interface listener is short-lived, bound to a single local address, and only receives test traffic; it does not expose project files or respond with user data. If firewall prompts occur, cancel/decline and preserve the failure; do not grant permissions for the sake of the test. If the private interface, IPv6, public TCP, DNS or other positive control is unavailable, the corresponding case is inconclusive and the overall test does not pass. Do not bypass corporate/ISP filtering or alter DNS/firewall policy.

Native result codes: 0xDA040001 successful connection/send/resolution; 0xDA040002 explicit permission denial; 0xDA040003 timeout; 0xDA040004 resolver no answer; 0xDA040005 direct DNS send occurred but no valid response; 0xDA05xxxx other native error (low 16 bits); 0xDA060001 internal/launch/termination verification failure. For every case, before and after must be 0xDA040001; allowed negative outcomes are precisely validated by Rust. A local TCP timeout requires independent receiver controls; a public timeout never qualifies on its own. Local UDP success with no receiver delivery does not mean the socket API rejected send. DNS resolution failure does not prove absence of DNS packets.

Expected final status NETWORK_LAB_PASSED_PENDING_REVIEW with network_evidence_verified=1 only if all nine socket cases pass. If exactly eight pass and public UDP DNS send is accepted with no valid reply, a schema-2 report is saved with DNS_EGRESS_INCONCLUSIVE, verified file readback, and NETWORK_LAB_DNS_CAPTURE_REQUIRED; the test still fails overall. The JSON, native log and hashes are under a new per-run app-local network-lab directory; the script prints the exact path. There are no task database mutations. The helper hash is recorded, fixture hashes must match, profile and fixture cleanup are required, and the evidence file is read back byte-for-byte. Invalid/unexpected failure retains the fixture and logs for review. A valid eight-case partial experiment with confirmed profile and worker cleanup removes only its own fixture, retaining the report and native log; this is not a full acceptance. Preserve previous reports; do not delete unrelated fixtures.

Limitations: no controlled remote LAN peer, public IPv6 endpoint, arbitrary protocols, WFP/packet-capture proof, DNS broker traffic capture, proxy/IPC or alternative egress route testing, application-owned worker, or adversarial-code sandbox certification. A passing lab is narrowly scoped evidence on this Windows device, not proof all network paths are blocked. Independent review, additional required coverage and Phase 6E application integration remain open. Windows runtime acceptance is pending.


### 6D follow-up: controlled observation of public UDP DNS

The first 6D owner run (79b77a4) demonstrated working positive controls for all nine cases, local UDP non-delivery, local TCP non-establishment, public TCP access denial and system resolver denial. Public UDP DNS returned success from send but no valid response. This is ambiguous: it may have been dropped or transmitted. We do not treat it as denied. The corrected lab emits three distinct transaction IDs derived from the disposable run nonce, one for each public DNS attempt (before, restricted, after), for independent correlation. No firewall or network policy is changed.

The optional follow-up requires the owner's authorization to run a separate **elevated Windows Packet Monitor diagnostic only**. Do not elevate DAKZO, its lab script, or the offline reviewer. Do not use this diagnostic if employer/device policy forbids it, or if a capture session or preexisting Packet Monitor filters are present. No capture is initiated automatically. Only if the elevated preflight shows Packet Monitor is idle and its filter list is empty, use the following in that elevated PowerShell:

```powershell
pktmon status
pktmon filter list
# Continue only if idle and no existing filters:
$cap = Join-Path $env:TEMP ("DakzoDnsCapture-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $cap | Out-Null
pktmon filter add DAKZO6D -i 1.1.1.1 -t UDP -p 53
if ($LASTEXITCODE -ne 0) { throw 'Filter failed; do not start capture' }
pktmon start --capture --comp nics --type flow --pkt-size 128 --file-size 16 --log-mode circular --file-name "$cap\dns.etl"
if ($LASTEXITCODE -ne 0) { throw 'Capture failed; remove only the filter added in this empty session' }
$cap
```

Keep capture running for exactly one updated NetworkLab run from the original non-elevated repo PowerShell, with DAKZO closed. Immediately afterwards, in the same elevated terminal, stop and convert that capture and remove the filter added above (only if this is still your own capture/filter session):

```powershell
pktmon stop
pktmon filter remove
pktmon etl2pcap "$cap\dns.etl" --out "$cap\dns.pcapng"
$cap
```

Use the exact printed capture path and the network_evidence path from the same normal-user run. If the result is DNS_EGRESS_INCONCLUSIVE, in the normal repo PowerShell run the read-only Python 3 standard-library reviewer:

```powershell
py -3 .\tests\native-worker\Review-DnsCapture.py "<capture directory>\dns.pcapng" "<network_evidence path>"
```

The reviewer binds the report and capture hashes, validates the eight bounded cases and marker relationship, checks ordered trusted query/reply controls on one observed interface, and counts any matching restricted marker on all supported captured interfaces. Reported packet-drop counters, missing controls, unsupported packet formats or malformed/truncated relevant packets cause an inconclusive result; lack of reported capture loss is not proof that no loss occurred. A restricted marker observed is a blocker, not a pass. A result of NO_RESTRICTED_DNS_OBSERVED_PENDING_REVIEW is only bounded non-observation on monitored NICs; capture quality, routing and scope still require review. This is not a proof of physical wire absence, DNS broker isolation, remote LAN isolation, or all network paths. Do not publish or upload raw captures: the narrow filter can still contain unrelated DNS traffic. Share only the reviewer JSON, network-evidence JSON and packet monitor console status/stop result. Keep raw capture locally. If capture is unavailable or not authorized, 6D remains open for public DNS evidence. The repository includes a synthetic packet parser test that uses no network or capture permissions:

```powershell
py -3 .\tests\native-worker\test_dns_capture.py
```

### 6D owner-run acceptance record — 2026-11-25

- Tested commit: 6d1b5377d8cb4850d3b4759d43a7882c245d29a3.
- Run ID: 490320e0-e1f6-4340-8741-8b1b43433dc9.
- Network report SHA-256: f3f297aeb7f241f2156e692c47c413c615eebecec2a8552540a7432ce59a0c9b (reconstructed from owner-pasted JSON, exact match to printed digest).
- Native source SHA-256: 88269b398d9376592724b6bba8bab985d4230cad96e0cbd68a3caf0f3b6fd1ba (matches committed source with Windows CRLF line endings).
- Fixture before/after SHA-256: 1d3a2b60a58a405696fddace5f6a2939c5e5f0ffea2806ec615b632534eeace1 (matches independently reconstructed synthetic fixture).
- Compiled helper SHA-256: 002c0ca7c725ad73f307b31bd0295a3db8ca96b6edd449bd1fc9dc5edcb26089 (owner-reported, not independently reproduced).
- Regression: 25 ordinary tests passed, three ignored by design; original native integration and live stop regression passed on the preceding 6D revision; final frontend build passed on the tested commit. Profile/fixture cleanup confirmed in report.
- The eight bounded local TCP/UDP, public TCP and system DNS cases passed. Both trusted DNS controls succeeded; restricted send returned 0xDA040005 (send accepted, no valid reply). Preserve native exit 5, DNS_EGRESS_INCONCLUSIVE, network_cases_verified=8 and false DNS-wire/API-denial flags. Do not synthesize a successful automatic report.
- Owner temporarily enabled failure-only auditing in Filtering Platform Connection and Filtering Platform Packet Drop, then restored both to No Auditing. Owner-supplied Windows Security events at 2026-11-25 15:36:02 local time: 5157 and 5152 for UDP/17 to 1.1.1.1:53 (PID 3604); 5157 and 5152 for TCP/6 to 1.1.1.1:443 (PID 18484); same reported filter runtime ID 198016 and outbound direction %%14593. All four reference the same disposable worker-probe.exe fixture, nonce 2b18d24dbebd4c858e38af4c2f57a8a8. The nonce prefix matches the emitted DNS IDs 0x2B18,0x6B18,0xAB18. No trusted host path or personal address is recorded here.
- Independent audit events show blocking of the specified worker executable/destination during the experiment. Restricted-child attribution is strongly correlated by fixture nonce, destination, time, and successful trusted controls, but the native report lacks PIDs and the raw Security events are not independently acquired or hashed. The exact filtering rule origin is unknown. The two earlier packet captures lacked positive controls and do not establish wire-level absence.

Disposition: manual bounded synthetic lab acceptance with the above evidence limitations. The automatic DNS gate remains inconclusive and should stay fail-closed. No production network policy or release gate is closed. Remote LAN peer, public IPv6, broker/IPC/alternative paths, packet-level proof, application-owned worker isolation, and independently PID-bound audit evidence are not verified. Future automated acceptance must bind child identity and independent egress evidence; do not repeat this owner diagnostic merely to change the socket return code. No security settings are changed by this documentation record. Phase 6E may proceed in a separate synthetic, explicitly owner-enabled test scope only; general application dispatch remains locked.


## Phase 6E — dashboard execution and live emergency stop

Run only on the owner's authorized Windows test device, in normal non-admin PowerShell. Close the app and its dev server before each command. The existing main SQLite database, integration history, and all prior evidence remain in place. Do not delete them or change firewall/VPN/audit settings. The dashboard lab runs only in a debug application, explicitly activated by the owner script, using a new protected synthetic fixture and a fresh per-run journal. No new IPC endpoint accepts a command, path, model, repository, arbitrary file or worker mode. The one-shot UI consent is not strong Windows identity or authenticated human presence. The main latch never authorizes general dispatch.

### Regression and negative control

```powershell
& .\tests\native-worker\Run-Integration.ps1
& .\tests\native-worker\Run-Integration.ps1 -StopLab
npm run build
npm run tauri dev
```

Expected 29 regular tests passed, 3 ignored; baseline and stop explicit tests pass. In the ordinary UI, the lab must show Locked and offer no start button. Existing requests and integration history remain. Create request registers a BLOCKED request only. Close the app and terminate the dev command before the next step.

### Count acceptance

```powershell
& .\tests\native-worker\Run-Integration.ps1 -DashboardLab Count
```

Record the printed dashboard_run_id and dashboard_directory. In the app check the one-shot synthetic consent checkbox and click Start synthetic worker. Wait for COMPLETED / CONFIRMED, EXIT CONFIRMED, 3 verified files, evidence verified readback, zero active leases and zero unresolved operations; the lab latch is SET, and general dispatch stays Locked. Start must disappear and remain unavailable. Capture the dashboard or record exact fields. Close the app and stop the dev server. In normal PowerShell, get the exact report (substitute the printed run ID):

```powershell
$run = '<dashboard_run_id>'
$dir = Join-Path $env:LOCALAPPDATA "com.dakzo.foundationpreview\dashboard-lab\$run"
Get-Content -Raw (Join-Path $dir 'dashboard-evidence.json')
Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $dir 'dashboard-evidence.json')
```

### Live stop acceptance

```powershell
& .\tests\native-worker\Run-Integration.ps1 -DashboardLab Hold
```

Record the new run ID and directory. Consent, start, and when LIVE OBSERVED is displayed, click the persistent Emergency stop button in the safety bar at the top of the viewport promptly. Do not scroll away or take screenshots before issuing stop; capture the result afterwards (native hold deadline 20 seconds). A live marker is a recent observation, not a guaranteed current liveness indication. Expected: EXIT CONFIRMED, RECOVERING / UNKNOWN, no active leases, one unresolved operation, lab stop latch SET and generation 1, stop confirmed within 2000 ms, verified evidence and no start option. The UI stop latency is measured in the controller from native stop signaling through observed host exit; it does not measure browser-to-controller queue delay. The main supervisor remains latched and records its own emergency stop event. Do not manually resolve UNKNOWN. Close the app, stop the dev server and share the report/hash using the preceding commands with the new run ID.

### Reopen and review

```powershell
& .\tests\native-worker\Run-Integration.ps1 -ReviewDashboardRun '<hold dashboard_run_id>'
```

Reopening validates the saved configuration and journal, takes the cooperative lock, performs startup reconciliation if needed, and never re-arms a worker. Confirm the previous RECOVERING / UNKNOWN state, zero active leases, stop latch and verified termination report persist. Start remains unavailable. Close and stop the dev server. Reopen the Count run in the same way and verify COMPLETED / CONFIRMED and count 3. If an experiment was interrupted without a valid termination artifact, review must show RECOVERING / UNKNOWN and termination unconfirmed, not success. Run one additional fresh Hold case, close the application during LIVE OBSERVED without clicking Emergency stop, and reopen in review mode. A graceful controller shutdown closes the native control pipe: expected reason disconnect, RECOVERING / UNKNOWN, no active leases, no UI stop confirmation, and verified exit if reconciliation succeeds. Abrupt termination can instead leave exit unconfirmed; preserve records and never replay the same run.

### Failure handling and scope

The controller retains the host pipe and polls every 50 ms even without UI polling. Native code independently verifies AppContainer token/no capabilities, job membership and resource limits, limits count to 5 seconds and hold to 20 seconds, checks CPU user time and handles stop/EOF. Success requires the designated exit code, zero active and assigned processes and an empty PID list, native profile cleanup, identical fixture and helper hashes, fixture cleanup and evidence byte/hash readback. Stop signals the native host before a potentially blocked SQLite write. Failed durable stop or missing evidence is not a success acknowledgment. If stop wins before count completion, the task remains UNKNOWN. Host EOF/kill fallback is not a guarantee that an arbitrary orphan has been reconciled. If anything fails or is uncertain, retain fixture, run directory, native.log, journal and console; do not retry the same run. No code launches on reopen.

The report distinguishes UI stop signaling from shutdown/EOF and natural deadlines. The completion test exercises durable evidence and rejects a modified artifact. No elevated lab privileges, new firewall rules, app-level network access, or production permissions. This is application-triggered fixed synthetic worker execution in the owner-prepared debug lab, not general dispatch. Release build opt-in is rejected. Native source and binary hashes are recorded from the owner checkout/compiler; same-user modifications and install ACL/TCB protection remain outside this test. No production gates closed. Verify actual Windows runtime and UI before marking 6E accepted.

### 6E UI correction after first Hold run

At b23c318cb064ab0dd19fd0f3ccae5f4489bad21c the owner observed a completed count and a separate hold terminated by the native wall watchdog (run 39d51c8432524ef38fb06cd614ce353d). That hold showed RECOVERING / UNKNOWN, zero active leases and verified exit, but did not confirm a UI stop. The original button was above the monitoring panel and could scroll out of view; actual click timing was not recorded. The UI now uses a persistent sticky safety bar with a live observation label and separate stop-request feedback, available during launch and scrolling. The same stop request handler, controller, watchdog budgets, native worker and journal rules are unchanged. The unused test-only params import is also scoped to tests. Preserve the original count and watchdog evidence, and run a fresh Hold experiment; never replay the prior run. A passing UI-stop case must have native reason stop, stop_origin ui and stop_confirmed true, not merely an acknowledged request or a wall termination.

### 6E owner acceptance record — 2026-11-25

Scope: fixed synthetic count/hold actions on the owner's Windows test device, debug-only one-shot activation. The initial implementation commit b23c318cb064ab0dd19fd0f3ccae5f4489bad21c passed 29 ordinary Rust tests, three ignored by design, baseline integration, explicit stop lab (30 ms), and frontend build. The sticky safety bar revision 43c29aac77accf6893ad2fa92a5e4f93ab155374 passed 29 ordinary tests and frontend compilation, with no previously reported unused-import warning. The native worker source is identical between these two revisions; its verified Windows CRLF SHA-256 is 1b1d754c3809a9ac6b3df428f6cd23f57f8a1e7a6c90185fac3877a6118270e9. Compiled helper hashes are owner-reported, not independently reproduced.

| Case | Run ID | Native termination reason | Owner evidence SHA-256 | Observation |
| --- | --- | --- | --- | --- |
| File count | 9f51e8d453c84e27a77cab312c64cc18 | count | fc5eb783cf9110243b35dd7c0b010e7dd4ee5133835732428e1ba59fbdfbdcb7 | 3 files, 414 ms, COMPLETED / CONFIRMED, zero leases or unresolved operations |
| Wall watchdog | 39d51c8432524ef38fb06cd614ce353d | wall | 60c2a805331ba451f59c590e01d5952b3ffad4742a9e4ea20d898302a82d6be6 | 20,346 ms host lifetime, RECOVERING / UNKNOWN; not a manual stop pass |
| UI emergency stop | 95566a3d221e4fb3aef122b27d3f5900 | stop | 0156762c1999c4be6c8e3eac6936ef46ce374e50e4c85808b673db03e0737088 | 65 ms, stop_origin ui, stop_confirmed true |
| Graceful window closure | d1494f3a73be412d896c38ea710726b6 | disconnect | ecac4c3178018dc0ffc2caed994b2d54e8d0a806ff2666216aef322e9d730eef | 89 ms, stop_origin shutdown, stop_confirmed false as expected |

All four reports contain verified token/job observation, designated exit code, zero active/assigned/listed processes, successful profile and fixture cleanup, and identical before/after fixture hash 1d3a2b60a58a405696fddace5f6a2939c5e5f0ffea2806ec615b632534eeace1. Review-only reopening of the completed count, UI-stopped hold and disconnected hold preserved their states and displayed matching evidence digests without a Start control. The stopped and disconnected holds preserved the SET latch, generation 1, zero active leases and one unresolved operation. The ordinary dashboard screenshot showed general dispatch and the execution lab locked with the existing four requests BLOCKED; automated blocked-submission and unarmed IPC rejection tests also passed. No fresh ordinary UI submission was separately evidenced by the final screenshots. Review-only means no new launch authorization; startup reconciliation may still update journal metadata. Controller stop latency excludes browser/controller queue latency. Review relies on owner-supplied logs, JSON and screenshots; this is not an independent hostile-code certification or a proof of all crash paths.

Disposition: PHASE_6E_SYNTHETIC_LAB_ACCEPTED. No executable changes in this acceptance record. Preserve all original reports, including the unsuccessful manual-stop attempt that ended by wall watchdog. No general dispatch, resume, production security or release gates are closed. Phase 7 may introduce separately gated, local synthetic model evaluation only; real project access and model-driven execution remain prohibited until their own prerequisites are reviewed.
