# Binary triage and image formats

## Read-only first
- Inventory files, byte size, hashes, acquisition and tool version; check if dump is whole chip, prefix, partition, extracted object, RAM capture or a vendor container.
- Run binary_inspector and entropy_map. Inspect start/end and region transitions. High entropy can indicate compression, encrypted data or simply dense data; low entropy can be padding, repeated data or machine code. Neither alone identifies a format.
- Use bounded string/magic searches and inspect context. A signature can occur in arbitrary content or be a nested asset. Validate declared lengths, offsets, version, checksums, structure and full parse before naming a format.
- Compare independent reads and validate no truncation, repeated blocks, or all-FF read failure. Record flash physical size from separate evidence. If changes occur, isolate legitimate mutable sectors rather than assuming every mismatch is acquisition error.

## Address mapping
Use explicit ranges with exclusive ends and units. If a region is directly loaded, runtime_va = load_base + (file_offset - region_file_start); this only applies inside that mapped region. Decompressed, relocated, mirrored and copied regions require their own mapping. Always preserve source file and offsets when extracting.

Look for multiple candidate ARM vectors, entry points, relocation/copy/zero tables, font or UI asset indices, filesystem tables and init code. Test alignment, endian hypotheses and boundaries. Do not assume a canonical header layout from another Spreadtrum chip or phone.

## Resource reconstruction
- Separate generic assets (images, fonts, audio) from containers. Determine compression by parser behavior, repeatable decoding and output checks, not magic alone.
- For bitmap/font data validate width, height, stride, bit order, RGB/BGR, byte order, alpha and row padding. Render known patterns and compare with actual device UI.
- Parse structured data with bounds before every read. Enforce max object/output sizes, reject impossible length/offset combinations and integer overflow. Never auto-execute extracted files or let archive paths escape a controlled directory.
- Determine checksums using known valid samples, exact coverage, byte order, polynomial/initial/final transformations where relevant. Compare against independent samples; don't infer from a one-off match. Never bypass authenticity/integrity enforcement.
- Repack only after parse->serialize of an unchanged fixture yields expected bytes or documented differences. Validate every reference, alignment, size and checksum.

## Reporting
List regions with file offset and length, mapped address if proven, proposed type, evidence, parser/tool version and unknowns. Keep the original independent of extraction output and record hashes for extracted artifacts.
