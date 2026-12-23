# Continuation checkpoint, 23 December 2026

Branch `development/autonomous-engine`. The verified source commit is recorded in `docs/register/requirements.json`.
Earlier checkpoints stay valid as history.

## State

- The chat application, roadmaps, backups, document and web reading, notifications and the final Windows test are in place, as are chat import, memory checks, the daily summary, project checks, the app lock, browser testing, second reviews before commits, migration tests on throwaway data, protected rules for critical files, handovers to another AI, measured suggestions from corrections, power profiles, heat protection, simple merge conflicts and the search for unused code.
- The online part of the project check (osv.dev and GitHub) was tested against simulated answers only: the build machine cannot reach osv.dev.
- Registers: `docs/register/requirements.md` (original 235) and `docs/register/ui-requirements.md` (new interface requirements, kept separate). Rebuild them with `python3 docs/register/build.py <commit>`; it checks every ID, file and test name.
- "Implemented" means built and tested on Linux. **Nothing has run on Windows.** No gate decision or independent review is claimed.

- The saved-data format is now version 5. Older data is upgraded on opening, with a copy kept, and backups from version 2 on can still be restored.

## Checks

| Check | Command |
| --- | --- |
| Interface | `npm test` |
| Rust | `cargo test --locked --manifest-path src-tauri/Cargo.toml` |
| Whole app | `tests/e2e/app.mjs`, needs tauri-driver and WebKitWebDriver |
| Final test program | `cargo test` in `tools/windows-test`, then `tests/e2e/final-test.mjs` |

76 Rust tests are skipped without Podman or Windows. Six `qualification/f00` tests stop outside Windows.

Solved: about once in 70 whole-app runs, text entered by the test was missing from the message box. The test driver's script could start while React had a redraw queued, which then ran inside the input event and restored the old text. The test now enters text in a task of its own. The application was not at fault.

Do not set new `DAKZO_…` environment variables for tests: the controller refuses to start when it finds one it does not know.

## Findings since docs/G02-REASSESSMENT-9216e58.md

| ID | Now | Reason |
| --- | --- | --- |
| CI-01 | Partial | Workflows exist. GitHub refused to start them because of the account's billing state. They stay off until the repository variable `CI_ENABLED` is `true`. |
| N-04 | Partial | Chat edits, commits and pushes check the stop again after approval and before the effect. An effect already under way cannot be undone. |

All other findings are unchanged. They need protected Windows identities, an independent store for the safety records, or an eligible independent reviewer.

## Blocked outside the software

1. Windows results from the owner's laptop.
2. GitHub billing state, for CI.
3. An eligible independent reviewer and the G02 decisions.
4. Official provider access, for cloud AI.
5. The F08 gate and a private network, for phone and remote use.
6. A code-signing certificate, which costs money.

## Next buildable work

Requirements marked `not_implemented` in the register, for example synthetic database migrations (R06-14). An update check (R08-26) needs a signing key that only the owner can create. Finding unused code and holding back background work are done in part.
