# Status of the second development session

Branch `development/autonomous-engine`. This file is kept by the second session.
It does not change `docs/register`; the register owner can take the entries below over from here.

Everything here uses simulated services inside DAKZO. Nothing is deployed, no email
is sent and nothing costs money. "Finished" means built and tested on Linux, not
run on Windows and not independently reviewed.

## Database layout, version 5

Announced here before the change is made. **The other session should use version 6 for
its next layout change.** Version 5 only adds tables; no existing table changes.
All tables are created at once, so the later requirements need no further change.

| Table | For | Contents |
| --- | --- | --- |
| `service_actions` | all | One change outside DAKZO: exact content, its SHA-256, who allowed it, result |
| `service_grants` | R06-22, R07-12 | A narrow advance permission: scope, number of uses, end date, revoked |
| `service_links` | R06-23 | Which roadmap, step or finding belongs to which outside record |
| `service_targets` | R06-19 to R06-22, R07-14 | A hosting resource: provider, environment, followed branch |
| `releases` | R06-20 to R06-22 | Each deployment: revision, settings, status, health, cause of a failure |
| `emails` | R07-12 | Drafts and their sending state |
| `deliveries` | R09-23 | Requirements and evidence of one generated system |
| `simulated` | all | Records held by the built-in simulated services |

After restoring a backup, advance permissions are revoked, automatic deployment is
off and open approvals are expired.

## Finished requirements

None yet. Order: R06-23, R06-19, R06-20, R06-21, R06-22, R07-14, R07-12, R09-23.
