# New interface requirements

Development status on Linux. Nothing here is a gate decision, an independent review or proof on Windows.

Commit `39e0329868dd9a53de9530fe9fef09dbfcfafa10`. implemented: 30, partial: 8, not implemented: 0, needs outside input: 1, review or release: 0.

| ID | Requirement | Status | Tests | Still missing |
| --- | --- | --- | --- | --- |
| UI-01 | Chat is the default start page | implemented | app.mjs: 20 flows in the real app on Linux |  |
| UI-02 | Sidebar: new chat, search, history, pinned, projects, active and scheduled tasks, files, connections, memory, notifications, settings, account and model | implemented | app.mjs: 20 flows in the real app on Linux |  |
| UI-03 | Dashboard and original modules kept; diagnostics under advanced settings | implemented | app.mjs: 20 flows in the real app on Linux; controller, supervisor and security11a unit tests |  |
| UI-04 | Streaming answers with Markdown and highlighted code | implemented | streams_answer_records_real_activity_and_titles_conversation; app-stream.test.ts; app.mjs: chat streams, editing |  |
| UI-05 | Copy, image and file previews, downloadable files | implemented | app.mjs: every page opens; attachments_are_sniffed_and_unreadable_ones_are_reported; documents.rs unit tests |  |
| UI-06 | Drag and drop, several attachments | implemented | attachments_are_sniffed_and_unreadable_ones_are_reported; documents.rs unit tests; Owner's test on Windows, build 5d21bff, 2026-12-24: 18 of 21 steps passed, 2 optional ones skipped; 421 of 430 inner checks passed | Two files were dropped with the mouse on the owner’s Windows. |
| UI-07 | Voice input | partial | app.mjs: 20 flows in the real app on Linux; Rust tests in voice.rs and the hands-free flow in tests/e2e/work-steps.mjs; dictated_words_only_reach_the_message_field_and_only_with_their_own_permission; app-logic.test.ts: dictated words continue what is written (the speech recognition of Windows itself was not run) | The microphone button dictates through the speech recognition of Windows, on this computer; not tried with a microphone. |
| UI-08 | Optional spoken answers | partial | app.mjs: 20 flows in the real app on Linux | Uses installed voices; not heard on Windows. |
| UI-09 | Edit, regenerate, retry and branch | implemented | streams_answer_records_real_activity_and_titles_conversation; app-stream.test.ts; app.mjs: chat streams, editing; a_protected_copy_needs_its_password_and_deleted_things_can_stay_deleted; memory_needs_approval_schedules_run_once_and_fork_copies_the_branch |  |
| UI-10 | Lasting history and automatic titles | implemented | streams_answer_records_real_activity_and_titles_conversation; app-stream.test.ts; app.mjs: chat streams, editing; continuing_uses_the_recorded_steps_and_checks_changed_files; app.mjs: closing the app during a task; final-test.mjs |  |
| UI-11 | Project conversations | implemented | app.mjs: a project is added through the folder browser |  |
| UI-12 | English, Arabic right to left, French | implemented | app-strings.test.ts; app.mjs: Arabic, French and dark theme |  |
| UI-13 | Dark, light and system themes; narrow windows | implemented | app-strings.test.ts; app.mjs: Arabic, French and dark theme |  |
| UI-14 | Ask, Plan, Execute, Review and automatic mode | implemented | automatic_mode_covers_three_languages; tools_are_limited_by_mode_and_models_without_tools_get_search_excerpts |  |
| UI-15 | Manual model choice and automatic routing | implemented | assistant whole-run tests; provider.rs tests |  |
| UI-16 | Cloud models | partial | a_key_is_checked_kept_apart_and_can_be_taken_back; only_text_approved_for_groq_goes_there_and_once; work-steps.mjs: a question for a cloud AI; every_provider_keeps_the_same_contract_and_can_be_swapped; only_the_approved_text_reaches_a_cloud_ai_and_questions_wait_without_stopping_local_work; records_and_private_folders_stay_and_code_may_go; personal_numbers_and_credentials_are_taken_out_and_code_is_kept; work-steps.mjs: a question for a cloud AI | Groq can be connected with a key of the owner; not yet tried with a real key. ChatGPT, Claude and Gemini are shown as unavailable. |
| UI-17 | Live activity from recorded events: status, time, duration, tool, details, result, errors | implemented | streams_answer_records_real_activity_and_titles_conversation; app-stream.test.ts; app.mjs: chat streams, editing |  |
| UI-18 | Secrets removed from activity | implemented | redact.rs and files.rs unit tests |  |
| UI-19 | Terminal output, changed files, diffs, tests, generated files | partial | edit_waits_for_exact_approval_then_applies_and_undoes; rejected_or_stale_edits_never_reach_the_file; app.mjs: an edit and a commit; autonomous_tests.rs; sandbox tests that need Podman were not run | Tests run only in the sandbox, which needs Podman. |
| UI-20 | Browser activity | implemented | web_pages_are_off_by_default_and_need_the_exact_address_approved; web.rs unit tests; a_real_browser_runs_the_steps_and_cannot_leave_this_computer; a_browser_test_needs_approval_and_only_opens_this_computer; app.mjs: an app on this computer is tested; the_browser_works_only_on_named_sites_and_sends_only_what_was_approved; only_plain_names_of_public_sites_are_accepted; work-steps.mjs: a website is named for the separate browser | Page reads, browser tests with screenshots, and approved steps on named websites are shown as they happen. Edge on Windows not tried. |
| UI-21 | GitHub links | implemented | commit_uses_a_development_branch_and_push_is_verified_on_the_remote; pull_request_links_are_only_for_github_and_never_carry_credentials |  |
| UI-22 | Pending approvals and remaining work | implemented | edit_waits_for_exact_approval_then_applies_and_undoes; rejected_or_stale_edits_never_reach_the_file; app.mjs: an edit and a commit; roadmap_runs_steps_in_order_and_passes_results_on; failed_step_blocks_only_its_dependents_until_retried; a_step_counts_only_after_its_check_and_a_retry_knows_what_was_missing; a_paused_roadmap_can_change_except_for_what_is_done; a_step_adds_reading_by_itself_and_asks_before_adding_changes; urgent_roadmaps_go_first_projects_take_turns_and_waiting_counts; app.mjs: a roadmap |  |
| UI-23 | Model usage; costs | implemented | app.mjs screenshots | Local models cost nothing per use. |
| UI-24 | Pause, resume, cancel, retry, redirect, add instructions | implemented | pause_resume_instructions_and_redirect_reach_the_model; a_task_asks_before_it_takes_more_steps |  |
| UI-25 | Emergency stop on every page, kept after restart | implemented | emergency_stop_ends_streaming_and_pending_approval_and_blocks_new_work; app.mjs: emergency stop |  |
| UI-26 | Keep chatting while tasks run; several at once | implemented | conversations_run_in_parallel_up_to_the_limit_and_cancel_independently |  |
| UI-27 | Activity kept after a crash; reconnect on reopening | implemented | continuing_uses_the_recorded_steps_and_checks_changed_files; app.mjs: closing the app during a task; final-test.mjs |  |
| UI-28 | No private model reasoning, no invented progress | implemented | streams_answer_records_real_activity_and_titles_conversation; app-stream.test.ts; app.mjs: chat streams, editing |  |
| UI-29 | Introduction, AI connection and project setup | implemented | app.mjs: 20 flows in the real app on Linux |  |
| UI-30 | Connection health with clear explanations | implemented | app.mjs: 20 flows in the real app on Linux |  |
| UI-31 | Notifications and background indicators | partial | app.mjs | Windows notifications not yet seen on Windows. |
| UI-32 | Tray, shortcuts, transitions | partial | Not run on Windows; app.mjs: 20 flows in the real app on Linux | Tray not run on Windows. |
| UI-33 | Accessibility | partial | app.mjs: 20 flows in the real app on Linux | Keyboard and labels; no screen reader test. |
| UI-34 | Phone use | needs outside input |  | Held by the original F08 gate. Narrow layout exists. |
| UI-35 | Every button works or explains why not | implemented | app.mjs: 20 flows in the real app on Linux |  |
| UI-36 | Settings are kept | implemented | app.mjs: 20 flows in the real app on Linux |  |
| UI-37 | Roadmaps, saved prompts, backups, quiet hours, battery limit | implemented | roadmap_runs_steps_in_order_and_passes_results_on; failed_step_blocks_only_its_dependents_until_retried; a_step_counts_only_after_its_check_and_a_retry_knows_what_was_missing; a_paused_roadmap_can_change_except_for_what_is_done; a_step_adds_reading_by_itself_and_asks_before_adding_changes; urgent_roadmaps_go_first_projects_take_turns_and_waiting_counts; app.mjs: a roadmap; an_earlier_wording_of_a_saved_prompt_is_kept; app.mjs: a saved prompt; a_sealed_copy_opens_only_whole_and_with_its_password; a_protected_copy_needs_its_password_and_deleted_things_can_stay_deleted; a_backup_limit_removes_only_old_automatic_ones; backup_restores_chats_files_and_leaves_automation_off; changed_or_foreign_backups_are_refused_and_nothing_is_lost; app.mjs: backup; upkeep.rs unit tests |  |
| UI-39 | Requirement status inside the app | implemented | docs/register/build.py checks all 235 IDs |  |
| UI-38 | One guided final Windows test with one results file | partial | cargo test in tools/windows-test; final-test.mjs on Linux; not run on Windows | Not yet run on Windows. |
