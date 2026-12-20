---
id: SLICE-05
title: Disk drive
status: done
depends_on: "SLICE-04"
packages:
  - id: WP-1
    title: POKEY serial port
    status: done
    requirements: [REQ-502, REQ-516, REQ-517, REQ-525, REQ-526, REQ-527, REQ-528, REQ-529, REQ-530, REQ-531, REQ-532, REQ-533]
  - id: WP-2
    title: SIO disk drive and ATR images
    status: done
    requirements: [REQ-016, REQ-615, REQ-616, REQ-617, REQ-618, REQ-619, REQ-620, REQ-621, REQ-622, REQ-623, REQ-624, REQ-625, REQ-626, REQ-627, REQ-628, REQ-629, REQ-630, REQ-631, REQ-632, REQ-633, REQ-634, REQ-635, REQ-636, REQ-637, REQ-638]
  - id: WP-3
    title: Executable boot
    status: done
    requirements: [REQ-612, REQ-613, REQ-614, REQ-012]
  - id: WP-4
    title: Disk speed in the frontend
    status: done
    requirements: [REQ-094, REQ-095]
---
# SLICE-05: Disk drive

## Goal

The emulator has an emulated disk drive D1: on the SIO bus. It boots an ATR disk image, and a program can write sectors to the image.

## Work packages

| Package | Title | Requirements |
| --- | --- | --- |
| WP-1 | POKEY serial port | REQ-502, REQ-516, REQ-517, REQ-525, REQ-526, REQ-527, REQ-528, REQ-529, REQ-530, REQ-531, REQ-532, REQ-533 |
| WP-2 | SIO disk drive and ATR images | REQ-016, REQ-615, REQ-616, REQ-617, REQ-618, REQ-619, REQ-620, REQ-621, REQ-622, REQ-623, REQ-624, REQ-625, REQ-626, REQ-627, REQ-628, REQ-629, REQ-630, REQ-631, REQ-632, REQ-633, REQ-634, REQ-635, REQ-636, REQ-637, REQ-638 |
| WP-3 | Executable boot | REQ-612, REQ-613, REQ-614, REQ-012 |
| WP-4 | Disk speed in the frontend | REQ-094, REQ-095 |

WP-4 (added on 2026-11-21) gives the disk the same speed rules as the tape: the shortcut is on by default, and turbo runs while the drive transfers data (OI-056).

On 2026-11-20 the lead moved REQ-012 from WP-2 to WP-3: its tests also need `--xex`.

On 2026-11-20 the lead moved REQ-012 (from SLICE-04 WP-3) to WP-2, REQ-016 (from SLICE-08 WP-3, because SLICE-08 now comes before this package and the ATR loader is the last media loader) to WP-2, and REQ-612 to REQ-614 (from SLICE-04 WP-1) to WP-3: the XEX boot loads the program through D1: (REQ-636). SLICE-04 WP-1 has the XEX parser, the boot image and the loader. WP-3 needs WP-1 and WP-2.

WP-2 uses AltirraOS for the boot and SIOV tests (OI-040). The disk format and OS interface
sources are ATR-FMT and TRN (OI-036). Format `$21` gives SD after an ED Percom block
(OI-033). The drive uses bit 3 for write protection (OI-034) and the timing of the
media design (OI-037).

### Test rule for each package (REQ-027)

Each test in the design test plans must run. Each `test` requirement must have at least one test that runs.

REQ-502 (initialization mode) and REQ-533 (two-tone mode) are in this slice, not in SLICE-03, because some of their criteria need the pot scan (SLICE-04), serial input and force break.

## Done when

1. The OS boots a disk image from D1: (REQ-636).
2. A program writes sectors, and the exported image has the new data (REQ-637).
3. `make check` passes, and the gates show no requirement of the slice as `missing`.
