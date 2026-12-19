# Target memory map

Target/board/build:
Artifact ID / SHA-256:
CPU / endian / mode evidence:
All ranges are half-open [start, end); addresses hex; lengths in bytes unless specified. Distinguish file offsets, runtime/link VAs, physical addresses, flash offsets and MMIO. Do not fill unknowns from other chips.

## Address spaces and mappings
| Region ID | Address space | Start | End excl. | Size bytes | Permissions / type | Backing artifact + file start/end | Mapping rule / alias | Claim ID/state |
|---|---|---|---|---:|---|---|---|---|
| M-001 | unknown | | | | | | | unknown |

## Boot and section initialization
| Section or region | Source (file offset / VA) | Destination (VA) | Length | Copy / zero / decompress / XIP | Evidence |
|---|---|---|---:|---|---|
| | | | | | |

## MMIO candidates
| Range | Peripheral candidate | Read/write width | Evidence references | Known access/side effects | Unknown |
|---|---|---|---|---|---|
| | | | | | |

## Resource accounting
| Pool | Physical capacity (observed?) | Usable range | Reserved | Static | Peak heap | Stack / ISR | Free/headroom | Claim/test |
|---|---:|---|---:|---:|---:|---:|---:|---|
| | | | | | | | | |

Include alignment/gaps and flash load cost of .data separately; exclude aliases from physical capacity. Document estimates vs measurements and mutually exclusive allocations.

## Known conflicts / unknowns
- Overlaps or aliases:
- Unmapped areas:
- Flash geometry evidence:
- Proposed next validation:
