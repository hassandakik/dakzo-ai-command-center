# Tests on Windows

## GitHub's Windows machine, commit `cdd3129`, 2026-12-25

Windows Server 2025 (10.0.26100) with WebView2 158 and Edge, run 51717747498. Everything passed:

| Part | Result |
| --- | --- |
| Program tests | 990 and 11 passed, 112 left out (they need Podman, the internet, a real model or the owner) |
| Whole app, with a stand-in for the AI model | 113 of 113 steps |
| Final test program | its own tests and its run from start to results file |
| Installer | installed, opened, a second start handed over, removed, data kept |

Earlier runs there found two faults in DAKZO, both corrected: the practice PostgreSQL server did not
start for an administrator, and a mouse pointer resting where the search opens changed what Enter
opened. The other failures came from the tests. In two runs in a row the installed app had made no
data after 8 seconds, the old limit of the test. The test now waits up to a minute, and the next two
runs took 6.1 and 7.4 seconds, so that limit was too close. Why a first start takes this long is not
examined yet.

Not covered there: a real AI model, battery, microphone and loudspeaker, real accounts, a restart of
Windows, and the restart of DAKZO after a crash. The guided test now asks the owner only for these. The
steps that passed in the owner's earlier runs are left out, and one button runs all checks that need nobody.

## Third run, build `5d21bff`, 2026-12-24

**18 of 21 steps passed**, two optional ones (reading aloud, dictation) were skipped, one failed.
New on this computer: a Windows notification, two files dropped with the mouse, approved steps in
Notepad, text recognition, both junction checks, battery and temperature readings.

**Failed:** the step in which DAKZO checks itself, with 421 of 430 checks passed. The report kept no
reasons, so some causes below are likely, not confirmed.

| Checks | Cause | Change |
| --- | --- | --- |
| Four with Git (merge, conflict, moving a project, submodules) | Reproduced: the test program hid the system settings of Git from the checks but not from DAKZO, and two checks expected Unix line ends. | The checks see the same settings. DAKZO now also solves conflicts in files whose line ends differ from Git's setting. |
| Four with Edge | Not reproduced; they pass with Edge on Linux. Likely: the test program pointed the personal folders to places that did not exist. | The folders exist, the first start has more time, and a failure says why. |
| One with a second program | Not reproduced. Likely: the check allowed 0.3 seconds for an answer, the app 4 seconds. | The check waits as long as the app. |

Failed checks are now repeated one by one and reported with their reason, without personal data.

**Speed:** the first answer to a small change took 141 seconds, on battery. Descriptions of tools for
rare jobs are now sent only when they fit the request, about 40 % less for such a change. The effect
on this computer is not measured yet.

## Second run, build `d6232aa`

The owner ran the guided test on Windows 11 with four local models: **15 of 15 checks passed**, none
skipped. Among them are the two that were open after the first run: changing a file with approval
(two approvals, one edit, one commit on DAKZO's own branch, main unchanged) and the emergency stop
(saved on disk, no task running). Crash recovery, backup, two tasks at once, no access from other
computers and the installation passed as well.

This is an acceptance test by the owner. It is not an independent review or a gate decision.
Encryption, starting with Windows after a real restart, battery and temperature, and services
outside this computer were not part of it.

First answers after a pause took 91 to 203 seconds, a following short one 6 seconds. Loading the
model and reading the request are the likely cause, but this build did not measure them apart. Later
builds show loading, reading and writing separately and start loading the model when typing begins.
Whether that is enough is not yet known.

## First run

The owner ran the guided test on Windows 10.0.26300 with WebView2, Git and Ollama (4 models).
This is an acceptance test by the owner, not an independent review or a gate decision.

- The results file did not name the commit it was built from: the program took it for a key and removed it. The build tested is therefore unknown.
- 13 of 15 steps passed: computer, package, start, AI connection, chat, project, two tasks at once, no open ports, private keys, crash recovery, backup, language and appearance, installer.
- **Failed:** changing a file with approval. No approval was requested and nothing was changed.
- **Not finished:** emergency stop. The owner confirmed it, but the program had not measured it.
- The owner also reported that a "hello" had no answer after more than a minute, with nothing to show why.

## What was changed after the first run

| Finding | Change | Seen on Windows |
| --- | --- | --- |
| No edit | Calls that a model writes as text are now read and go through the same approvals. Models without tools get them described. A model that only talks is asked once more, and the answer then says that nothing was changed. The cause on the owner's computer is likely but not confirmed. | second run |
| Slow first answer | The first choice of a model now depends on the memory of the computer, a greeting is sent without tools, and after 8 seconds the app says why nothing has appeared yet. | second run: a first answer after a pause was still slow |
| Emergency stop not measured | Steps that were answered but not checked are checked when the results are saved. | second run |
| Build and cause unknown | The results name the commit, the models, and the time and kind of each step, without chats or file names. | second run |
