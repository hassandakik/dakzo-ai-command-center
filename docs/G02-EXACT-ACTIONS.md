# Exact remaining actions — bootstrap increment, 2026-12-08

This supersedes the action details, not the evidence, in G02-OWNER-ACTION-PACKAGE.md.
No new broad inventory consent is requested. Nothing below is already approved.

## A. Python installation: one owner decision

**Operation/purpose:** download and install CPython **3.14.10, Windows x64**, for
the unchanged F00 standard-library collector. Static inspection found no external
packages or pinned interpreter version; `datetime.fromisoformat` requires at
least Python 3.7. Compatibility with this selected runtime is inferred from its
standard APIs, not yet execution-verified. Use the conventional installer, not
the install manager or Store. [Official release](https://www.python.org/downloads/release/python-31410/)
and [installer options](https://docs.python.org/3.14/using/windows.html#installing-without-ui).

- Exact source: `https://www.python.org/ftp/python/3.14.10/python-3.14.10-amd64.exe`.
- Published SHA-256: `92480239264744fe0386a1bd8275786fefa126e3129e56a68e22b52c73329965`.
  This is the official page's digest, not a claim that bytes have been downloaded.
- Stage installer/logs under `%LOCALAPPDATA%\DAKZO-F00-Runtime-Setup`; refuse
  existing conflicting files/reparse paths. Verify SHA-256 and valid Windows
  Authenticode chain with Python Software Foundation publisher before execution.
  Mismatch, unverifiable signature or unexpected publisher means stop.
- Destination: `C:\Users\firas.HASSAN\AppData\Local\Programs\Python\Python314-DAKZO-F00`.
  Refuse an existing installation at that destination rather than overwrite it.
- Permissions: normal current-user installation, per-user registration and
  installer cache/log writes only. Download this one official installer over
  HTTPS; no pip, packages, models or other component downloads. If installation
  requires elevation, additional download, reboot or system-runtime changes,
  stop and report the exact prerequisite; this request does not authorize them.

Frozen installer options (with the exact destination and local log path above):

```text
/quiet InstallAllUsers=0 Include_launcher=0 InstallLauncherAllUsers=0
Include_pip=0 Include_test=0 Include_tcltk=0 Include_doc=0 Include_tools=0
Include_dev=1 Include_exe=1 Include_lib=1 Include_debug=0 Include_symbols=0
PrependPath=0 AppendPath=0 AssociateFiles=0 Shortcuts=0 CompileAll=0
TargetDir="C:\Users\firas.HASSAN\AppData\Local\Programs\Python\Python314-DAKZO-F00"
/log "C:\Users\firas.HASSAN\AppData\Local\DAKZO-F00-Runtime-Setup\install.log"
```

**Risks:** a new executable/runtime and per-user registry/cache footprint; possible
installer failure. No PATH, launcher, security-policy or file-association change
requested. **Evidence:** actual downloaded digest/signature, installer exit code,
installed absolute-path version, standard-library import checks and launcher
resolution. Keep logs private. Do not run the hardware collector as an install test.
**Rollback:** if newly installed and unused, uninstall this exact 3.14.10 instance
through its installer/registered uninstall entry; never remove another Python.
Retain failure logs; remove only newly created setup files after owner confirmation.
**Required action:** owner approve or decline this exact download/installation.

## B. Independent bootstrap review and real enrollment inputs

**Operation/purpose:** eligible reviewer reviews the exact source/tests listed in
`qualification/g02/bootstrap-review-manifest.json`, the accepted C9 candidate and
its inherited R6 sections 1–3/5–6 and C8 C02/C03. The new code is offline review
infrastructure, not a protected service or a qualified decision verifier.

**Scope:** strict integer-profile canonical JSON, Ed25519 signature checking,
exact R6 envelope bindings, supplied registry/revocation/eligibility/time/replay
checks, parent-reference equality and proposed single-step witness receipt
checking. CLI inputs are explicitly untrusted. Neither an exit code nor a valid
signature grants permission. Schema-9 subjects, complete recursive proof
admission, deployed registry retrieval, atomic nonce consumption, protected CAS,
durable replay and recovery are not implemented by this increment.

**Required reviewer action:** assess these exact artifacts, confirm the accepted
G00/G01 evidence's subject mapping, and freeze the enrollment/wire protocol before
real keys or OS bootstrap. R6 specifies canonical detached Ed25519 but does not
freeze a complete R6 signature-domain/registry/receipt wire format. The test
domains and minimal witness schema are expressly proposals, not new normative C9
requirements. Do not sign them as real decisions without that independent review.

**Required owner input:** designate an existing no-cost independent witness
destination/failure domain, protected confirmation session and key custodians,
or confirm that none is available. The inherited contract requires isolation
from the ordinary account/worker and host-disk restore; a repo-local JSON or
same-account service does not qualify. Do not provide private keys in chat or
this repository. Owner/reviewer retain custody and perform genuine identity
verification, public-key enrollment and approval themselves.

**Permissions/risks:** review only now, no account/service/ACL/firewall/key-store
changes, no private-key creation or signing by the agent. The destination and
protected principals are needed to produce a truthful exact installation request;
inventing them now would falsely claim an available security boundary.
**Expected evidence:** independent protocol/artifact review, exact topology and
public identities, separately authorized bootstrap installation scope, then
genuine enrollment/continuity records. **Cleanup:** no deployed state exists to
remove; reject drafts without changing accepted history. Synthetic test keys are
ephemeral in process memory and never included in the package.

## C. F00 exact method review/approval, after applicable recording exists

Preserve `Collect-DAKZO-F00.py` SHA-256
`7d76e63095bda6ac5371ce3f738bfb3fa25434db998870f57f9ad8343279dbf0`
and `F00_METHOD.json` SHA-256
`157da7ed5d2402d6eaa73f7140c11a0593e7269b3b81801f6d0d75d39837af8a`.
Use the existing `DAKZO-F00-ReadOnly-Method-Review.zip`; designation and broad
read-only consent already exist. **Reviewer:** exact method PASS. **Owner:** exact
method approval after review. **Enrolled authority:** independently verify and
record applicable protected parents and genuine pre-run references. Do not
construct a fake `F00_PRE_RUN_RECORD.json` merely to satisfy the local guard.

The method expires **2026-12-09 08:36:50.500723 UTC**. It was still valid at the
12:12 UTC preparation check on December 8. No extension was made. If authorization
cannot complete in time, issue a separately named fresh method draft with a new
nonce/window/output name for review, retaining the old packet unchanged. The
collector hash remains fixed; fresh method approval binds its new exact hash.

**Operation after prerequisites:** run the unchanged collector's approved
`py -3 .\Collect-DAKZO-F00.py --run-reviewed-inventory` only after verifying `py -3`
selects the approved installed runtime; otherwise obtain exact command review.
Normal user only, fixed local output, no transmission, credentials, workloads or
OS changes. **Evidence:** nonce/method/collector/pre-run-bound local raw inventory,
then independent verification. **Cleanup:** retain raw evidence privately for
review, never Git; do not overwrite or delete prior inventories.

## D. Twelve mandatory trials and 47 optional dispositions

`prepare.mjs` produces exact graph-derived case descriptions, raw/review nodes,
metric and build/run dependencies for all 12 compulsory F04/F05 PASS paths, plus
all 47 disposition entries and their candidate routes/missing evidence. It does
not issue plan freezes, benchmark commitments, permissions or UNAVAILABLE findings.
See `qualification/g02/bootstrap-review-inputs.json`.

**Required sequence:** independent G01/protected scope binding and F00, then
reviewed exact plan/measurement/preflight, owner trial permission, build-safety
review, permitted prototype materialization/provenance and required exact run
permission. Same-slot F04 precedes F05. The executor can continue harness work
once its actual prerequisites are recorded; no general host-code fallback.

**Reviewer action:** freeze actual topology, fixtures, independent sinks, clocks,
samples and thresholds; privately supply applicable hidden-oracle commitments
before affected builds. The developer must not author the independent holdout
and then claim independence. **Owner action:** approve each exact trial only
after its dependencies; later run approval binds actual artifact hashes, not
future placeholders. Synthetic canaries only, no credentials/spend/network grant.

All 47 availability determinations remain **NOT_ESTABLISHED**, not UNAVAILABLE.
The 19 scope routes were evaluated against retained C9 profiles and current
implementation evidence; none justifies a new unsupported-capability finding.
Account eligibility, clean-device capability and independent boundary evidence
are still missing. No owner DEFER_DISABLED is requested without that finding.
Retain every requirement and mandatory core obligation.

For each eventual trial, the exact request must name its artifact hash, isolated
fixture directory/VM, permitted probes and independent receiver, permissions,
expected raw evidence, termination/cleanup verification and non-overwriting
restore procedure. These cannot truthfully be finalized before the actual
topology and permitted artifact exist. No trial or protected effect occurred here.
