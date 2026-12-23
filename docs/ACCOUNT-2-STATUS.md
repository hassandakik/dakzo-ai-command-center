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

## Database layout, version 6

Announced here before the change is made. It only adds four tables; no existing table
changes. They are general on purpose, so that the second list of requirements needs no
further version.

| Table | For | Contents |
| --- | --- | --- |
| `project_data` | R06-02, R06-13, R06-17, R06-26, R07-07, R07-24, R05-20 | One JSON document per project and kind: profile, coding standards, adapters, classifications, package policy |
| `records` | R06-03, R06-10, R06-11, R06-17, R06-18, R07-22, R02-08, R04-19, R09-30 | One saved thing with a kind, name and state: proposed change, test suite, workspace, incident, benchmark, report |
| `audit` | R07-21 | One line per permission, approval, sensitive operation or security event, each with the SHA-256 of the line before. Triggers refuse changing or deleting a line |
| `triggers` | R04-11 | Calendar and event workflows |

After restoring a backup, `triggers` are switched off, open proposals expire and
advance permissions are revoked, as in version 5.

## Finished requirements

| ID | What works | Code | Tests | Still missing |
| --- | --- | --- | --- | --- |
| R06-23 | Started roadmaps, steps, findings and pushed branches are compared with an issue tracker, field by field. Sending needs approval of the exact list. Outside changes are taken over; contradictions and deleted records wait for the owner. A repeated or interrupted sync finds its records again by their key. | `issues.rs`, `services.rs`, `Tracker.tsx`, `Services.tsx` | `a_second_sync_creates_no_second_record`, `a_run_cut_off_halfway_is_continued_without_duplicates`, `changes_from_both_sides_meet_and_contradictions_wait`, `a_solved_finding_closes_its_issue_and_a_deleted_record_stays_deleted`, `an_approval_covers_one_exact_change_once`, `a_change_cut_off_by_a_crash_is_unknown_and_never_repeated`; whole-app step "issues are sent once" | A real tracker such as GitHub: only the simulated one exists |
| R06-19 | Adapters for Render, Vercel, Neon, PostgreSQL and Docker translate to each provider's own requests and read its answers. What a provider cannot do is listed and refused. Another provider is one more adapter. Each key fits one resource. | `hosting.rs`, `practice.rs` (simulated providers), `Hosting.tsx` | `every_provider_does_what_it_can_and_reports_the_rest`, `requests_have_the_providers_own_form_and_name_only_the_connected_resource`, `a_resource_has_one_environment_and_a_key_fits_one_resource`, `another_provider_needs_only_one_adapter`; whole-app step "a hosting resource is connected" | The request forms were written from knowledge of the public interfaces and never tried on a real account. Docker cannot deploy; PostgreSQL only answers fixed status questions |
| R06-20 | A failed deployment is explained from its log, with the lines that prove it; an unknown cause is called unknown. Fixes that need a setting can be tried in staging, code problems go to a chat. Production is asked for separately and only takes a commit and settings that ran healthy in staging. Typed values are never stored. | `releases.rs`, `Releases.tsx` | `the_first_explaining_line_names_the_cause_and_unknown_stays_unknown`, `a_failed_release_is_explained_fixed_in_staging_and_gated_before_production`, `code_problems_need_a_new_revision_and_typed_values_do_not_survive_a_restart`; whole-app step "a failed deployment is explained" | Five causes are recognised. No real deployment was made |
| R06-21 | Where the owner switches it on, a confirmed push to the followed branch is deployed to development or staging at once. Production always needs the owner. Indirect routes are closed: automatic work is checked again when it runs, a production resource relabelled as staging is refused, and a push that the provider itself would deploy to production is not sent. Restarts, database copies and secret settings count as sensitive. | `releases.rs`, `services.rs`, `engine.rs` (push), `Releases.tsx` | `staging_follows_its_branch_alone_and_production_never_does`, `no_indirect_route_reaches_production_without_the_owner`, `a_confirmed_push_updates_staging_and_is_refused_when_it_would_reach_production`; whole-app step "staging deploys without asking" | No real deployment was made |
| R06-22 | Live releases are visited every minute. One that stops answering gets a checked plan to go back, which waits for approval. Going back can be rehearsed in staging. After a rehearsal the owner can allow an emergency rollback for one place, one to three times, for at most 30 days; it can be withdrawn and the emergency stop overrides it. | `rollback.rs`, `Rollback.tsx` | `an_unhealthy_release_gets_a_checked_plan_that_waits_for_the_owner`, `an_advance_permission_covers_one_place_a_few_times_and_can_end`, `a_rehearsal_stays_out_of_production_and_an_outdated_plan_is_refused`; whole-app step "a release that stops answering" | Database changes are not undone; the plan says so. No real deployment was made |
| R07-14 | Every connected place has its own two keys. Looking, by the owner or by the new read-only chat tool `check_hosting`, uses a key that the provider refuses for any change. The changing key is given out only while a change the owner allowed is carried out, for that place only. Keys can be replaced and stay out of the database, backups, reports, chats and the window. | `keys.rs`, `services.rs`, `hosting.rs`, `Hosting.tsx` | `looking_uses_a_key_that_cannot_change_anything_and_each_place_has_its_own`, `keys_stay_in_their_own_file_and_out_of_backups_and_reports`, `a_chat_reads_the_hosting_but_has_no_way_to_change_it`; whole-app step "keys are kept apart" | Keys open simulated services only and lie in a file readable by the user account. Before a real account is connected they must move to the Windows Credential Manager |
| R07-12 | The owner and the chat write email drafts freely. Sending shows recipients, subject and text and needs approval of exactly that; any change asks again. The owner can allow certain emails in advance: exact addresses, how the subject begins, 1 to 20 emails, at most 30 days, withdrawable. Texts that look like a password still ask, tasks in a reading mode never send, and the emergency stop overrides everything. Sent emails go to a simulated outbox, each at most once. | `mail.rs`, `Mail.tsx`, `services.rs`, `engine.rs` (tool `draft_email`) | `an_email_is_sent_once_and_only_in_the_words_the_owner_approved`, `a_standing_permission_covers_only_its_addresses_subject_number_and_time`, `hidden_recipients_and_characters_are_refused`, `a_chat_drafts_emails_and_sends_only_what_a_standing_permission_covers`; whole-app step "an email is a draft until" | No real email account and no attachments. Drafts belong to a project. Reading web pages for research still asks for each address |
| R09-23 | The project page has an "Acceptance" part. Requirements get lasting numbers that are never reused. Tests prove a requirement by carrying its number in their name. Five gates belong to one exact commit: proven requirements, architecture review, functional tests, security check, business rules (allowed and forbidden case). Only when all are met can the owner accept, and any later change makes it outdated. A project with requirements reaches production only in the accepted commit. | `delivery.rs`, `Delivery.tsx`, `releases.rs` (production check) | `numbers_stay_and_every_gate_is_needed_before_acceptance`, `failing_missing_and_one_sided_tests_close_their_gates`, `evidence_belongs_to_one_commit_and_security_to_the_newest_check`, `production_takes_only_the_accepted_commit`, `test_names_point_at_requirements`; whole-app step "a system is accepted only when" | Test results are read from a JUnit report that the owner's test tool wrote; DAKZO checks its age and content but cannot prove that the tests are honest. The architecture review is the owner's own, not an independent one. Projects need Git |
| R06-13 | The owner sets standards per project: file and function names, forbidden text, borders between folders (imports), longest file and line, indentation, clean line ends. DAKZO can suggest those the project already follows. A chat edit that adds a violation is refused before the owner is asked, a commit stays blocked until the violation is corrected, and the project check lists violations. Older violations do not hold up other work. | `standards.rs`, `work.rs`, `engine.rs` (small calls), `Standards.tsx`, `ProjectTools.tsx` | `every_kind_of_rule_finds_its_violation_and_nothing_else`, `only_added_violations_hold_up_a_change`, `a_change_that_breaks_a_standard_is_refused_until_it_is_corrected`; whole-app step "a coding standard is set and its violation is shown and cleared" | Rules are matched line by line, not by a compiler. The project’s own formatter or linter is not run. Changes from isolated coding runs are checked when committed. |
| R06-02 | A repository is cloned from an https address or from this computer into a new folder, without hooks, submodules or overwriting anything. A profile is made by reading the files: technologies with their commands, frameworks, parts and what they use, starting points, packages, tests, risks and suspected business rules with their place. The owner says which rules are real; these stay and are given to every chat. New commits mark the profile as outdated. | `onboard.rs`, `stacks.rs`, `checks.rs` (risks), `Profile.tsx`, `Views.tsx` (clone button) | `a_profile_names_the_known_structure_tests_risks_and_rules`, `manifests_of_several_ecosystems_are_read`, `a_repository_is_cloned_profiled_and_never_overwrites_a_folder`; whole-app step "a repository is cloned and its profile names structure, tests and suspected rules" | Cloning over the internet was not tried, only from this computer. Imports are read line by line, so unusual path settings of a build tool are missed. |
| R06-17 | Browser tests are saved per project: roles with their own way of signing in, cases per role, pages of the same server, and what must or must not appear. Names, addresses and passwords are made up for every run; texts that look like real keys are refused. Each case starts with an empty browser and keeps its steps, console errors, failed requests and a screenshot. The last ten results stay. A chat can run a saved suite after approval. | `suites.rs`, `browser.rs` ("absent" step), `work.rs` (tool `run_browser_tests`), `BrowserTests.tsx` | `made_up_data_is_stable_in_a_role_and_steps_are_strict`, `roles_run_with_made_up_data_and_every_case_keeps_its_evidence` (real Chromium); whole-app step "saved browser tests run as different roles with made-up data" | Uses DAKZO’s own control of the installed Edge or Chrome instead of the Playwright package, so nothing has to be installed. DAKZO does not start the app under test. Not tried with Edge on Windows. |

The first eight requirements are finished.

**Next step of the second list:** R06-11. Order after it: R06-08, R06-07, R06-10, R06-18, R06-03, R06-24, R06-25, R06-26, R07-07, R07-09, R07-29, R07-22, R07-21, R07-16, R07-24, R02-03, R02-14, R02-12, R04-20, R05-20, R04-19, R09-30, R02-08, R09-10, R02-11, R03-16, R03-20, R03-03, R09-22, R04-11.
