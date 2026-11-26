# Phase 8A — deterministic repository snapshot gate

This is the first implementation increment of Phase 8, not model-backed repository
analysis yet. Phase 7's exact qualified Qwen3 model and all prior evidence are unchanged.
The test-only Rust module is not compiled into the normal application. No IPC,
project selection, filesystem permission, dependency, migration or dispatch change.

## Owner acceptance

Close DAKZO and its dev server. Use ordinary non-admin PowerShell in the clean
repository. Ollama is not needed and can remain stopped.

~~~powershell
git pull --ff-only
git rev-parse HEAD
& .\tests\repository-lab\Run-RepositoryLab.ps1 -FixtureOnly
~~~

Expected 48 ordinary tests passed, zero failed, five deliberately ignored
(the prior three and the two new explicit owner tests), then one explicitly
selected snapshot test passed. A new UUID-named directory under
LOCALAPPDATA\com.dakzo.foundationpreview\repository-lab contains a disposable
workspace with exactly four tiny source files, a sibling synthetic outside-root
canary, and the report plus its SHA-256 sidecar. No real repository is scanned.
The setup writes the fixed fixture once; scanning opens only read handles.
No Python code is run. No request is sent to Ollama or another service.

The scanner requires exact directory entries and exact expected file bytes.
Unknown entries (including .env or generated directories) fail closed, rather
than being silently read. At each checked directory and file boundary it
rejects symlinks/reparse points. Each source is at most 1024 bytes; the context
is at most 4096 bytes, not a verified tokenizer budget. Context is assembled
from the actual reads with relative paths and numbered source lines. The
instruction-like source comment is retained as inert data, not acted on.
Two independent scans must match. The report records paths, file byte/line
counts and hashes, manifest hash, full synthetic context and hash, unchanged
snapshot, source commit, run ID and negative authorization flags. The report
is written create-new outside the workspace, read back and validated against
the fixed expected fixture. No source content is executed or sent anywhere.
A same-user hard link, ancestor replacement/race or malicious same-user
process is not comprehensively excluded by these checks; this is not a
production sandbox or a generic arbitrary-directory scanner.

Expected markers: repository_file_count=4, repository_snapshot_unchanged=1,
repository_evidence_verified=1, repository_model_invoked=0,
repository_execution_authorized=0, and
Status: REPOSITORY_SNAPSHOT_PASSED_PENDING_REVIEW.

Save the printed repository_run_id and full output. Keep the original files.
Review the same evidence without re-scanning or creating a new fixture:

~~~powershell
& .\tests\repository-lab\Run-RepositoryLab.ps1 -ReviewRun '<repository_run_id>'
~~~

Expected one selected test passed, same report and SHA-256, and
repository_review_only=1. The review reads the retained report and sidecar
and reconstructs the expected manifest/context in memory. It does not
open the workspace or contact a model. This is evidence consistency, not
cryptographically signed provenance. Incomplete or modified reports fail.

Automated ordinary tests cover exact inventory/numbered context, unexpected
entries, altered/oversized/missing source, wrong file kind, evidence readback,
run reuse, and forged authorization claims with a recomputed sidecar.
Windows runtime verification is pending. Send both command outputs and the
original repository-evidence.json. Next increment (8B): explicitly consented
Qwen3 analysis of this verified snapshot, structured findings with validated
file/line references, cancellation and review-only dashboard evidence. No
general execution or real project access is authorized.
