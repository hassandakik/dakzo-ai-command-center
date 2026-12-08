# Batch 1 development checkpoint — 2026-12-08

This is bounded maintenance of existing v0.2.0 functionality under the owner's
Batch 1 directive. It is not formal acceptance of original Phases 13–15.
Major implementation remains gated by G02. No gate evidence is synthesized.

## Requirements and gate reconciliation

Located the original v1 and v2.1 engineering archives and the accepted Phase 12
C9 archive in the owner's DAKZO project materials. Reviewed the repository's
historical Claude audit, accepted qualification manifests/review references,
v0.2.0 release documentation, v2.1 roadmap/security/provider contracts and C9
owner acceptance and independent verdict. Source archives remain unmodified
and private; no raw owner runtime evidence is added to Git.

Verified SHA-256:

- C9 candidate: `526a12e51a1e6e6a778e86357113985b655880d2691b9c506ea77442b1a14fef`.
- C9 independent review: `f3b11b0f217206373ee4add4e3153f3bcb99f7b44b8b352f33693dabc8659240`.
- Owner record binds the effective graph to `faee008ff16e0d189dbdc6a11f86d1106053c0fde76fb477a958113d6fe8b536`.

G00/G01 design verdicts are PASS and the owner accepted that exact design on
2026-12-02. The acceptance explicitly states: “Applicable G02 feasibility
requirements and separate owner authorization must be satisfied before Phase
13 major implementation.” Protected gate recording and G02 remain pending in
that record. The current directive supplies implementation authority but
expressly preserves mandatory prerequisites; it is not a G02 waiver. No later
G02 acceptance record was found in the identified project materials.

The located original roadmap uses 00–23: original 13 is Recovery hardening,
14 is Memory and context, 15 is Research/docs/personal assistant. The current
directive's Security/Containment/Providers labels are treated as workstreams,
not a silent replacement of original phases. Its asserted 25-phase numbering
and Phase 24 final qualification were not verified in the located original
roadmap. Original obligations and early gates remain in force. The C9 record
reserves Claude for the final comprehensive product audit; no such audit is
claimed here.

## Security maintenance (directive Phase 13 workstream)

- Exact path validation rejects dot/repeated-separator/trailing-separator aliases
  before platform normalization, preserving protected-path and duplicate checks.
- Rejects Windows device aliases including superscript COM/LPT names, control
  characters, alternate streams and invalid filename metacharacters.
- Model-generated edits cannot target agent/security instructions, Git/agent
  configuration, Tauri capabilities or Tauri permissions.
- Edits publish through a flushed temporary file. Replacement changes the
  directory entry instead of truncating a hardlinked original. Creation uses
  atomic no-clobber publication. A changed target aborts publication.
- Shared redirect checks reject all Windows reparse tags at inspection time.
  Root/ancestor checks protect project inspection, copy, context reads and edits.

The original four regressions all failed before the fixes and passed after them.
A real Windows junction-root regression also failed before correction. All five
pass in the fresh main Rust regression: 431 passed, zero failed, 78 ignored.
`npm.cmd test`: 20 passed, zero failed. `npm.cmd run build`: TypeScript and Vite
passed. The auxiliary Rust suite passed all 11 tests with zero failures or ignored
tests. Rust commands used `--locked --offline -- --test-threads=1`; existing
unused-code warnings remain. Counts above are one full run, not sums of reruns.

Limits: per-file atomicity is not a whole-batch transaction; existing checkpoint
rollback remains responsible for batch recovery. Checks between filesystem calls
do not establish resistance to an adversarial same-user process racing ancestor
replacement. Strong principal isolation/human-presence approval and protected
audit storage remain unqualified. No new credential store or cloud adapter was
enabled.

## Recovery maintenance (directive Phase 14 workstream)

- Launch consumes its preparation token under the controller lock that reserves
  the active run; failed/cancelled continuation requires a newly inspected source
  and fresh explicit authorization. Cancellation also revokes unused preparation.
- Desktop state clears consumed/revoked preparation and explains reauthorization.
- Durable-store create/open/read/write reject redirected roots and ancestors;
  transition reads inspect link metadata instead of following links.
- Added three regressions, each observed failing before correction. Strengthened
  the existing cancellation/recovery test to reject replay before fresh recovery.

Focused locked/offline Rust run: 8 passed, 0 failed, 0 ignored (504 filtered out),
including fresh-authorized continuation, restart recovery, unpublished journal
handling and a real Windows junction redirection. Frontend: 20 passed; TypeScript
and Vite build passed. These overlap earlier/final runs and are not additive.
No new containment backend or owner qualification is claimed. Existing fixed
offline rootless-Podman execution policy is unchanged. Journal path checks do not
provide protected storage against an attacker controlling the local account.

## Dependency finding

The current [GHSA-wrw7-89jp-8q8g advisory](https://github.com/advisories/GHSA-wrw7-89jp-8q8g)
still identifies `glib >=0.15.0,<0.20.0` as affected and `0.20.0` as patched.
The lockfile contains `glib 0.18.5`. It is transitive, not a direct DAKZO dependency.

`cargo tree --locked --offline --manifest-path src-tauri/Cargo.toml --target
x86_64-pc-windows-msvc -i glib` completed with nothing to print: glib is absent
from the configured Windows production dependency graph. Cached exact Tauri
2.12.7, tauri-runtime 2.12.4, tauri-runtime-wry 2.12.5, Wry 0.57.4 and Tao 0.37.3
manifests require GTK 0.18 on Linux/BSD targets. The lockfile chain includes
`tauri -> gtk 0.18.2 -> glib 0.18.5`, with parallel runtime/Wry/Tao GTK paths.
This does not remove the Linux/BSD advisory or qualify Linux execution paths.

The Linux target tree command stopped because offline cache lacks `atk 0.18.2`.
No dependency download, broad upgrade, advisory suppression or incompatible
glib override was performed. A 0.20 override cannot satisfy the 0.18 dependency
family. Compatible remediation remains open pending an upstream-compatible
upgrade/backport and Linux verification. Lockfiles are unchanged.

## Ignored tests

[Exact 78-test inventory](batch1-ignored-tests.csv) records each test, its source,
declared prerequisite, scope classification and disposition. These tests are not
passes. Historical owner kits require exact retained fixtures/evidence; internal
crash children must not be invoked independently. The retained repair test with
a host-code fallback is not safe to invoke under this batch's containment rules.
Live qualification requires applicable G02 evidence; ordinary regressions do
not substitute for that evidence.

## Source control constraints

Started with a clean local `main` at `72dd199`; fetched origin. Remote `main`
advanced to `56b8346` with README-only changes. Local and fetched development
started at `95ef2ea2e6ac00ab8f78357885eefbe8d612f2cb`. Switched to
`development/autonomous-engine`; stable branches, tags and releases remain
unchanged. Origin's deliberately disabled push destination remains `DISABLED`.
No alternate URL push will bypass it. A fresh `git ls-remote origin
refs/heads/development/autonomous-engine` returned no matching ref on 2026-12-08;
the remote development branch is absent, not a verified synchronized commit.
Verified commits remain local for an
owner-operated approved synchronization mechanism.
