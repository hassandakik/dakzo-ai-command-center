# F00 offline correction proposal

2026-12-10. T01 remains **PARTIALLY ADDRESSED / REVIEW REQUIRED**. No collection,
approval, reviewer eligibility, protected enrollment or qualification is claimed.
`collector.py` defaults to preparation and unconditionally refuses inventory runs.
No local JSON record can unlock it. No pre-run record is supplied.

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
- Match each fixed volume to a unique partition and disk number. There is no
  verified physical-media join in the source. Media type and free SSD bytes stay
  UNKNOWN, including when an unrelated drive reports SSD or sizes match. Positive
  volume-to-physical-media association is still missing; T01 is not fully closed.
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
reaps the direct child within one 2-second cleanup budget. Reader-completion
flags are rechecked before success; uncertain cleanup cannot publish a report.
Seven Windows tests use only fixed inert Python children; three additional tests
cover completion races, stuck readers and partial reader-start failure. This is
not PowerShell inventory or descendant-process qualification. A descendant that
closes inherited pipes could outlive the direct child: verified process-tree
ownership/termination remains required before removing the admission stop.
Provider value representations and module loading are also unqualified. Before
activation, a reviewed adapter must verify fresh protected signed authority,
issuer eligibility, owner designation/permission, exact method and collector
hashes, nonce and validity, and the applicable pre-run graph. Replacing the stop
changes the collector hash and requires a new method and exact review/approval.
This proposal does not extend any earlier approval or owner designation.

## Frozen proposal

- Collector: `b43431c76f491c91b51b22a1d668faf0f0066f0fffb60ee16a5052f475e6d823`
- Method: exact SHA-256 in `docs/G02-TARGETED-CORRECTIONS.json` (no earlier draft approval exists).
- Proposed nonce: `ca02a8a246df40d59387d15282d6956d`
- Proposed validity: 2026-12-10T00:00:00Z through 2026-12-17T00:00:00Z (exclusive).
- `.gitattributes` pins LF bytes for this directory.

## Offline verification

Run from the repository root:

```powershell
& 'C:\Users\firas.HASSAN\AppData\Local\Programs\Python\Python314-DAKZO-F00\python.exe' -I -B qualification/f00/test_collector.py
```

28 tests pass: adversarial executable environment, ambiguous SSD association,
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
`npm.cmd test`: 21 frontend tests pass. The plain `npm test` PowerShell entrypoint
was blocked by execution policy; no policy was changed.
