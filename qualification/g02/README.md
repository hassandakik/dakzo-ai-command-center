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
