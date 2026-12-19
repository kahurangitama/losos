# Authorized local firmware changes

## Gate before modification
- Establish the exact user-owned target, purpose, firmware hash, board revision and current known-good behavior. Work on a separate copy and do not alter original acquisitions.
- Identify complete image/container layout, offset-to-address mapping, instruction state, relevant alignment, section constraints and integrity fields. Do not assume all flash is one executable region.
- Prefer implementing changes in an existing source tree or supported build process over binary editing. Limit local changes to intended functionality; do not modify device identity, SIM/RF/calibration, credentials or security controls. Do not bypass signatures, access restrictions or integrity protections.
- For local changes, document expected input bytes/hash, exact output region, expected length and invariant checks; reject mismatch rather than applying a patch to the wrong revision. If the change relocates code/data or alters image size, prove the mapping, references, format and fit before proceeding.
- Use a reproducible version-controlled patch/build or clearly documented transformation; output a new artifact with SHA-256. Never hand-edit an original, use unreviewed patch tooling or generate an unexplained blob.

## Validate candidate
- Rebuild with correct ISA and ABI; inspect linker map/disassembly, unexpected relocations and section boundaries. For binary changes, verify original expected bytes and independent disassembly of changed regions; review affected callers, data references, flags, and preserved registers.
- Use binary_diff for same-offset range checks; relocation-aware work requires structural comparisons too. Reject unrelated changes, dangling references, overflows and unverified checksum/format assumptions.
- Reparse candidate as its actual container, validate all declared lengths and applicable integrity fields using documented supported mechanisms. Do not present an unverified image as safe to flash.
- Produce a manifest with original/new hashes, tool versions, logical changes, exact affected ranges, validation results and unresolved risks.

## Deployment/recovery decision
- High autonomy is for local offline source/build/test. No write, erase, bootloader reconfiguration, calibration changes or RAM execution on the phone without explicit approval and established device-specific support.
- Before asking for deployment approval, verify backup readability/completeness, exact target/loader compatibility, actual write tool capability, power stability, supported recovery procedure and its prerequisites. If a chip tool documents dump-only support, never infer write support or run a speculative command.
- Stage hardware testing from low-risk nondestructive observations and compare with baseline. Use established documented recovery, not improvised low-level writes. Preserve evidence of any failed test and stop if unexpected power/boot/signal behavior occurs.
- The acceptance record must say whether a candidate was merely built, host-tested, emulator-tested or actually tested on the handset.
