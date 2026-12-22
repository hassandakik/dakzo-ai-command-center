# F00 offline correction proposal

2026-12-10. T01 remains **PARTIALLY ADDRESSED / REVIEW REQUIRED**. No collection,
approval, reviewer eligibility, protected enrollment or qualification is claimed.
`collector.py` defaults to preparation and unconditionally refuses inventory runs.
No local JSON record can unlock it. No pre-run record is supplied.

**2026-12-22 scope correction.** The frozen historical permission covered a
single storage observation and has expired. The current draft collector calls
`ReadStorageTopology` twice, once for the initial values and once for
`media_recheck`. Each call queries fixed volumes, physical media (including
`IsPartial`), partitions and disks. Both reads include transient storage identity
fields. These expanded queries require fresh independent method review and
exact owner authorization before inventory. Review resource bounds, privacy,
the final method hashes, nonce, time window and output name together.

The helper requires explicit `IsPartial=False` and two matching, bounded topology
observations for a positive association. Missing or changing evidence leaves
the association UNKNOWN. Fixed-volume free space alone cannot establish SSD
capacity. Matching snapshots do not prove atomicity or live acquisition.

The original ZIP is untouched. Its `Collect-DAKZO-F00.py` is 17,662 bytes and hashes
to `7d76e63095bda6ac5371ce3f738bfb3fa25434db998870f57f9ad8343279dbf0`.
The original method still hashes to
`0822a5390a7011aaf875a7c274615d393fd301f18d5f4df2017e86527535e5d6`.
Both TARGETED-REVIEW files were read. The exact historical F00-M1–M4 report was
not recovered, so this work addresses T01's stated defects without asserting
closure of unavailable historical wording.

## Changes and limits

- Resolve PowerShell and powercfg beneath `GetSystemDirectoryW`, validate fixed
  non-reparse paths, and ignore caller SystemRoot/WINDIR/PATH roots.
- Match each fixed volume through unique partition/disk number and equal unique
  VPD83 **type and value** to physical media. Require compatible bus/capacity and
  valid volume free space. Size, order, DeviceId or another SSD never supplies
  missing identity. Conservative format 2/3 fixed-hex support; unsupported or
  ambiguous observations remain UNKNOWN. Publish volume free bytes, not disk size.
- UniqueId/UniqueIdFormat are **new proposed transient read scope**, requiring new
  independent privacy/method review and exact owner approval. Vendor/SCSI-name text
  is removed before pipe output; both fields are removed before publication. No
  identifiers or identifier hashes are persisted. Deleting Python references does
  not guarantee memory zeroization or protection against dumps.
- Bind both support-module digests in the method. Verify fixed-local non-reparse
  paths and bounded reads, then compile the exact checked buffer once. Control
  reads also remain bounded if a file grows after metadata inspection. These path
  checks do not claim race-proof protection against hostile concurrent replacement.
- Retain all original observation groups and fields. Enforce field-specific
  booleans, nonnegative bounded integers, enums, version patterns and arrays.
  Free-form names, captions, vendors, models and firmware labels become null.
  A null field is UNKNOWN; an all-null row is UNKNOWN and mixed rows are PARTIAL.
  Windows edition/build, CPU architecture/counts, RAM, volumes, encryption,
  virtualization, sleep, firmware type and sensors remain required. Redaction or
  denied access does not satisfy an unavailable required fact.
- Convert recognized English powercfg available-state lines to canonical enums;
  unknown/localized layouts remain UNKNOWN. Never persist raw sleep text.
- Reject duplicate JSON keys, nonfinite/fractional/exponent numbers, extra control
  keys, boolean/integer substitutions, invalid dates/nonces, mismatched allowlists
  and output bindings. Require UTF-8, valid Unicode scalars and bounded nesting.
  Preflight is syntax only, not an authority verifier.
- Stage bytes in a same-directory `.pending-*.quarantine` file, flush and fsync,
  then publish using a no-overwrite hard link. Exceptions before publication leave
  no final file. A hard kill may leave a staging file; it is never a valid report.
  A kill after publication may leave a complete report plus staging link. No
  automatic recovery, overwrite or staging reuse is permitted. Filesystems without
  hard links fail closed. ACL, power-loss durability and quarantine custody still
  require review and authorized Windows qualification.

The retained inventory adapter has not been exercised. Its capture helper now
drains both pipes concurrently, caps stdout at 262,144 bytes and discards stderr
after counting at most 8,192 bytes (one additional byte detects overflow). It
rejects overflow, read errors, nonzero exit and the 300-second deadline, then
reaps the process tree within one 2-second cleanup budget. The x64 native launcher
assigns a noninherited Job Object at process creation, uses explicit stdio-handle
inheritance, verifies membership before resume, disables breakaway, and configures
8-process / 512 MiB committed-memory limits and kill-on-close. Completion requires
EOF, root signaling and empty-job readback. Even descendants closing their pipes
cannot manufacture success; uncertain cleanup prevents publication. CIM rows stop
at 257 and reject over 256; sleep text is bounded during accumulation.

Jobs provide process ownership, not an untrusted-code sandbox. Work brokered by
external services need not join this job; the fixed collector requests no such
creation method. See Microsoft's [job objects](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects)
and [creation attributes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute).
Association uses documented [disk](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-disk)
and [physical-disk](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-physicaldisk)
properties, not hardware attestation. Actual PowerShell/CIM behavior, resource
behavior, restricted identity/provider access and hardware association are unqualified. Before
activation, a reviewed adapter must verify fresh protected signed authority,
issuer eligibility, owner designation/permission, exact method and collector
hashes, nonce and validity, and the applicable pre-run graph. Replacing the stop
changes the collector hash and requires a new method and exact review/approval.
This proposal does not extend any earlier approval or owner designation.

## Frozen proposal

- Collector/support digests: `F00_METHOD.json`, indexed in `docs/G02-TARGETED-CORRECTIONS.json`.
- Method: exact SHA-256 in `docs/G02-TARGETED-CORRECTIONS.json` (no earlier draft approval exists).
- Proposed nonce: `ca02a8a246df40d59387d15282d6956d`
- Proposed validity: 2026-12-10T00:00:00Z through 2026-12-17T00:00:00Z (exclusive).
- `.gitattributes` pins LF bytes for this directory.

## Offline verification

Run from the repository root:

```powershell
& 'C:\Users\firas.HASSAN\AppData\Local\Programs\Python\Python314-DAKZO-F00\python.exe' -I -B qualification/f00/test_collector.py
```

Prior checkpoint: 28 tests passed for adversarial executable environment, ambiguous SSD association,
null/type/privacy rules, sleep normalization, strict JSON/control records/dates,
unconditional admission refusal, fsync/link interruption and no-overwrite
publication, bounded pipe capture/deadlines, cleanup and completion races. The
18 parser/publication tests import definitions only and guard both process-launch
APIs. Seven transport tests launch fixed inert children through the already
installed absolute Python executable; three use synthetic process/thread doubles.
None invokes collector main, CIM, PowerShell inventory or hardware capability APIs.
Only temporary synthetic files are written. The first seven transport regressions
failed before implementation; the late-reader-failure regression then reproduced
both overflow and read-error races before the final completion check was fixed.
The first 15 regressions failed against the original (28 assertion failures), then
passed after corrections; an additional link-failure test also passes. The new
UTF-8/Unicode test first failed for all three malformed inputs and now passes.
Tests use only the committed proposal fixture, not ignored private owner evidence.
Engineering review found that truncated available-state text could appear complete;
the new regression failed first, then passed after requiring the section boundary.
Prior `npm.cmd test`: 21 frontend tests passed. The plain `npm test` PowerShell entrypoint
was blocked by execution policy; no policy was changed.

Current increment (same absolute Python with `-I -B`):

- `qualification/f00/test_collector.py`: 35 passed, 0 failed, 0 skipped.
- `qualification/f00/test_media.py`: 26 passed, 0 failed, 0 skipped.
- `qualification/f00/test_windows_job.py`: 7 passed, 0 failed, 0 skipped.

68 unique cases, excluding overlapping earlier runs. Only synthetic files/data and
fixed inert Python children; no collector main, PowerShell inventory, CIM or hardware
capability queries. Native cases cover descendant termination after root exit,
abrupt owner death, denied breakaway and deadlines. Two cleanup faults reproduced
before correction: constructor termination failure skipped handle release, and empty
job readback could be accepted before root signaling. Additional failing-then-passing
regressions cover bounded control reads, transient-identity redaction and support-path
checks. Production application/witness suites were not repeated (source unchanged).

Protected admission preparation is exact method/component/field/nonce binding only.
No redundant validator or local JSON authority was added. A future reviewed adapter
must validate eligible current signed issuer/registry/revocation/parent proofs and
a durable protected pre-run receipt. The unconditional stop remains until that
boundary and its changed exact artifacts are reviewed and authorized.
