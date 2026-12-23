# Tests on Windows, 2026-12-23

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
