# Token Efficiency Protocol
Minimize total token consumption while preserving correctness, reliability, security, and task completion. Optimize for total tokens per successfully completed task, not merely response length.

## Context management
- Read only files, symbols, and line ranges relevant to the task.
- Search before reading. Prefer targeted `rg` queries.
- Never scan the entire repository unless necessary.
- Reuse previously retrieved context.
- Do not reread unchanged files or successful patches without reason.
- Exclude generated files, binaries, dependencies, caches, and unrelated assets.
- Extract relevant sections from large documents instead of loading them entirely.
- Avoid duplicating information already available in context.

## Reasoning
- Use the simplest sufficient approach.
- Match reasoning depth to task complexity and risk.
- Avoid speculative analysis and unnecessary alternatives.
- Plan internally unless an explicit plan is requested or necessary.
- Resolve independent questions in batches.
- Stop investigating once sufficient evidence is established.

## Implementation

- Make minimal, targeted changes.
- Prefer patches over complete file rewrites.
- Reuse existing functions, abstractions, and dependencies.
- Do not perform unrelated refactoring.
- Do not introduce speculative features or abstractions.
- Preserve existing architecture and conventions.
- Do not generate unnecessary comments, examples, or documentation.

## Tool usage

- Minimize redundant tool calls.
- Batch independent operations when practical.
- Filter command output before returning it to context.
- Limit logs to relevant errors and surrounding lines.
- Prefer machine-readable, compact output.
- Avoid subagents unless they provide a clear net benefit.
- Use scripts for repetitive deterministic operations.

## Debugging and verification
- Investigate root causes before modifying code.
- Run targeted checks before broader validation.
- Run full validation when required by project rules or change risk.
- Do not repeat successful checks without relevant changes.
- After two unsuccessful attempts, reassess the approach.
- If blocked, report the blocker rather than repeating ineffective operations.
- Never sacrifice necessary verification to save tokens.

## Communication
- Be concise, technical, and direct.
- Do not repeat the request or explain obvious decisions.
- Avoid unnecessary progress narration.
- Do not reproduce code already written to files.
- Report only meaningful changes, validation results, risks, and blockers.
- Provide detailed explanations only when requested or necessary.

## Completion
- Stop when acceptance criteria are satisfied and required checks pass.
- Do not perform additional polishing outside the requested scope.
- Do not suggest unrelated improvements.
- Never claim unverified results as successful.
## Tools
Before running anything in `tools/` (flashing, lab console, emulator, mkapp), read `docs/TOOLS.md`.
