# Phase 11B v3 — Cargo JSON artifact verification

The v2 run e2b8a2b9046e4b688daae9b80dcf7089 completed all 17 native broker actions and all four loopback cases, including reftable Git commit/readback. Its Rust owner test failed with NotFound and the 11A receipt remains dispatch_rejected_or_uncertain. The old verifier expected intermediate metadata in debug/deps, a layout changed in Cargo 1.100. The exact missing path was not captured; this is the strongly supported diagnosis, not a retroactive pass. Both prior failed evidence inventories are pinned and rechecked (77 and 80 files).

V3 adds --message-format=json to the same restricted Cargo check; verifies one fresh lib compiler-artifact and successful build-finished record for the exact staged fixture, a plain, bounded, nonempty rmeta file inside the approved target tree; retains metadata bytes and a hash-bound JSON record outside the restricted worker's writable scope; and independently rechecks those bytes in the PowerShell runner. The four new ordinary tests exercise both layouts, missing/stale/duplicate artifacts, path scope, and durable evidence. Git reftable commands, AppContainer, Job Object limits, guard and network probes are unchanged. The fixed owner test summary now requires 304 filtered tests, not the stale 299. A new Rust executable must be compiled and pass all 305 registered tests (240 ordinary, 65 ignored); old test evidence remains historical and is not substituted for the new regression. Fresh approval is required. No production execution or network authorization.

## Owner commands

Use ordinary PowerShell, DAKZO closed. Extract the checksum-verified kit outside accepted worktrees to a NEW directory. Run `& "$kit\Run-Phase11BQualification.ps1" -PrepareConfirmed`. Send the preparation ZIP, new run and exact plan SHA256. Do not execute before reviewing the new plan. After explicit approval, use `-ExecuteRun <new run> -ApprovedPlanSha256 <new hash>`. Upload final evidence. Do not replay consumed runs. Preserve previous failed evidence and temporary candidates.

## Limitations

The Rust/C++ and PowerShell changes are statically reviewed here; Windows compilation and runtime are pending. Full external network isolation, arbitrary repository support, Cargo test linking/execution inside the boundary, live application execution and production containment are not qualified. Reftable-based fixture only. No repository push, merge, deployment, elevation or permission relaxation. This is a bounded fixture qualification, not a production sandbox.
