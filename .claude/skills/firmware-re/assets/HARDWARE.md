# Hardware evidence notebook

## Device identity
- Handset:
- Board marking / revision:
- SoC marking and CPU identification evidence:
- Firmware artifact ID / hash:
- Flash marking, type and confirmed capacity:
- RAM marking / confirmed capacity and bank evidence:
- LCD flex label, controller ID path, dimensions, bus, rotation:
- Documentation refs (model, revision, pages):
- User authorization and bench restrictions:

Avoid recording private identifiers or customer data. Keep raw captures local.

## Peripherals
| Peripheral | Part / variant | Voltage / clock (measured?) | Interface / signals | Firmware path / MMIO | Claim ID/state |
|---|---|---|---|---|---|
| LCD | | | | | unknown |
| Keypad | | | | | unknown |
| SD | | | | | unknown |
| Audio | | | | | unknown |
| Debug/UART | | | | | unknown |

## Pinout / test points
| Label | Function candidate | Direction / voltage | Evidence | Safety notes / unknowns |
|---|---|---|---|---|
| | | | | |

## Register ledger
| Address / space | Width | Name candidate | Access type | Field / mask | Reset value (if known) | Observed operation | Side effects | Evidence and state |
|---|---:|---|---|---|---|---|---|---|
| | | | unknown | | unknown | | | unknown |

## Logic analyzer / signal capture
| Capture ID | Test stimulus | Probe point / reference | Sample rate, decoder settings | Filename / hash | Observed result | Claim |
|---|---|---|---|---|---|---|
| | | | | | | |

## Hardware test matrix
| Test | Baseline | Candidate | Expected | Actual/measurement | Status | Recovery prerequisites |
|---|---|---|---|---|---|---|
| Boot | | | | | blocked | |
| Color/orientation/window | | | | | blocked | |
| Key scan/debounce | | | | | blocked | |
| Sleep/wakeup | | | | | blocked | |

## Bring-up dependencies / open questions
- Power, clock and reset:
- Pinmux:
- Peripheral / DMA ordering:
- Driver differences by board revision:
- Next safe experiment:
