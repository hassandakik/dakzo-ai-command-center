# Emergency stop reassessment, 22 December 2026

Source review of the 36 OPEN items from f2a3366808518f165bac3c880bfe92801cd60b04 against 9216e58ee489ac7970d2892247fa8c56f97469dd plus the accompanying ledger changes. Addressed refers only to the specific code defect in the named scope. Partial means a concrete mitigation exists with an unresolved part. Open includes missing operational evidence. No independent sign-off, Windows execution or gate credit.

| ID | Disposition | Evidence and limit |
| --- | --- | --- |
| STOP-1 | Partial | qualification/stop/guard.py models two guards. The desktop does not launch a protected watchdog. |
| STOP-2 | Partial | qualification/stop/matrix.py exercises disposable job trees. Real worker and descendant containment remains unproven. |
| STOP-3 | Partial | controller.rs and development/mod.rs reconcile marker and journal with incident IDs. No atomic protected store covers both. |
| STOP-4 | Partial | ledger.test.mjs exercises rollback against a surviving custodian. The real custodian is absent. |
| STOP-5 | Open | rearm-model.test.mjs keeps dispatch disabled. No real one-use owner grant or release path. |
| N-01 | Addressed | main.rs moves blocking work off the UI and provides a separate stop path. No production latency guarantee. |
| N-02 | Addressed | Controller monitor and outside_marker_cancels_without_status_lock cover external stops in the desktop. |
| N-03 | Addressed | journal_restores_lost_or_unwritten_marker covers marker loss. Controller loss denies admission. Joint rollback remains separate. |
| N-04 | Partial | rollback, approve and export check the gate at admission. This cannot undo an already admitted filesystem effect. |
| N-05 | Addressed | supervisor.rs stop_incident deduplicates replay of the same incident. |
| N-06 | Addressed | supervisor.rs distinguishes EMERGENCY_STOP from STARTUP_RECOVERY and reports the incident. |
| N-07 | Partial | main.rs invokes recover_containers. Recovery on launch cannot guarantee termination while the app is down. |
| N-08 | Addressed | src/main.tsx disables Emergency stop only while stopping. |
| N-09 | Open | No verified integration of native/appcontainer_runner.cpp as a protected execution boundary. |
| N-10 | Addressed | main.rs starts pending and requires controller availability and desktop_lock before admission. This covers a shared data directory. |
| RM-02 | Open | The model's local spent table can roll back with its database. No external high-water mark enforces consumption. |
| RM-03 | Partial | Snapshot and synthetic lifetime bounds exist. Observations still come from a fixture. |
| RM-04 | Addressed | Restart tests detect removal of either early check, loss of the private copy and weaker synchronous settings. No power-loss claim. |
| RM-05 | Addressed | SPENT_NOT_RESTARTED persists after post-commit denial. REARM-RECOVERY.md forbids replay. |
| L-01 | Addressed | ledger.mjs checks intent order and latches STOP during append and replay. No REARM. UNKNOWN and revocation remain recordable within capacity. |
| L-02 | Partial | Count and byte tests reserve one record per safety kind. An exhausted reserve still needs protected rollover. |
| L-03 | Open | Ledger v1 lacks generation and resource bindings required by the downstream authority contract. Do not translate receipts as grants. |
| L-04 | Open | Full replay still occurs on both sides of the durability barrier. No protected incremental checkpoint. |
| L-05 | Open | Root migration still requires a reviewed recovery protocol. No unilateral key replacement. |
| T01 | Open | F00_METHOD_DRAFT.json has null validity and nonce. The previous method expired on December 17. |
| T06 | Partial | Stop comparison rejects paired rollback with a fresh third observation. No live independent retention or enforcement. |
| T08 | Open | authority.mjs checks schema 6 and cannot admit protected C9 decisions. |
| SERVICES | Open | Account preparation and disposable guards do not establish service identities, ACLs or protected deployment. |
| WIN-01 | Partial | ACCOUNT-CORRECTION.md runs preparation before creation and readback after. Partial creation still needs protected recovery and real validation. |
| WIN-02 | Partial | Standing directive forbids both historical blocks. They remain copyable as hash-bound historical evidence. |
| DOC-01 | Addressed | AGENTS.md and standing directive agree on hassandakik/dakzo-ai-command-center and the development branch. |
| CI-01 | Open | No tracked GitHub Actions workflow in the reviewed tree. External checks were not verified. |
| B-01 | Open | Proposed clarification has no adopted protected decision record bridging initial enrollment through F00. |
| B-03 | Open | Draft authors cannot independently approve their own text. No eligible replacement evidenced. |
| B-04 | Open | Reviewer eligibility requires an evidenced owner determination and protected enrollment. Session separation alone is insufficient. |
| G02-STATUS | Open | No protected qualification decision or production authorization. Keep execution blocked. |

## Verification and compatibility

Node v24.24.0 ran all 90 ledger tests successfully on Linux with synthetic keys and SQLite. New cases cover STOP across reopen, ordered intent transitions, rollback of a rejected duplicate preparation, and rejection of an authenticated orphan send on recovery. Other rows are source assessments or refer to prior evidence. No live Windows or cloud trial was run in this reassessment.

A historical chain with newly forbidden transitions will fail verification. Preserve it unchanged for independent reconciliation. Never erase, reseed or bypass the lock. The offline ledger supplies no external enforcement. Existing signed formats and historical packages remain unchanged.

## Follow-up from 5b9eef60e256fabf009399e724feeb315207df35

The original table above records the earlier assessment. The following changes supersede those rows for the offline candidate only. All 25 remaining findings still require work or evidence. There are now 13 partial and 12 open.

| Finding | Updated disposition | Remaining evidence |
| --- | --- | --- |
| RM-02 | Partial. A second file retains consumption across host restoration and abrupt exit before the host commits. | Both files can still be rolled back together. Require an independent register and real recovery trial. |
| RM-03 | Partial. The exact grant must exist in the retained fixture even if the request and observation agree. | Live identity, clock, quiescence and revocation observations remain unauthenticated. |
| L-02 | Partial. Reopening now refuses histories that bypassed the reserve or used one reserved kind twice. | Preserve refused stores for reconciliation. No protected rollover at absolute capacity. |
| L-04 | Partial. Each replay parses each envelope once and reuses at most 128 parsed public keys. Signature and authority checks still run every time. | Replay remains linear. No hosted performance qualification. |

On Linux with Node v24.24.0, 92 ledger and 21 restart tests passed. No protected records, host setup, inventory collection or live service changes occurred. The first external dependency is an eligible non-authoring reviewer and an independently administered recording arrangement for initial decisions. Never use either historical Windows account block or the expired F00 method.
