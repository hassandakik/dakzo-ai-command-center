# Approved Python runtime installation — 2026-12-08

Owner explicitly approved Section A of `docs/G02-EXACT-ACTIONS.md` at
`0fcb892a1c2dbebf2cdc61db3823f12bb44b2428`. This record is an engineering observation
of that authorized installation, not an independent qualification, signed grant,
F00 method approval or protected pre-run record.

## Verified source and installation

- Exact installer: `https://www.python.org/ftp/python/3.14.10/python-3.14.10-amd64.exe`.
- [Official release metadata](https://www.python.org/downloads/release/python-31410/)
  rechecked before execution; published and downloaded SHA-256 both
  `92480239264744fe0386a1bd8275786fefa126e3129e56a68e22b52c73329965`.
- Windows Authenticode status **Valid / Signature verified**, checked again
  immediately before execution. Publisher `CN=Python Software Foundation,
  O=Python Software Foundation, L=Beaverton, S=Oregon, C=US`; signer thumbprint
  `6C435B1CAA2CA423A76C14A6693CD55644C8B4D6`.
- Exact destination: `C:\Users\firas.HASSAN\AppData\Local\Programs\Python\Python314-DAKZO-F00`.
  Destination initially absent; staging/destination ancestor reparse checks passed.
- All approved installer options preserved. Current-user token checked non-admin;
  installer log reports `WixBundleElevated = 0`. Exit **0**, restart **None**.
  Only `core_JustForMe`, `exe_JustForMe`, `dev_JustForMe`, `lib_JustForMe` executed,
  each result `0x0`. No download/elevation event appeared in the inspected installer
  log. No package manager, extra package/model download or system-security change
  was invoked. This is installer evidence, not a network packet-capture claim.
- User and machine PATH compared before/after: both exactly unchanged.
  Launcher, associations and shortcuts were disabled by the approved options.

## Runtime verification

Ran the installed **absolute executable path** with `-I -B` and a stdin check:
version **3.14.10**, pointer width **64 bits**, isolated mode enabled. Standard
library imports included JSON, hashlib, datetime, SSL, SQLite, ctypes, subprocess,
pathlib, tempfile, os, re, platform and zipfile. Synthetic checks passed for JSON
round-trip, known SHA-256 vector, microsecond-aware ISO time and in-memory SQLite.
`pip` module absent. No hardware query or external request was made by this check.

Existing `C:\WINDOWS\py.exe -3 -I -B` independently selected the exact approved
executable and version. Collector was **not imported, executed or self-tested**.
Initial sandbox launch was inaccessible; an outside-sandbox non-admin check then
hit PowerShell native `-c` quoting. Passing the same check via stdin corrected
that command error; final absolute-path and launcher checks exited 0. Those
earlier failed invocations are not reported as passing tests.

Installed `python.exe` SHA-256:
`d718435b892db4ad5b547d12fec61be7baa7faf7a58d857ea58053be24c7a000`.
Private main installer log SHA-256:
`dca6b8ce3c8cd92a6a73c01242dba7073f69adf14bd6913c131157a665d300fb`.
Installer and logs remain under `%LOCALAPPDATA%\DAKZO-F00-Runtime-Setup`;
they are not in Git or the reviewer archive. The approved exact-instance uninstall
procedure remains available; no rollback was necessary or performed.

## Gate impact

**Python runtime absence resolved.** F00 itself remains blocked on independent
method review, exact owner method approval and genuine protected pre-run recording.
Method/collector bytes and expiry were not changed; the method still expires
2026-12-09 08:36:50.500723 UTC. Runtime installation consent does not grant collector
execution. If the method expires, preserve it and issue a separately reviewed
fresh packet, never edit an existing permission into apparent validity.

G02 remains **0 satisfied, 0 pending-actionable, 61 blocked** direct prerequisites.
Batch 1 remains partial/unqualified; Batch 2 is not cleared. Production code,
all 235 requirements and existing bootstrap tools were unchanged. No redundant
validator or production regression rerun was added by this preparation.
