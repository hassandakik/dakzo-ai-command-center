# Read-only C9 prerequisite inspector

Planning support, **not a gate verifier or execution authorizer**. Uses existing
Node and its standard library; no packages, network, subprocess execution in the
inspector, signing, credentials or application integration. Its tests launch only
the inspector itself. Do not connect its output to production permission checks.

Use the exact `EFFECTIVE_GATE_GRAPH_C9.json` from the accepted C9 candidate. The
inspector pins SHA-256
`faee008ff16e0d189dbdc6a11f86d1106053c0fde76fb477a958113d6fe8b536`
and rejects changed bytes before parsing. Keep that original input and private
owner/reviewer records outside version control. The local inspection copy is in
ignored `evidence/g02-c9-inputs/`.

```powershell
node --test qualification/g02/inspect.test.mjs
node qualification/g02/inspect.mjs evidence/g02-c9-inputs/EFFECTIVE_GATE_GRAPH_C9.json
node qualification/g02/inspect.mjs evidence/g02-c9-inputs/EFFECTIVE_GATE_GRAPH_C9.json --node F04:vm-worker:PLAN_FREEZE
node qualification/g02/inspect.mjs evidence/g02-c9-inputs/EFFECTIVE_GATE_GRAPH_C9.json --inventory
```

The default JSON enumerates all 61 direct prerequisites and summarizes each
transitive closure. `--inventory` returns all 7,624 unique nodes of
`G02_PRE_MAJOR`, preserving every AND edge, OR group, original node field and
intersecting mutual exclusion. These include alternative paths, **not 7,624
simultaneously required new actions**. `--node` queries any exact original node.
Missing nodes, cycles, malformed alternatives and oversized/non-file inputs fail.

The structural report admits **no evidence**: its conservative BLOCKED counts
are not a search for external protected decisions. PASS strings in input are
never authentication. Actual current status additionally requires inspection of
the owner acceptance, enrolled authority records, independent reviews and scope.
The assessment in [the action package](../../docs/G02-OWNER-ACTION-PACKAGE.md)
does that reconciliation; a future authorized verifier must enforce C9's complete
signature, identity, scope, parent, freshness, revocation and witness contracts.

The committed [61-row snapshot](../../docs/g02-prerequisites.json) is exactly the
default structural output, not a mutable source of authority. Regenerate only
from this pinned input, review changes, and separately reassess available evidence.
Do not change an ID/status to bypass the graph or confuse historical design
acceptance with production qualification.

## Bootstrap review primitives

`authority.mjs` and `preflight.mjs` now provide **offline, non-authorizing**
checks. `parseStrict` rejects duplicate keys (including escaped aliases), invalid
UTF-8/surrogates, fractional/exponent numbers, unsafe integers, oversized input and
excessive nesting. `canonical` implements the RFC8785 integer-only profile with
UTF16 lexical ordering, including numeric-looking property names.

Decision checking covers the strict R6 envelope shape, Ed25519 public key and
signature, exact supplied scope/hash/epoch bindings, issuer eligibility/revocation,
reviewer-author distinction, timestamps, replay lists and exact parent references.
It refuses schema 9; C9-specific payload contracts are not implemented here.
UTC input is deliberately limited to whole seconds or three fractional digits
with `Z`; other forms are rejected, not silently normalized or truncated.

Witness checking validates a proposed minimal receipt against the exact event
and previous checkpoint. It detects signature/binding/sequence/fork mismatches.
It does **not** implement durable append/CAS, idempotent server replies, genesis,
key rotation, recovery replay, producer authentication or full R6 event semantics.
A signed `durable` claim is not evidence that storage actually survived failure.

```powershell
node --test qualification/g02/*.test.mjs
node qualification/g02/preflight.mjs decision ENVELOPE.json REVIEW_CONTEXT.json
node qualification/g02/preflight.mjs witness EVENT.json RECEIPT.json REVIEW_CONTEXT.json
node qualification/g02/prepare.mjs evidence/g02-c9-inputs/EFFECTIVE_GATE_GRAPH_C9.json
node qualification/g02/prepare.mjs evidence/g02-c9-inputs/EFFECTIVE_GATE_GRAPH_C9.json --index
```

These commands read local files only. Decision context must supply `domain`, `now`,
`expected` (all immutable binding fields), `parents` (subject-to-proof digest map),
`registry` (issuer/public-key/role/epoch/revocation/eligibility/exact-subject and
validity entries), `consumed_nonces` and `decision_ids`. Witness context supplies
domain, public key and predecessor deployment/epoch/sequence/event digest,
policy epoch and stop generation. Tests illustrate **synthetic** contexts only.
Inputs are bounded to 1 MiB. Do not supply private keys; no signing API exists.

**All supplied context is untrusted for admission.** Even exit 0 returns
`authorizes_execution:false` and `CALLER_CONTEXT_NOT_AUTHENTICATED`. No file can
assert itself into a protected registry. Real use requires independently protected
current registry, witness, raw evidence and recursive graph-proof validation;
changing a flag is not that implementation. The R6 signature domain and witness
wire schema need independent freeze. Test-only domains are not deployed C9 formats.

`prepare.mjs` emits unfrozen review inputs for all 12 mandatory trials and 47
disposition branches. The minimized committed input index preserves 318 selected
original nodes/edges; full original descriptions are available in its output.
The `--index` form reproduces the committed minimized index for exact comparison.
It does not generate independent benchmark holdouts, UNAVAILABLE evidence,
approval signatures or actual prototype binaries. Those require exact topology,
eligible independent review and the applicable build/run permissions.

See [exact actions](../../docs/G02-EXACT-ACTIONS.md) and the hashed
`bootstrap-review-manifest.json`. The manifest binds review artifacts only; it
contains no private evidence, signed grant or production qualification.
