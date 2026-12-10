# Cloudflare witness bootstrap candidate - review entry point

**Current correction supplement:** [targeted corrections](../../docs/G02-TARGETED-CORRECTIONS.md)
and its exact-byte manifest supersede the source/test and action descriptions below.
The remainder is the retained December 9 engineering checkpoint, not current
approval. Cloudflare account/email/2FA/recovery-code/Free-plan setup is already
owner-confirmed; do not repeat it. The old F00 collector/method is superseded for
new review, not silently re-approved. Historical ZIPs and manifests are unchanged.

Continues synchronized development commit `303d2927569d344845e47323709cbf14609124a9`.
**Offline engineering only; no live service, protected enrollment or G02 PASS.**
This is the current Cloudflare/F00 action packet; older packets remain historical.
Python is already installed. No account was accessed or changed by the agent.

## What exists, and what deliberately remains locked

`ledger.mjs` reuses the existing strict parser/canonicalizer, rather than adding
another validator. It implements a bounded SQL transaction for registry updates,
complete signed request records, sequence/head compare-and-swap, unique request
and issuer/nonce indexes, and one-use consumption identifiers. Enrollment and
revocation require distinct pinned owner/reviewer Ed25519 signatures. Writer
checks enforce current role, expiry, revocation, exact deployment and epoch.
Receipt-key identity is bound to configuration; silent same-epoch replacement
fails. All receipts state `authorizes_execution:false`.

An exact retry returns the committed receipt only while request/current authority
remain valid. Failed or pending storage synchronization returns no signature.
Expired/revoked requests cannot use append as a reconciliation bypass. Read pages
are bounded but are a library API, not an authenticated network endpoint.
Checkpoint proofs bind a fresh challenge and independently retained floor; they
reject rollback/fork, missing anchors and inconsistent anchored-to-tip records.
This does not protect against a malicious provider controlling both signing key
and storage, reconstruct a corrupted derived registry, or establish anchor custody.

`worker.mjs` and `wrangler.jsonc` prepare the Worker/SQLite namespace shape. Both
Worker and Durable Object fetch handlers always return 503 and never load ledger,
keys, request bodies or bindings. No flag can unlock them. Routing, preview URLs
and observability are disabled; no secret, account ID, domain, paid product or
deployment token is configured. **This is not a deployable operational witness.**
No Wrangler installation, bundle build, emulator, remote preview or deployment
has run. Node syntax/JSON checks do not establish Cloudflare compatibility.

The accepted `F04:witness:PLAN_FREEZE` depends on `G01_SIGNED_DECISION`,
`BIND:witness` and `F00:host:PASS`. Those are not supplied by account creation.
Full prototype wiring, build/run and runtime qualification remain gated. Current
work is synthetic, no-effect bootstrap preparation under the retained R6 and C8
C02/C03 scope, not a materialized F04/F05 prototype or amendment to C9.

## Free-plan suitability and proposed boundary

Workers Free supports SQLite-backed Durable Objects. Published free allowances
include 100,000 DO requests/day, 13,000 GB-s/day, 5 million rows read/day,
100,000 rows written/day and 5 GB stored. Exceeding free limits rejects operations;
daily limits reset at 00:00 UTC. These are account allowances, not promised witness
capacity. The owner's actual plan has not been independently checked.
[Cloudflare pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/).

The Worker Free request CPU budget is 10 ms with 128 MB memory. Cryptography and
worst-case checkpoint verification must be measured in the authorized runtime;
local timing is not that evidence. Saturation, timeout or storage uncertainty
must deny protected effects, never upgrade the plan or delete continuity.
[Worker limits](https://developers.cloudflare.com/workers/platform/limits/).

The storage API provides synchronous transactions with rollback on exceptions and
a pending-write synchronization barrier. SQLite PITR can restore SQL and KV data
to earlier states, so a hash chain/checkpoint in that same database cannot detect
its own complete rollback. These documented facilities motivate the adapter;
they do not qualify our implementation.
[SQLite storage contract](https://developers.cloudflare.com/durable-objects/api/sqlite-storage-api/).

| Boundary | Proposed responsibility | Still required |
| --- | --- | --- |
| Existing Windows host, protected confirmation/service identities | Owner consent, policy admission, local emergency stop, protected retained witness checkpoint | Exact identity/session/ACL/key-store bootstrap authorization and independent boundary tests; ordinary DAKZO account must have no administrative bypass |
| Cloudflare Free, one fixed Worker/SQLite DO identity | Off-host complete ledger, transactional registry, authenticated receipts and continuity | Reviewed transport, namespace/genesis binding, pinned keys, authenticated reconciliation, deployed durability/revocation/rollback trials |
| Owner and eligible independent reviewer | Distinct key custody, enrollment/rotation/recovery decisions | Actual eligibility evidence, protected records and genuine signatures; developer cannot supply them |

This is the simplest candidate without another device: Cloudflare provides an
off-host storage failure domain, while a separately protected host checkpoint
detects Cloudflare-only rollback. Cloudflare detects host-only restore by replaying
newer complete records. A second DO/bucket under the same admin is NOT an independent
anchor. Simultaneous rollback of both domains or loss of the last independent
checkpoint cannot be detected by this design: remain locked and require reviewed
recovery, never silently trust genesis zero. Initial zero is permissible only in
an independently reviewed fresh enrollment ceremony. No local writable JSON is
being designated protected authority. The host protected checkpoint service is
not implemented by this increment.

Cloudflare administrator login, recovery material and any later scoped deployment
credential must remain in a separate protected owner OS logon, never the ordinary
DAKZO account, worker environment, CI, repository or model context. A browser
profile/incognito window in the same ordinary OS account is insufficient.
Owner/reviewer signing keys never enter the Worker. A future witness receipt key
would be a distinct runtime secret; because Worker code can read secret bindings,
we infer that a deployment administrator able to replace code is inside that
key's trust boundary. Cloudflare secrets are not protection against that admin.
[Secrets behavior](https://developers.cloudflare.com/workers/configuration/secrets/).

## Exact owner dashboard actions now (no deployment)

1. Use an existing protected owner Windows logon/session, separate from ordinary
   DAKZO. If none exists, stop before administrator login and identify that missing
   boundary; account/service/ACL setup requires its own exact authorization.
   Do not send a password, recovery code, token or private key.
2. Open `https://dash.cloudflare.com`, select the newly created account, and verify
   its email using the owner's mailbox. Open **My Profile > Authentication** and
   configure an available 2FA method. Use an already available authenticator; do
   not buy hardware or install an unapproved app. Retain recovery codes in owner
   protected custody, not chat/repository/DAKZO. If already enabled, keep it.
   [Official dashboard instructions](https://developers.cloudflare.com/fundamentals/user-profiles/2fa/).
3. Open **Workers & Pages**, inspect its plan/usage and account billing/subscriptions
   without selecting an upgrade. Confirm **Workers Free**, not a paid plan or
   trial; do not add payment details, buy a domain or activate another product.
   A website's Free DNS plan alone is not confirmation of Workers Free. If the
   dashboard differs or asks for a paid subscription, stop and report only that
   non-secret state. No screenshot containing billing/private data is needed.
4. Do **not** choose Create application, Deploy, GitHub integration, remote preview,
   API token creation or secrets upload yet. No account ID or administrator token
   is needed for offline review. Reply only with Free-plan confirmation and
   whether a genuinely separate protected logon and eligible reviewer are available.

## Consolidated independent review and deployment hold

Review this manifest-bound source, tests, config and reused bootstrap artifacts,
the accepted C9 baseline (including inherited `PROTECTED_PROFILES_AND_RECOVERY_R6.md`
sections 1-3/5-6 and C8 C02/C03), and the new exact F00 packet. Reuse accepted
G00/G01 decisions in their exact scope; do not reopen all 235 requirements or
retarget historical runtime PASS. Proposed domain strings and wire profiles are
not normative until reviewed/frozen.

Return artifact-bound findings on: permitted bootstrap scope; genuine reviewer
eligibility; root enrollment/revocation/epoch custody; complete replay and one-use
admission; host/provider independence; fresh checkpoint retention/recovery;
secret/metadata disclosure; storage durability and bounded CPU/quota behavior.
The current event kinds are authenticated claims, NOT an R6 operation state
machine, verified owner grants, stop-generation enforcement, or external success.
No full C9 schema-9 recursive proof admission, protected registry retrieval or
authenticated effect reconciliation is implemented. Preserve these requirements.

**Deployment request status: NOT_EXECUTABLE_PENDING_PREREQUISITES.** Exact source
hashes are in REVIEW-MANIFEST.json, but no deployable bundle digest, pinned
toolchain, verified account ID, final endpoint, real keys or authorized transport
exists. Do not approve hypothetical values or run `npx` to download tooling.
After prerequisite approval, separately freeze toolchain/install/build permission,
review actual bundled bytes, and obtain exact deployment/run consent. The proposed
resource scope is one Free Worker plus its SQLite DO namespace, no DNS, R2, KV,
D1, cron, paid features or repository-wide CI integration. Use a fixed reviewed
DO identity, not caller-chosen namespaces. Network metadata release and any later
workers.dev exposure need exact approval; the current configuration exposes none.
[Configuration reference](https://developers.cloudflare.com/workers/wrangler/configuration/).

Required future authorization names: artifact/bundle/config hashes; account and
resource IDs; expiry; endpoint/allowed producers and metadata; least-privilege
temporary deployment scope; retained key/checkpoint custodians; permitted probes;
expected raw receipts, usage and cleanup evidence. Risks include provider metadata,
quota denial, endpoint abuse and admin rollback. Recovery must first lock admission,
disable ingress and preserve ledger/anchors; no blind PITR, deletion, namespace
reset or replay. A code rollback must be schema/epoch-compatible and independently
reviewed. No live state exists to clean up today. Nobody is asked for a broad token.

## Fresh F00 proposal and verification

The old method expired 2026-12-09 08:36:50.500723 UTC and is unchanged. New packet:
`evidence/f00-method-20261209/DAKZO-F00-Method-Review-20261209.zip` (private/local),
SHA-256 `6810108249fcaab6e4bcf070ba22d3f1ef3f04ef5ae8a99438574e34b3ec3fea`.
New method SHA-256 `0822a5390a7011aaf875a7c274615d393fd301f18d5f4df2017e86527535e5d6`;
nonce `4bbcc9e9ee8d469c9092d7eb8e56d1e5`; expiry **2026-12-16 09:48:35 UTC**.
Only nonce/window/output filename changed; collector remains
`7d76e63095bda6ac5371ce3f738bfb3fa25434db998870f57f9ad8343279dbf0`.
Seven content hashes in the eight-entry archive were checked. Old self-test
evidence was not relabeled as new. No collector or inventory query was run.
Independent exact-method review, then owner exact approval and applicable genuine
protected pre-run records remain mandatory, in that order.

Focused verification uses existing Node v25.2.1 and standard-library SQLite/crypto:
`node --test qualification/g02/*.test.mjs qualification/cloudflare-witness/*.test.mjs`.
Final run: **38 executed, 38 passed, 0 failed, 0 cancelled, 0 skipped, 0 todo**
(22 retained bootstrap tests plus 16 new witness tests; overlapping runs excluded).
Node emits its SQLite experimental-feature warning; it was not hidden.
The new tests use ephemeral synthetic keys, real in-memory SQLite and a controlled
barrier adapter, not Cloudflare durability. Reconstructing Ledger over the same
database tests object reopening, not process restart or power failure. Read-only
engineering review and its corrections are not eligible independent C9 review.

G02 remains **0 satisfied / 0 pending-actionable / 61 blocked** direct prerequisites.
Account creation and offline code do not change protected qualification counts.
Batch 1 gains permitted bootstrap implementation, not integrated/qualified witness
infrastructure. Batch 2 remains gated. Production source, dependency locks, all
235 original requirements and reconciled roadmap are untouched; historical
476-pass/78-ignored results are not rerun or claimed as new evidence.
