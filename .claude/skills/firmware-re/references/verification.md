# Verification and stop conditions

## Test ladder (do not collapse levels)
| Level | Evidence | Does not establish |
|---|---|---|
| Static | Bytes, xrefs, datasheet, map, diff | Runtime correctness |
| Build | Compiler output, sections, symbols, disassembly | Device compatibility |
| Host | Unit tests, golden fixtures, sanitizers | Actual target ABI/peripherals |
| Emulated | Harness, mapped memory, trace, stubs | Electrical behavior/timing or full SoC |
| Hardware | Device revision, captured results, baseline comparison | Other revisions or untested conditions |

For each requirement record input, expected outcome, actual result, command/tool/version, artifact hash, pass/fail/blocked, and log location. Do not omit failed cases. Distinguish observations from inference and document limits.

### Firmware/driver gates
- Correct architecture, mode, address mapping and ABI independently verified.
- Baseline reproducible; test identifies the original problem.
- Tests exercise normal, empty/min/max, malformed data, alignment and overflow, cancellation/timeouts and relevant race conditions.
- Changes bounded and reviewed; no unexpected binary ranges/sections changed; candidate parse/size checks passed.
- RAM/stack/flash limits from applicable target evidence, or explicitly not known. No unresolved memory overlap or invalid address.
- Physical tests, when permitted, staged against known-good behavior; verify cold boot, repeated operation, idle/sleep and recovery if relevant.
- Deployment is not complete until the necessary device-specific steps are authorized and tested; a build artifact alone remains a candidate.

## Example decision
Task: optimize rendering for reported 240x320 LCD. Calculate 150 KiB for tight full RGB565 frame; propose 8-line 3840 B tile with explicit extra storage. Confirm panel dimensions, bus transfer, stride and rotation from target. Use host golden image test for clipping/blending; mock expected window commands; measure actual target frame latency and heap/stack high water only if hardware is accessible. Do not claim the phone supports the new UI merely because memory arithmetic fits.

## Autonomous iteration
- On failure: preserve logs, check fixture and assumptions, reproduce with smallest input, compare baseline, fix only attributable issue, re-run focused test then regression suite.
- If blocked by no tool/metadata, identify the exact missing artifact (e.g. firmware hash and header bytes, panel flex marking, compiler link map) and provide a safe next experiment. Continue independent local work when useful.
- If risky hardware operations become necessary, stop before executing, request approval with observable benefits, risks and recovery prerequisites. Never invent confirmation.
- On completion summarize exact changes, test outcomes and assumptions, residual uncertainty and actionable next steps. Write notes so another session can reproduce without conversational history.
