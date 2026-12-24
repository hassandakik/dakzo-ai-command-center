# G02 evidence inspection implementation plan

> Execution: native, continuous, as explicitly requested by the owner. No new
> design-approval pause. This is read-only qualification support, not a production
> authorizer or permission to run gated prototypes.

**Goal:** inspect all 61 direct prerequisites and all dependency alternatives,
reuse authentic historical evidence within scope, and consolidate external actions.

**Architecture:** Node standard-library inspection of the SHA-256-pinned C9 graph;
no dependencies, network, execution, signing or admission of claimed PASS records.
The existing production application is unchanged. The exact original graph is
local-only; commit the inspector, tests and minimized assessment/owner package.

**Spec:** accepted C9 START_HERE.md, BENCHMARK_AND_NA_CONTRACT_C9.md and
EFFECTIVE_GATE_GRAPH_C9.json; docs/BATCH1-CONTINUATION.md.

## Constraints and review focus

- Preserve all 235 requirements, original gate timing and both disjunction branches.
- Reject changed graph bytes, missing dependencies, cycles and malformed branches.
- Do not confuse graph status strings, signatures in fixtures, or historical
  design acceptance with independently authenticated runtime decisions.
- Inspect the complete G02_PRE_MAJOR closure, including PRE_MAJOR_EVIDENCE.
- Bound reads; do not execute archive scripts or output private raw owner evidence.
- Keep main untouched and the default push URL DISABLED; only the explicitly
  authorized normal development push may use the repository URL.

## Task 1 — pinned dependency inspector

Files: qualification/g02/inspect.mjs; qualification/g02/inspect.test.mjs.
Interfaces: parsePinnedGraph(bytes), inspectGraph(graph, roots), summarize(graph).

- [x] Write behavioral tests: all AND/OR alternatives, deduplication, exact roots,
  malformed/unknown edges, cycles, exclusion preservation, changed-byte rejection,
  no authority from PASS strings, and bounded file reads/CLI rejection.
- [x] Observe failing assertions against minimal stubs (eight core tests).
- [x] Implement deterministic graph traversal, report/query CLI and bounded input.
- [x] Run the complete new inspector suite, then the actual pinned C9 graph.

## Task 2 — evidence reconciliation and consolidated action package

Files: qualification/g02/README.md, docs/G02-OWNER-ACTION-PACKAGE.md,
docs/g02-prerequisites.json, docs/g02-evidence-reuse.json.

- [x] Verify archived evidence hashes against accepted references, without
  rerunning the historical labs or collecting unauthorized device facts.
- [x] Reconcile current prerequisite observations, owner-only work and independent
  reviews against each exact direct prerequisite and its transitive closure.
- [x] Generate the 61-row assessment from the inspector and preserve all alternatives.
- [x] Create one sequenced owner/reviewer package with exact artifact references,
  reuse limits and permission boundaries; no blank signed or pre-approved records.
- [x] Review changes and run only relevant new checks; production 476-test baseline
  stays historical because production source is unchanged.
- [ ] Commit locally; check remote ancestry and normal-push development only;
  verify the exact remote commit and unchanged disabled default push URL.

## Ledger

- Started clean at fe4cca89b51b992bb1ae6c2795260f5b28cf0b3b.
- Explicit URL backup succeeded; remote development was absent and now matches base.
- C9 graph digest verified; preliminary closure: 7,624 nodes, all alternatives.
- Ruling: use existing Node, not install Python or dependencies. Python launcher
  found but Python 3 absent; no inventory collector is run.
- Ruling: retain the requested development checkout and existing local evidence;
  no worktree reset, branch switch or skill scratch cleanup is necessary.
- Nine new tests passed; snapshot exactly matches pinned-graph output, 61 direct
  prerequisites / 7,624 closure nodes / 112 intersecting exclusions. All 235
  crosswalk IDs remain unique; source, dependencies and reconciliations unchanged.
- Eighteen historical reference hash comparisons matched. F00 method/collector
  hashes also matched; missing exact-method/protected records remain explicit.
- Read-only Podman availability checks completed after correcting one unsupported
  template field; no container, collector, model or prototype was executed.
- Fresh read-only engineering review found no Critical/Important/Minor defect;
  independently confirmed the nine-test suite, 61/7,624 graph totals and snapshot.
  Rulings on exclusions: protected evidence admissibility and runtime qualification
  stay blocked; historical byte identities were checked by the executor, not
  rehashed by the reviewer; 476 results remain historical; Git synchronization
  is executor-owned and verified after the checkpoint. No exclusion is gate credit.
- Limited credential-pattern screen: zero matches in the seven new files.
  Main and default push configuration remain unchanged. Final commit and remote
  readback are recorded in the handoff rather than predicting a commit identity.
