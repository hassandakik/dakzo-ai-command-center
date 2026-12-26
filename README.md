# DAKZO

**A Windows desktop app that puts AI to work on your projects, and leaves every decision to you.**

You chat with DAKZO. It answers, reads your project, plans, proposes changes and tests them, and shows each step it really took. AI models run on your own computer through [Ollama](https://ollama.com). Cloud AI is optional.

> **In development.** There is no finished release of the app described here. [134 of 235 requirements are done and 71 partly](docs/register/requirements.md). Connections to online services were tested with made-up answers, not yet with real accounts. The only published installer, [v0.2.0](https://github.com/hassandakik/dakzo-ai-command-center/releases/tag/v0.2.0), is an older and quite different version.

## What it does

- **Chat** with streaming answers, branches, attachments and search, in five modes: Ask, Plan, Execute, Review and Automatic.
- **Work on code:** proposes edits, commits and pushes, each with your approval; runs tests in a sandbox; tests local web apps in a browser; reviews changes a second time.
- **Live activity:** what ran, how long it took and what came out. You can pause, resume, redirect, retry or stop it.
- **Larger goals:** roadmaps with steps, schedules, several tasks at once, and going on after a crash or restart.
- **Everyday help:** memory you approve, a calendar, Word and Excel files, email drafts, dictation and a daily summary.
- **Languages:** English, Arabic (right to left) and French.

**Optional services,** each connected with a key or address of your own and off until you connect it:

| Service | What DAKZO does with it |
| --- | --- |
| Groq, Claude, ChatGPT, Grok, DeepSeek, Gemini | Sends only the text you approved. A monthly limit holds before anything is sent. All but Groq are counted at paid prices |
| GitHub | Opens pull requests, answers remarks on them and keeps issues, after your approval. It never merges |
| Gmail | Sends an email you approved. Reads received emails only if you switch that on |
| Render, Vercel, Neon | Watches your applications. Publishes, changes or goes back only if you switch that on, after your approval |
| Google, Apple or Outlook calendar | Reads. Single events of an Apple calendar can be added or changed after your approval |
| ntfy | Sends short messages to your phone |

## Safety

- File changes, commits, pushes and messages wait for your approval. For email you can allow narrow exceptions in advance.
- An emergency stop ends all AI work and stays in force after a restart.
- Recognised keys, passwords and personal details are taken out before a text goes to a cloud AI. Not every one is found, so read the text you approve.
- Keys stay on your computer, protected by your Windows account. Chats can be encrypted.
- AI can be wrong. Check its changes before you rely on them.

No independent security review has taken place yet. What was tested and what is still open stands in the [requirements](docs/register/requirements.md), the [interface list](docs/register/ui-requirements.md) and the [Windows test results](docs/WINDOWS-TEST-RESULTS.md).

## What you need

- Windows 11 with Git and WebView2 (already part of Windows 11)
- [Ollama](https://ollama.com) with at least one model that supports tools, and enough memory for it
- WSL 2 with Podman, only for running a project's tests in the sandbox

The **[user guide](docs/USER-GUIDE.md)** explains the app and how to connect each service.

## Build it yourself

You need Node.js 22, Rust 1.97 and the [Tauri requirements for Windows](https://tauri.app/start/prerequisites/).

```powershell
npm ci
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run tauri -- dev      # start it
npx tauri build           # make the installer
```

An installer you build is not signed, so Windows may warn about it.

GitHub checks each change to the program on Linux and Windows: the tests, the whole app used step by step, and installing and removing it.

| Folder | Content |
| --- | --- |
| [src](src/) | The window: React and TypeScript |
| [src-tauri](src-tauri/) | The program: Rust and Tauri |
| [tests](tests/) | Tests of the window and of the whole app |
| [tools](tools/) | The guided Windows test, sandbox images and other tools |
| [docs](docs/) | User guide, requirements and results |
| [qualification](qualification/) | Preparation for the independent review |

Work happens on the branch `development/autonomous-engine`.

## Earlier versions

The [README of v0.2.0](https://github.com/hassandakik/dakzo-ai-command-center/blob/56b8346387d2e7e5174f23ea4aac42cd08ec52ff/README.md) and the [development history before it](https://github.com/hassandakik/dakzo-ai-command-center/blob/1ecd2c1ae9dcadc942f507dc13f3fcb15274780c/README.md) are kept.

This repository has no license file. The licenses of the parts it uses are in [THIRD-PARTY-NOTICES](docs/THIRD-PARTY-NOTICES.txt).
