# Static reverse engineering and reconstruction

## Analysis setup
- Preserve original binary and hash; store a tool project per hash/revision. Import a raw image initially as data if processor/base are uncertain. Add verified executable and non-executable regions separately with correct permissions.
- Triangulate the image base from reset/entry flow, PC-relative references, copy tables, pointer clusters and plausible cross-references. Compare candidate bases; discard if call targets or literal pools frequently leave valid regions.
- Do not interpret contiguous data as all code. ARM literal pools, jump tables, packed assets, alignment and padding fool linear sweep. Prefer reachable instructions and independently corroborated entries.
- Verify mixed ARM/Thumb mode at calls, indirect branches and function pointers. Analyze branches from known instructions, especially exception/boot handlers. Mark mode before disassembling; incorrect mode still produces plausible-looking instructions.
- Distinguish tool heuristics from evidence. Cross-check important instructions in another disassembler, original bytes and architecture manual.

## Function discovery and semantics
1. Start from a verified entry or meaningful string/register cross-reference. Trace data and code xrefs both directions; distinguish true references from numeric coincidences.
2. Recover control-flow graph, indirect branches, switch tables, boundaries, prologue/epilogue, stack balance, and tail calls. Check inbound branches before asserting a boundary.
3. Identify inputs from live-in registers and stack, outputs from callers, and caller/callee-saved registers. Record side effects including MMIO, globals, interrupt masking, allocation and callouts.
4. Infer types by access width, sign/zero extension, arithmetic, stride and alignment. Treat pointer vs integer, signedness, volatile fields, and enum values as uncertain until observed. Build structures from offsets and multiple independent accesses; reserve unknown bytes explicitly.
5. Compare candidate implementations against independently known library routines or compiler output. Similar strings or compiler idioms alone do not prove identity. Account for version, ABI, optimization and inlining.
6. Name functions gradually: address-based -> descriptive tentative -> verified. Propagate types and names through call sites; avoid a global auto-rename that makes later corrections difficult.

## Differential analysis
- Identify unchanged regions using content hashes and anchors before comparing builds. Compare normalized instructions/control flow where relocation changes bytes; keep raw offsets and mapping for each image.
- Compare stock firmware variants for common library routines versus board-specific initialization. A difference is not automatically feature-specific; compiler flags, timestamps, resource changes and relocation can dominate.
- Rank hypotheses by evidence and discriminating experiment. For an unknown LCD function, for example, check calls during init vs redraw, constant/variable values, peripheral range, and trace the rectangle/pixel flow instead of naming solely based on a familiar command byte.

## Clean, maintainable reconstruction
- Recreate behavior and interface in original source where appropriate, with tests for return values, side effects, ordering and failures. Keep uncertain portions marked; write fixtures from relevant inputs/outputs. Respect licenses and user rights; avoid redistributing proprietary firmware.
- For a recovered C prototype, document ABI assumptions, address and mode, observed call sites, return behavior, global accesses, and confidence. Compiler-generated assembly matching is useful for validation, not sufficient proof of all runtime behavior.
- Use a symbol map that preserves stable address keys, original names, aliases and evidence. Capture high-value comments/types in text independent of GUI database format.
- Test regressions and re-check against binary evidence after changing names or inferred structures.
