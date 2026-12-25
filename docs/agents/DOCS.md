# DOCS.md Spec

- Treat docs as code; minimize maintenance cost.

## Rules

- **Why & contracts only**: Document invariants, quirks, sequencing, ABI, ownership, failure modes. Omit signatures/types/control flow (`// Must be written while VBC is disabled; changing live causes audible pops.`).
- **Single source of truth**: API contracts in `///`; hardware/registers/errata in driver/SoC; Markdown links mental model to source.
- **Diagrams**: Mermaid boundary/interface/data-flow only; 1 concern per diagram; omit line numbers, helpers, bitfields.
- **Mutate in place**: Update/delete stale docs in same commit; forbid changelogs, dates, "Update:" notes.
- **Format**: Tables (memory maps, errors, flags, pinouts) and bullets over prose; no filler/intros/summaries.

## Placement & Limits

| Type | Location | Max Size |
|---|---|---|
| Overview/quickstart | `README.md` | ~80 lines (1 screen) |
| Mental model/diagram | `docs/<subsystem>.md` | ~150 lines (1-2 screens) |
| API/safety contracts | `///` | Concise/item |
| Register quirks/errata | `//` in driver | As needed |

- Split or trim Markdown files requiring a TOC.

## Pre-Commit Checklist

- [ ] Updated `///` or `docs/*.md` for API/ABI/invariant changes.
- [ ] Deleted obsolete docs.
- [ ] Compressed prose to bullets/tables or removed.
- [ ] Verified file paths and symbols.
