# Zero-new-purchase witness and protected authority choices

Prepared 2026-12-08 against accepted C9, especially inherited
`PROTECTED_PROFILES_AND_RECOVERY_R6.md` sections 1–3 and 5. These are candidate
deployments for independent review, not qualified boundaries or permission to
install them. No new prerequisite investigation or hardware inventory was run.

## Recommendation and availability

The simplest credible route is **an already-owned second PC/laptop, with its own
disk, controlled separately from the DAKZO desktop account**. Use its already
licensed supported OS. No cloud account, subscription or new hardware is needed
if that device already exists. Electricity, maintenance and human review are not
literally free. Only the DAKZO Windows host and GitHub backup are confirmed here;
no second device, NAS, eligible reviewer or free managed service is confirmed.
Consequently no compliant zero-additional-cost deployment can yet be certified
as available to this owner. Do not buy anything or start a free trial on this basis.

| Candidate | Devices and accounts needed | Separately required permissions | Limitations / decision |
| --- | --- | --- | --- |
| Existing spare PC/laptop — preferred | Independent physical disk/OS; separate custodian/admin login and restricted witness service identity. No DAKZO ordinary-user admin credential/session on it. Existing private LAN. | Owner designation; exact service/binary/storage/ACL/key-custody installation; narrowly scoped authenticated LAN endpoint and peer pinning; retention/recovery procedure. Host protected services/session also need their own authorization. | Simplest failure-domain separation. Requires reviewed implementation and actual durability, replay, revocation, power-loss and denial trials. If asleep/offline, new protected effects must stop. Same room/power is not independent disaster recovery; outages must fail closed. |
| Existing independently administered NAS/home server | Separate storage and admin account, supported service execution, transactional durable storage and protected key custody; no ordinary-user writable share as ledger. | Exact service/container installation on that *other* device, storage/ACL and narrow network permission, custodian enrollment. | Conditional only: consumer file shares/snapshots alone do not implement authenticated append/CAS/receipts. Model/OS suitability is unknown. Do not purchase apps or assume containers confer isolation. Often more integration work than a spare PC. |
| Existing reviewer/household custodian's machine | A consenting custodian with an already-owned separate machine and isolated service identity; independently eligible reviewer remains required. Existing private connectivity. | Their explicit hosting/data-retention consent; owner destination/metadata-release approval; exact endpoint/service/key setup. | No hosting fee only if genuinely volunteered. Availability, trust and privacy must be agreed; don't rely on email/chat to perform an online witness protocol. Internet exposure or VPN/service provisioning is not authorized. |

## Common architecture required for all three

1. **DAKZO host:** ordinary desktop/WebView has no grant/signing/key/policy/stop
   authority. Use the accepted distinct Windows confirmation account and logon
   session, entered directly by the owner, with protected installed UI and pinned
   service peer. Separate least-privilege controller/supervisor/broker identities,
   service-control and binary/data/IPC ACLs must deny the ordinary account/worker.
   The protected supervisor owns stop and watchdog resources locally; witness
   unavailability must not disable local stop. This is not implemented by the
   offline preflight tools or by an ordinary consent dialog.
2. **Other physical device:** protected witness service is the only writer of
   the minimal authenticated continuity ledger. The DAKZO client may submit
   schema-validated records and query exact receipts; it cannot replace/delete
   history, reset epochs, administer the server or choose its own trust roots.
   Service keys and administrator credentials stay outside the DAKZO ordinary
   account/worker and its backups. Retain complete replayable records, not hashes
   alone; enforce durable compare-and-swap, sequence/predecessor, idempotency,
   conflicts, key epochs and signed receipts with qualified failure behavior.
3. **Protected authority:** owner-controlled enrollment/reset and role-specific
   public identities; genuine independent reviewer identity/competence distinct
   from author. The verifier retrieves current protected registry, revocations,
   decision epochs and exact parent proofs. Owner/reviewer keep private keys and
   perform their own approvals; the coding agent never signs for them.
4. **Recovery:** restore must retrieve and replay witness records after the
   backup, including consumed approvals, revocations, stop generations and
   uncertain effects. A witness restored to an old disk image cannot silently
   reassert freshness. Freeze independent recovery custody/continuity and test
   rollback/fork detection. Any missing/ambiguous continuity locks admission;
   one-use effects cannot be replayed merely because a receipt was lost.

This is a minimal topology proposal under the accepted contract, not a complete
protocol freeze. Protecting only the witness leaves the host broker/confirmation
boundary unfinished. Actual inventory, profile binding, permissions and F04/F05
qualification still control implementation and enablement. Windows service
creation requires administrative rights; it is **not** covered by the approved
non-elevated Python install. Microsoft's [service access rules](https://learn.microsoft.com/en-us/windows/win32/services/service-security-and-access-rights)
and [service account model](https://learn.microsoft.com/en-us/windows/win32/services/service-user-accounts)
support using separate identities and restricting service control. Their APIs
alone are not evidence of C9 compliance. No UAC/security setting should be weakened.

## Options that do not close the requirement

- Same-host WSL/VM/container or second partition: still shares the host disk or
  host administration/restore failure domain. A different folder/account is not
  an independent witness.
- USB backup, manual email, local signed JSON/hash chain or ordinary cloud sync:
  can assist recovery but is not the online authenticated full-record witness and
  protected current registry required for effect admission.
- Current GitHub development backup: not the witness. Repository administrators
  can edit/delete rulesets; branch protection and signed commits do not supply the
  complete independent admission/receipt/replay protocol. See [GitHub rulesets](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/about-rulesets).
  No repository/account/security-setting change is proposed here.
- Phone/browser session: no qualified continuously available witness service,
  durable rollback-resistant store or protected Windows confirmation replacement
  is established. Owning a phone alone does not satisfy these requirements.
- Unverified cloud “free tiers”: quotas, account eligibility, durability and
  potential billing are unresolved. No new cloud account/resource is proposed.

**One owner input needed:** identify an already-owned spare computer/server (or
consenting custodian's machine), its existing OS and who controls its administrator
account, or confirm none is available. Do not send credentials. That permits a
concrete scoped installation request; it is not itself installation authorization.
