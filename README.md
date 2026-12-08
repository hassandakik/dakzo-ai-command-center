# DAKZO Autonomous

**Local AI coding, isolated verification, and owner-controlled delivery.**

DAKZO Autonomous is a Windows desktop application that uses locally installed AI models to inspect a software repository, plan changes, implement targeted edits, and verify the result in an isolated environment. The original project remains untouched; verified changes can be reviewed, approved, and exported to a new directory.

**Current release: v0.2.0 — December 8, 2026**  
First verified installed desktop release. This repository is private; GitHub access requires authentication.

## Download

| Release asset | Link |
| --- | --- |
| Windows x64 installer | [DAKZO Autonomous v0.2.0](https://github.com/Hassan-Merhi/dakzo-ai-command-center/releases/download/v0.2.0/DAKZO.Autonomous_0.2.0_x64-setup.exe) |
| SHA-256 checksum | [SHA256SUMS.txt](https://github.com/Hassan-Merhi/dakzo-ai-command-center/releases/download/v0.2.0/SHA256SUMS.txt) |
| Release notes | [v0.2.0 release](https://github.com/Hassan-Merhi/dakzo-ai-command-center/releases/tag/v0.2.0) |

The installer is approximately 3.7 MiB and installs for the current Windows user. Runtime prerequisites are separate.

Verify the downloaded installer in PowerShell before running it:

```powershell
Get-FileHash -LiteralPath "$env:USERPROFILE\Downloads\DAKZO.Autonomous_0.2.0_x64-setup.exe" -Algorithm SHA256
```

Adjust the path if the file was saved elsewhere. The expected SHA-256 is:

```text
B556F603DEE1DAC27F77E16E6EEED52188B391D472D4F72BC36DB1D549D5967F
```

The release asset was independently downloaded and checked against the original verified installer.

## What DAKZO does

- **Repository intelligence:** bounded source indexing, dependency relationships, and targeted context selection.
- **Autonomous development:** AI planning, ordered implementation tasks, checkpoint testing, bounded repair attempts, and review.
- **Local model routing:** Ollama inference with explicit primary and fallback model selection; fallback requires separate owner authorization.
- **Isolated verification:** fixed offline build/test profiles in rootless Podman under WSL 2, with network disabled and resource limits.
- **Durable execution:** retained task state, Git checkpoints, failure diagnostics, cancellation, rollback, and restart recovery.
- **Controlled delivery:** verified diffs, explicit approval, and non-overwriting export.
- **Desktop safety controls:** controller readiness, live progress, emergency stop, and actionable failure messages.

DAKZO is not an unrestricted shell agent. General legacy dispatch remains locked. The autonomous development workflow does not automatically push to GitHub, deploy software, or overwrite the selected source repository.

## Requirements

| Component | Requirement |
| --- | --- |
| Operating system | Windows x64 with WSL 2 support |
| Desktop runtime | Microsoft Edge WebView2 Runtime, installed separately |
| AI inference | Local Ollama server at `127.0.0.1:11434` |
| Models | Compatible installed local coding models; tested Qwen2.5-Coder 3B and 7B |
| Git | Available locally for checkpoint operations |
| Isolation | Ubuntu-24.04 under WSL 2, configured Linux user `dakzo`, rootless Podman |
| Verification | Qualified local container images and the required offline dependencies |
| Resources | Sufficient RAM and disk space for the chosen model and verification profile |

The installer does **not** provision WebView2, Ollama, model weights, WSL, Podman, Git, build images, or offline dependency caches. A new machine needs these prerequisites configured before autonomous development can run.

For an existing Ollama setup, check installed models with `ollama list`. If needed, explicitly download a compatible model using `ollama pull qwen2.5-coder:3b` or `ollama pull qwen2.5-coder:7b`. DAKZO itself does not download models.

For container preparation, see [offline cache inventory and preparation](tools/build-images/Prepare-OfflineCaches.ps1), [offline image build script](tools/build-images/Build-OfflineImages.ps1), and the [owner verification guide](tests/repository-lab/README.md#phase-4-consolidated-owner-verification). Prepare the required Debian package closure and exact verified base image digests before authorizing downloads or building images. These scripts are not a one-click fresh-machine installer.

## Quick start

1. Install the prerequisites and run the verified Windows installer.
2. Launch **DAKZO Autonomous** from the Start menu.
3. Open **AI Development**. Check that the controller is connected and local models are detected.
4. Choose a project directory and inspect it, or use **Create demo workspace** to try the built-in calculator example.
5. Select a primary model. Optionally select a fallback and explicitly authorize escalation.
6. Enter a clear development objective and authorize creation of a fresh local project copy.
7. Start AI development and monitor the plan, task progress, tests, and retained diagnostics.
8. When the run completes, review the verified diff and test evidence. Approve it explicitly and export to a new directory if satisfied.

For the calculator demo, the objective is to repair the failing calculator so that `answer()` returns 42 and all tests pass. The original test must remain unchanged.

Use Emergency stop to request cancellation during active development. Confirm the terminal status and retained evidence; a cancellation request alone is not proof that every external inference process has stopped.

## Supported verification profiles

| Project type | Local image | Verification |
| --- | --- | --- |
| JavaScript / Node.js | `docker.io/library/node:24-bookworm-slim` | Node test runner |
| TypeScript | `localhost/dakzo/typescript-vite-build:1` | Offline npm install, build, tests |
| React / Vite | `localhost/dakzo/typescript-vite-build:1` | Offline npm install, build, tests |
| Rust / Cargo | `localhost/dakzo/rust-build:1` | Locked offline compilation and tests |
| Tauri | `localhost/dakzo/tauri-build:1` | Offline frontend build/tests and Linux Rust tests |

A project must meet the corresponding profile's supported layout, test, manifest, lockfile, dependency-cache and image requirements. Unsupported or unqualified projects are rejected rather than executed through an arbitrary shell. Rust and Tauri verification inside Linux does not certify Windows-specific behavior.

## How it works

```mermaid
flowchart TD
    A[Owner objective and selected project] --> B[Inspect and create disposable copy]
    B --> C[Immutable baseline tests]
    C --> D[Local Ollama planning]
    D --> E[Validated targeted edits]
    E --> F[Rootless Podman verification]
    F -->|Failed within retry budget| G[Diagnose and repair or roll back]
    G --> E
    F -->|Passed| H[Review evidence and diff]
    H --> I[Explicit owner approval]
    I --> J[Export to a new directory]
```

The Windows Rust controller manages authorization, validation, checkpoints, persistent workflow state, and isolation. React and TypeScript provide the desktop interface through Tauri. Model responses are treated as proposals, not execution authority. Generated code is verified using fixed container commands against independently protected tests. The original Windows project is not mounted into the execution container.

## Development from source

The stack is Rust, Tauri 2, React 19, TypeScript, Vite, SQLite, local Ollama, and WSL 2/rootless Podman.

Use the verified source tag for the exact published version. For development, clone the repository's main branch with authenticated Git access. Install Node.js (the qualified Node profile uses Node 24), npm, Rust/Cargo, the Windows MSVC build tools and required Tauri/NSIS prerequisites.

From the repository root, after reviewing dependencies and preparing the appropriate caches, the ordinary trusted-source development commands are:

```powershell
npm.cmd ci --offline --ignore-scripts --no-audit --no-fund
npm.cmd test
npm.cmd run build
cargo test --locked --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1
npm.cmd run tauri -- dev
```

The offline commands require populated local caches. Do not execute unreviewed model-generated projects through these host development commands.

To package the Windows application using the prepared build environment:

```powershell
npm.cmd run tauri -- build
```

See the [repository lab acceptance guide](tests/repository-lab/README.md#phase-4-consolidated-owner-verification) for the explicit full release qualification, local-only live self-development, and focused verification modes. Existing users of the verified installer do not need to rerun the historical qualification.

### Repository layout

| Path | Purpose |
| --- | --- |
| [src/](src/) | React/TypeScript desktop interface |
| [src-tauri/](src-tauri/) | Rust controller, Tauri configuration, application backend |
| [src-tauri/src/development/](src-tauri/src/development/) | Autonomous engine, provider, workspace, checkpoints, orchestration and isolation |
| [tests/frontend/](tests/frontend/) | Frontend regression tests |
| [tests/repository-lab/](tests/repository-lab/) | Acceptance and repository workflow verification |
| [tools/build-images/](tools/build-images/) | Offline build recipes and cache preparation |
| [docs/](docs/) | Development plans and engineering documentation |

## Release verification

The v0.2.0 desktop release was qualified on the owner's Windows environment.

| Check | Reported result |
| --- | --- |
| Frontend regression | 20 passed, 0 failed |
| Rust main regression | 426 passed, 0 failed, 78 explicitly ignored |
| Rust auxiliary regression | 11 passed, 0 failed |
| Exported calculator test | 1 passed, 0 failed |
| Installed desktop startup and model discovery | Passed |
| Explicit fallback authorization and emergency cancellation | Passed |
| Autonomous calculator repair, approval, restart and export | Passed |
| Background console flashing | None observed in the verified desktop runs |
| Installer download integrity | Exact SHA-256 match |

The earlier strict Phase 4 self-development qualification also passed on its preceding tested build. The v0.2.0 report above describes the later desktop corrections and installed release verification. Test counts describe executed checks, not universal compatibility or a comprehensive security certification.

The verified source commit is [95ef2ea](https://github.com/Hassan-Merhi/dakzo-ai-command-center/commit/95ef2ea2e6ac00ab8f78357885eefbe8d612f2cb); the release tag points to merge commit [72dd199](https://github.com/Hassan-Merhi/dakzo-ai-command-center/commit/72dd199420838cdba588a9de2dfbcd2836e47bb7) with the same source tree.

## Security and known limitations

- Local inference depends on a trusted local Ollama service. Small models may still exhaust their bounded planning or repair attempts.
- Verification is deliberately limited to qualified profiles and locally available dependencies; no unrestricted network-enabled build execution is provided.
- Linux containment does not prove Windows runtime compatibility or eliminate all filesystem, same-user, or container escape risks.
- The 78 ignored owner/environment-dependent tests are not counted as executed passes.
- The release audit identified a moderate dependency advisory, [GHSA-wrw7-89jp-8q8g](https://github.com/advisories/GHSA-wrw7-89jp-8q8g), for the locked `glib 0.18.5` dependency. The first corrected version is 0.20.0. It remains a separate maintenance item; upgrading transitive dependencies requires compatibility verification.
- Historical engineering documentation retains one obsolete owner temporary-path reference, as disclosed in the release notes. Existing release history and tags were preserved.

Review all generated changes before using them outside the disposable workspace. Do not weaken isolation or alter protected tests to force a successful result.

## Backup and recovery

The private GitHub repository contains the source, manifests, lockfiles, tests, build recipes, documentation, release installer and checksum. Local application state, generated workspaces, model weights, WSL distributions, Podman images and caches require a separate local backup.

Application-local data is stored under `%LOCALAPPDATA%\com.dakzo.autonomous`. Preserve it before migration or reinstallation. The historical locked preview uses a separate data directory.

Recovery references:

- [v0.2.0 release](https://github.com/Hassan-Merhi/dakzo-ai-command-center/releases/tag/v0.2.0) — verified desktop release.
- [development/autonomous-engine](https://github.com/Hassan-Merhi/dakzo-ai-command-center/tree/development/autonomous-engine) — retained development branch.
- [Locked preview v0.1.0](https://github.com/Hassan-Merhi/dakzo-ai-command-center/tree/release/locked-preview-v0.1.0) — preserved historical release branch.
- [Historical README and qualification ledger](https://github.com/Hassan-Merhi/dakzo-ai-command-center/blob/72dd199420838cdba588a9de2dfbcd2836e47bb7/README.md) — full original documentation, including rejected and superseded milestones, preserved at the release commit.

The main README describes the current autonomous application; historical synthetic lab records remain separate and retain their original scope and conclusions.
