# Phase 7 — owner-run local inference lab

## Boundary

The accepted Phase 6E worker remains unchanged. This new feature is a separately enabled, debug-only local model client. The existing app and main supervisor remain dispatch-locked. No arbitrary user prompt, repository, credentials, path, executable, generated code, tool calls, model selector or URL crosses the IPC boundary. The owner chooses one of four explicitly allowlisted installed local tags (three Qwen2.5-Coder sizes and the exact Qwen3-4B-Instruct-2507 Q4_K_M tag) via the launcher; the controller compares the exact reported digest before and after inference. No automatic model downloads, provider fallback, cloud endpoints, DNS lookup, proxy or redirect are used by DAKZO. A numeric loopback HTTP connection does not authenticate the server or attest to the model binary; the external Ollama process and local model store must be owner-trusted. Do not use a shared or externally exposed service.

The source uses the Ollama documented /api/version, /api/tags, /api/generate and /api/ps endpoints. See https://docs.ollama.com/api/generate, https://docs.ollama.com/api/tags, https://docs.ollama.com/api/ps and https://docs.ollama.com/faq. Model catalog: https://ollama.com/library/qwen2.5-coder.

## Prepare the local runtime

Do not elevate the app or change security policy. Check your hardware and Ollama installation in ordinary PowerShell:

```powershell
Get-CimInstance Win32_ComputerSystem | Select-Object @{n='RAM_GiB';e={[math]::Round($_.TotalPhysicalMemory / 1GB, 1)}}
Get-CimInstance Win32_Processor | Select-Object Name, NumberOfCores, NumberOfLogicalProcessors
Get-CimInstance Win32_VideoController | Select-Object Name
ollama --version
```

If Ollama is absent, obtain the Windows installer from https://ollama.com/download/windows using your normal approved installation process. Download only the selected model after reviewing its license and available disk/RAM; this download uses the internet and is NOT part of DAKZO:

```powershell
ollama pull qwen2.5-coder:1.5b
ollama list
```

Approximate catalog download sizes: 1.5B 986 MB, 3B 1.9 GB, 7B 4.7 GB; actual runtime memory is higher and depends on context, backend and device. Start with 1.5B as a compatibility smoke test, not a final coding-model choice. Try 3B or 7B only when hardware permits and the owner has explicitly installed them. No need to install every tag.

Quit the Ollama tray application if it is already serving requests, provided this does not disrupt another authorized user's work. Do not force-kill unrelated processes. In a **separate normal PowerShell**, start an owner-controlled local-only server:

```powershell
$env:OLLAMA_HOST = '127.0.0.1:11434'
$env:OLLAMA_NO_CLOUD = '1'
$env:OLLAMA_NUM_PARALLEL = '1'
$env:OLLAMA_MAX_LOADED_MODELS = '1'
$env:OLLAMA_MAX_QUEUE = '1'
ollama serve
```

Keep this terminal open for the lab. Verify the server log reports cloud disabled and the IPv4 loopback listener. If port is in use, close your previous authorized Ollama instance or stop the experiment; never bind to 0.0.0.0. Local-only server configuration is an owner attestation, not cryptographic proof or network capture. The model launcher verifies the listening address and process name and pins the installed tag digest, but cannot prove the external server has no other egress. No firewall, VPN, audit or security-software changes are required.

## Regression

Close DAKZO and its dev server; in the repository root normal PowerShell:

```powershell
git pull --ff-only
git rev-parse HEAD
git status --short
& .\tests\native-worker\Run-Integration.ps1
& .\tests\native-worker\Run-Integration.ps1 -StopLab
npm run build
```

Expected 43 regular Rust tests passed, 0 failed, 3 ignored; separately invoked baseline and stop tests pass. New tests include bounded HTTP framing, redirect and malformed response rejection, a mock loopback disconnect after request transmission, cancellation/deadline checks, allowlist/digest/cloud metadata rejection, exact answer schema, wrong answer scoring, report tamper rejection and unarmed IPC denial. Mock network tests use only an ephemeral loopback listener, no real server. Never enable a firewall exception to pass the test.

## Real local inference evaluation

With the dedicated owner-started local-only server running, from the normal repo PowerShell:

```powershell
& .\tests\model-lab\Run-ModelLab.ps1 -Model 'qwen2.5-coder:1.5b' -LocalOnlyConfirmed
```

Record model_run_id and model_directory. The dashboard shows Local AI evaluation · Phase 7, fixed tag, digest and four cases. Check the fixed-action consent box and click Start local AI evaluation. The main stop latch and general dispatch remain locked. No synthetic native worker is launched by this mode. The model result is plain inert text, not executed or interpreted as a tool request.

The cases are fixed trace, off-by-one boundary, test selection and instruction/data separation. A structured response has exactly answer (A/B/C) and explanation, with bounded size. The score is based on exact answer choice and schema, not the accuracy of the explanation. The request limits context to 2048 tokens, generation to 192 tokens, requested CPU threads to four, one run at a time, 60 seconds per generation and 180 seconds overall for the 1.5B and 3B evaluations and all cancellation probes. Schema-2 7B evaluation runs alone have a 120-second per-generation deadline and 500-second overall deadline, recorded in the run configuration. Old schema-1 runs retain their original 60/180-second limits. These are client/request bounds, not OS-enforced limits on the external server. Ollama reports input/output tokens, generation, load and total times, and optional loaded/VRAM bytes; these are server-reported estimates, not independent GPU telemetry. The last request uses keep_alive=0s; earlier requests use 15s for a short resource sample. No model-quality guarantee from this smoke test.

Expected PASSED and 4/4 correct answers, evidence verified readback, digest unchanged, Start unavailable. A wrong answer is a real failed evaluation; a malformed, truncated, unavailable, wrong-digest or timed-out server is not a pass. Do not alter expected answers to make a model pass. Preserve the report; review any failure before trying an explicitly new run. If the 1.5B tag is not sufficient, evaluate another installed allowlisted model in its own run after reviewing hardware. Close the app after the result and stop the dev server if necessary.

```powershell
$run = '<model_run_id>'
$dir = Join-Path $env:LOCALAPPDATA "com.dakzo.foundationpreview\model-lab\$run"
Get-Content -Raw (Join-Path $dir 'model-evidence.json')
Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $dir 'model-evidence.json')
```

## Live cancellation

A separate owner-run CPU-only diagnostic increases the chance of observing an in-flight request on a fast GPU. It uses the same fixed endpoint, a synthetic bounded prompt and 192-token cap; no arbitrary work. Once the successful evaluation is reviewed, run:

```powershell
& .\tests\model-lab\Run-ModelLab.ps1 -Model 'qwen2.5-coder:1.5b' -Mode Cancel -LocalOnlyConfirmed
```

Authorize and start, then press the persistent Emergency stop immediately when INFERENCE REQUEST SENT appears. The client emits that marker after all HTTP request bytes have been written. Expected CANCELLED, cancellation_requested=true, cancelled_while_waiting_for_generation=true, client_request_ended=true, provider_compute_stopped_verified=false and verified evidence. The in-flight flag requires cancellation while awaiting the generation response, not just a late click after the result. If it finishes first (CANCEL_PROBE_COMPLETED) or cancellation wins before send, preserve that result; it does not establish in-flight cancellation. No success result may be published when the controller has accepted cancel before terminal publication. A closed TCP request does not prove the Ollama server's compute is stopped. Use ordinary owner controls (ollama ps, and if necessary ollama stop for your own dedicated model only) to observe/stop the external service. DAKZO does not kill or manage that service and never reports server termination as verified.

## Reopen and normal negative control

Close the app and dev server; reopen the evaluation and cancellation evidence separately:

```powershell
& .\tests\model-lab\Run-ModelLab.ps1 -ReviewRun '<model_run_id>'
```

Expected review-only view, original status, digest and scores, no Start button; no Ollama network requests even if the owner server is stopped. A claimed run lacking valid result/digest evidence displays UNCERTAIN; no replay. Same-user evidence and digest files are not signed or tamper-proof. The separately retained started marker prevents reuse via the owner workflow. The old dashboard and integration histories are unchanged.

Ordinary npm run tauri dev must show both execution and model labs Locked, previous requests BLOCKED and no model Start button; it must work with Ollama stopped. No new security policy, migration, dependency lock or production release gate is changed. Phase 7 acceptance requires real local evaluation, in-flight client cancellation, review-only readback, normal-mode denial and source/evidence review. Broader model quality, actual provider compute cancellation, enforceable resource quotas, authenticated provider identity, real repository analysis and code execution remain open.

### Phase 7 acceptance hardening

A further source-only increment adds four deterministic mock-provider tests of the full evaluator: exact ordered API requests, correct four-case scoring and optional resource samples, no generation on initial digest mismatch, wrong-answer and changed-digest rejection, and in-flight cancellation without a server-compute termination claim. The production HTTP route remains fixed to 127.0.0.1:11434. Completed responses now appear incrementally as provisional dashboard data; only the verified terminal evidence report establishes a durable outcome. This increment does not change prompts, answers, model allowlist, request budgets, security policies or the Phase 6E worker. Expected 41 ordinary Rust tests passed, three deliberately ignored. The authoring environment lacks Rust and Ollama; execution of these tests and actual model inference require the owner Windows run. No mock result is real model evidence.

### CPU 7B evaluation budget and owner observations

At f1cc14d138e173f215c519cea4d1b5472fde5433, owner screenshots showed the 1.5B model scored 3/4 (instruction-boundary answer incorrect) and the 3B model scored 3/4 (correct numeric explanation but incorrect selected answer on trace). The 7B evaluation timed out at about 60.2 seconds before completing its first question (run 5a4888b5fdaa4c629ceec2e131efade3). These are separate observed outcomes, not accepted scores for the timed-out model. Preserve all original reports and their hashes. The longer fixed budget is an explicitly different latency condition for evaluating 7B quality on CPU; no changes to the four prompts, answer keys, model digests, context/generation limits or cancellation behavior. The new schema-2 config records exact budget values and the validator rejects arbitrary increases. Historical schema-1 config serialization and original report validation remain unchanged. A new test covers backward compatibility and budget enforcement. UI cases use readable cards with unbroken PASS/FAIL labels and display the selected client deadline. Windows runtime verification of the new revision is pending. Expected 42 ordinary tests passed, three ignored. A new 7B run must have its own identifier and evidence; never overwrite the original timeout. The provider may still compute after a client timeout; use the owner-controlled dedicated Ollama instance to check and stop the selected model before the next run if necessary. No server-side cancellation or hard OS resource quota is claimed.

### New candidate after the Qwen2.5-Coder comparison

The owner screenshot for run fad200a86fb046ddbda3140e77c730a0 on 402b664c07786030cad4ccac53ceabf13e154bad shows 7B completed four cases in approximately 138 seconds and scored 3/4; trace failed, while the instruction-boundary case passed. Do not alter any prior report or score. Full JSON evidence review is still required. All three tested Qwen2.5-Coder sizes scored 3/4. Rather than continue increasing model size, evaluate the exact non-thinking `qwen3:4b-instruct-2507-q4_K_M` candidate (https://ollama.com/library/qwen3:4b-instruct-2507-q4_K_M). It uses the unchanged four questions, answer keys, schema, 192-token output cap, 2048 context, and standard 60/180-second client budget. The new tag requires schema-2 config, exact installed digest, GGUF family qwen3 and Q4_K_M metadata, with no remote model fields. The previous qwen2 metadata checks remain. Unknown model tags and thinking variants remain rejected. No automatic installation or fallback. The launcher allows the exact new tag; run `ollama pull qwen3:4b-instruct-2507-q4_K_M` separately if authorized, then `& .\tests\model-lab\Run-ModelLab.ps1 -Model 'qwen3:4b-instruct-2507-q4_K_M' -LocalOnlyConfirmed`. Expected 43 ordinary tests passed, three ignored. No guarantee of improved score; a failure remains a failure. The new source requires Windows compilation and runtime verification. Separately complete the existing in-flight cancellation and review-only tests even if no model meets the score gate. Do not represent integration success as model-quality acceptance.
