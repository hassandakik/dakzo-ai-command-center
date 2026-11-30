# DAKZO qualified development and locked owner preview

Snapshot date: 2026-11-30. This is a source synchronization, not a new qualification or production release.

## Branches

- `main` and `development/phase11e-qualified`: accepted Phase 11E development source (108 original candidate files). The historical fixed labs and coding implementations are retained; do not treat the development branch as an unrestricted execution product.
- `release/locked-preview-v0.1.0`: Phase 11F v3 locked preview source (109 original candidate files). The release uses a separate app-data identifier, restricted controller and six-command WebView allowlist. It exposes status, blocked sample request registration and the safety latch. Model inference, repository edits, shell commands, Git remotes and experimental labs are disabled.
- `v0.1.0-locked-preview`: source tag for the accepted locked Windows owner preview, not a production release.

## Qualification evidence

| Checkpoint | Bounded result |
|---|---|
| 11A | Central authorization and audit/replay controls; accepted recovery review |
| 11B | 17 fixed native operations; four loopback controls; 240 ordinary tests passed |
| 11C | Eight disposable crash scenarios; 245 ordinary tests passed |
| 11D | 250 ordinary tests and six polling tests; synthetic query VM work 300312 to 910; 600 to 100 in-memory request frames |
| 11E | 258 ordinary tests, 14 live debug-controller cases and eight recovery cases passed |
| 11F | 261 ordinary tests, 18 live release-controller cases, six polling tests and two GUI launches passed; install/retire/restore qualified |

These are recorded results of the original bounded owner-run qualifications, not new test results for this synchronization. Full manifests and exact expected test inventories are in `qualification/accepted/`. Compare SHA256 against the original qualified manifests; qualification/support documents added to this repository are not part of those original candidate inventories. Generated schema files in source reflect the original pre-build snapshot.

`qualification/owner-kits/` retains selected original runner sources, fixtures, overlays, test and source manifests. It is a reference collection, not a standalone replacement for the original hash-pinned owner kits. Those historical runners need the original local evidence, toolchain and kit files. See each ARCHIVE-REFERENCE.json. Raw runtime archives, databases, user profile information and binary outputs are intentionally not added. Original accepted/failed evidence stays local.

`release/locked-preview/RELEASE-IDENTITY.json` records the exact qualified package and executable hashes. Keep the original package locally. No unsigned executable or new GitHub release asset is published by the sync. The included installer source is a reference; it requires the original verified package payload.

## Open risks and release limits

The package is unsigned. Same-user authentication, authorization history protection across restart, independent stop under load, production containment, current dependency advisory audit and hostile-renderer security remain open. General-purpose autonomous coding is not qualified or enabled in the packaged preview. No production release, external transmission of source by the app, or unrestricted execution is authorized. The preview has a known cosmetic stale connection notice and release-build unused-code warnings. The security audit is internal, not third-party certification.
