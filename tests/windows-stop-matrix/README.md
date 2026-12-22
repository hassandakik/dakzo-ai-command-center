# Windows emergency stop regression matrix

The December 22, 2026 run exercised the instrumented debug build of
`c76137ebf86452f027ea90eef89f99e581b9a052`. All seven scenarios had 20
distinct trials with matching restart observations. All 140 met the provisional
development benchmarks. No operational qualification or G02 credit is claimed.

## Stop button

Worst observed times in milliseconds, with each column maximized separately.
The pre-click sample was taken in native code before returning control to
WebView2 for an automated DOM click. This bounds the interval from the click
to handler entry from above. The remaining persistence columns use the same
pre-click origin. Cancellation is measured from handler entry.

| Scenario | Handler | Cancellation | Marker | Journal |
| --- | ---: | ---: | ---: | ---: |
| Preparation | 21.5783 | 0.0204 | 183.6855 | 232.5440 |
| Export | 19.6815 | 0.0254 | 90.6388 | 132.9476 |
| Model listing | 18.1672 | 0.0371 | 126.5325 | 164.2959 |
| 32 blocked calls | 19.3635 | 0.0227 | 134.0941 | 151.7494 |
| Suspended controller with polling | 20.6525 | 0.0189 | 93.5090 | 4494.1033 |

The first two columns each had a 100 ms benchmark. All 100 trials observed
both persistence events and a latched gate after abrupt desktop termination
and restart. The journal can lag the local marker while the controller is
suspended. These restarts took place after both writes. Crashes between writes
and power loss remain outside this measurement.

## Automatic cancellation without clicking Stop

| Fault | Fault to detection (ms) | Detection to cancellation (ms) | Total (ms) |
| --- | ---: | ---: | ---: |
| Controller terminated | 76.3599 | 0.0557 | 76.3629 |
| Controller suspended | 2996.4981 | 0.0511 | 2996.5492 |

The 500 ms benchmark begins at detection. All 40 trials observed second
instance refusal and subsequent lock reacquisition after desktop termination.
Reacquisition tests lock availability only. It grants no permission to run.
The refusal observation alone cannot establish the order of every startup
recovery operation.

## Scope and reproduction

The adjacent PowerShell runner pins the tested base and verifies its embedded
test patch and six instrumented files. Use only in a separately authorized
Windows fault test with a local DAKZO-AUTONOMOUS checkout under the user
profile, cached dependencies, ordinary PowerShell and WebView2. It creates
a temporary worktree, separate app identity and fresh data directories,
suspends or terminates disposable controllers and forcibly closes test windows.
It leaves the test directories and a local results log for inspection. Do
not install the trial executable. No fault hooks are compiled into the product.

The test uses injected stalls, a synthetic cancellation flag and simulated
button activation. Container recovery was disabled in the test build.
The figures measure cancellation signaling, not worker exit, independent
enforcement, protected restart or physical input latency. The later staging
helper change at 37f9d28 was outside the exercised path. No new binary was
tested on that revision.
