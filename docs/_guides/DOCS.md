# DOCS.md — Documentation Guide

Treat documentation like code: every line must earn its place, stay accurate with the implementation, and minimize maintenance cost.

## Core Rules

1. **Document *why* and *contracts*, never *what*.**
   - Do not restate function signatures, types, or obvious control flow.
   - Document invariants, hardware quirks, register sequencing, ABI constraints, ownership rules, and failure modes.
   - *Bad:* `// Sets the sample rate register to the requested rate.`
   - *Good:* `// Must be written while VBC is disabled; changing live causes audible pops.`

2. **Single Source of Truth (link, don't copy).**
   - API contracts live in `///` doc comments next to the trait/function.
   - Hardware details, register maps, and errata live in the driver/SoC module.
   - Markdown docs explain the *mental model* and link to source files—do not duplicate specs across READMEs, docs, and comments.

3. **One diagram per concern (boundary level only).**
   - Keep Mermaid diagrams focused on boundaries, memory addresses, interfaces, and data flow (e.g., software call stack vs. hardware signal path).
   - Never merge unrelated layers into a single giant graph.
   - Omit volatile details (line numbers, internal helper functions, bitfield layouts).

4. **Update in place; delete on sight.**
   - When modifying behavior, replace or delete the obsolete doc text in the same commit.
   - Never append changelogs, dates, or "Update: previously X, now Y" notes. Git history tracks the past; docs describe the present.

5. **Tables and bullets over prose.**
   - Use compact Markdown tables for memory maps, error codes, flags, and pinouts.
   - Keep prose to short, direct sentences. No filler intros, summaries, or motivational phrasing.

## Placement & Size Limits

| Content type | Where it lives | Max target size |
|---|---|---|
| Repo overview & quickstart | `README.md` | 1 screen (~80 lines) |
| Subsystem mental model & diagram | `docs/<subsystem>.md` | 1–2 screens (~150 lines) |
| Public API & safety contracts | Rust `///` doc comments | Concise per item |
| Register quirks & errata | Inline `//` comments in driver | As needed |

If a Markdown file needs a table of contents to navigate, split it by concern or trim it.

## Agent Checklist (Before Finishing a Task)

- [ ] Did I change a public API, ABI, or hardware invariant? Update the nearest `///` comment or `docs/*.md`.
- [ ] Did I remove any stale docs made obsolete by my changes?
- [ ] Can any paragraph I wrote be shortened to a bullet, table row, or deleted?
- [ ] Are all file paths and symbols referenced in docs accurate?
