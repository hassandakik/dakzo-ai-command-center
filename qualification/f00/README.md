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

The retained live adapter has not been exercised: subprocess output is checked
after capture, so it is not a proven memory-bounded transport; provider value
representations and module loading are also unqualified. Before activation, a
reviewed adapter must bound transport, verify fresh protected signed authority,
issuer eligibility, owner designation/permission, exact method and collector
hashes, nonce and validity, and the applicable pre-run graph. Replacing the stop
changes the collector hash and requires a new method and exact review/approval.
This proposal does not extend any earlier approval or owner designation.

## Frozen proposal

- Collector: `82517d8f8d11cf1fd2f4ee59e9a1d64dabb0b7d1751217e80dc8439b9105d256`
- Method: exact SHA-256 in `docs/G02-TARGETED-CORRECTIONS.json` (no earlier draft approval exists).
- Proposed nonce: `ca02a8a246df40d59387d15282d6956d`
- Proposed validity: 2026-12-10T00:00:00Z through 2026-12-17T00:00:00Z (exclusive).
- `.gitattributes` pins LF bytes for this directory.

## Offline verification

Run from the repository root:

```powershell
& 'C:\Users\firas.HASSAN\AppData\Local\Programs\Python\Python314-DAKZO-F00\python.exe' -I -B qualification/f00/test_collector.py
```

18 tests pass: adversarial executable environment, ambiguous SSD association,
null/type/privacy rules, sleep normalization, strict JSON/control records/dates,
unconditional admission refusal, fsync/link interruption and no-overwrite
publication. The tests import definitions only; they never invoke collector main,
CIM, inventory, OS capability APIs or external subprocesses. A subprocess guard
rejects accidental launches. Only temporary synthetic files are written.
The first 15 regressions failed against the original (28 assertion failures), then
passed after corrections; an additional link-failure test also passes. The new
UTF-8/Unicode test first failed for all three malformed inputs and now passes.
Tests use only the committed proposal fixture, not ignored private owner evidence.
Engineering review found that truncated available-state text could appear complete;
the new regression failed first, then passed after requiring the section boundary.
`npm.cmd test`: 21 frontend tests pass. The plain `npm test` PowerShell entrypoint
was blocked by execution policy; no policy was changed.
