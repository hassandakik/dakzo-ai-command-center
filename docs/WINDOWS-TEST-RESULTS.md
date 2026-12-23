# First test on Windows, 2026-12-23

The owner ran the guided test on Windows 10.0.26300 with WebView2, Git and Ollama (4 models).
This is an acceptance test by the owner, not an independent review or a gate decision.

- The results file did not name the commit it was built from: the program took it for a key and removed it. The build tested is therefore unknown.
- 13 of 15 steps passed: computer, package, start, AI connection, chat, project, two tasks at once, no open ports, private keys, crash recovery, backup, language and appearance, installer.
- **Failed:** changing a file with approval. No approval was requested and nothing was changed.
- **Not finished:** emergency stop. The owner confirmed it, but the program had not measured it.
- The owner also reported that a "hello" had no answer after more than a minute, with nothing to show why.

## What was changed afterwards

| Finding | Change | Seen on Windows |
| --- | --- | --- |
| No edit | Calls that a model writes as text are now read and go through the same approvals. Models without tools get them described. A model that only talks is asked once more, and the answer then says that nothing was changed. The cause on the owner's computer is likely but not confirmed. | not yet |
| Slow first answer | The first choice of a model now depends on the memory of the computer, a greeting is sent without tools, and after 8 seconds the app says why nothing has appeared yet. | not yet |
| Emergency stop not measured | Steps that were answered but not checked are checked when the results are saved. | not yet |
| Build and cause unknown | The results name the commit, the models, and the time and kind of each step, without chats or file names. | not yet |
