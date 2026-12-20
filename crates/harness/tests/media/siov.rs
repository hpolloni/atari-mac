//! The SIOV request helpers of the disk system tests (`mod disks` of `media.rs`): the buffer,
//! the device control block, the test program that fills it and calls `$E459`. They are in
//! their own file because `media.rs` is at its code-baseline length (REQ-059).

use atari_core::Machine;

/// The buffer of the SIOV test requests.
pub(crate) const BUFFER: u16 = 0x4000;

/// `LDA #value`, `STA addr`.
pub(crate) fn store(addr: u16, value: u8) -> Vec<u8> {
    let [lo, hi] = addr.to_le_bytes();
    vec![0xA9, value, 0x8D, lo, hi]
}

/// A device control block of the SIOV test program: buffer `$4000`, `DTIMLO` = 7 and
/// `DBYT` = 128 (REQ-623).
#[derive(Clone, Copy)]
pub(crate) struct Dcb {
    /// `DDEVIC`.
    pub(crate) device: u8,
    /// `DUNIT`.
    pub(crate) unit: u8,
    /// `DCOMND`.
    pub(crate) command: u8,
    /// `DSTATS` (the direction).
    pub(crate) stats: u8,
    /// `DAUX1` (`DAUX2` is 0).
    pub(crate) aux: u8,
}

/// A Read of sector `aux` from D1: into `$4000`.
pub(crate) const fn read_sector(aux: u8) -> Dcb {
    Dcb {
        device: 0x31,
        unit: 0x01,
        command: 0x52,
        stats: 0x40,
        aux,
    }
}

/// The SIOV test program of REQ-623: `prefix`, then it fills the device control block,
/// executes `JSR $E459`, stores Y at `$0680` and the processor status at `$0681`, writes
/// `$A5` to `$0600` and loops.
pub(crate) fn siov_program(prefix: &[u8], dcb: Dcb) -> Vec<u8> {
    let mut code = prefix.to_vec();
    for (addr, value) in [
        (0x0300, dcb.device),
        (0x0301, dcb.unit),
        (0x0302, dcb.command),
        (0x0303, dcb.stats),
        (0x0304, 0x00),
        (0x0305, 0x40),
        (0x0306, 0x07),
        (0x0308, 0x80),
        (0x0309, 0x00),
        (0x030A, dcb.aux),
        (0x030B, 0x00),
    ] {
        code.extend(store(addr, value));
    }
    code.extend([
        0x20, 0x59, 0xE4, // JSR $E459
        0x8C, 0x80, 0x06, // STY $0680
        0x08, // PHP
        0x68, // PLA
        0x8D, 0x81, 0x06, // STA $0681
        0xA9, 0xA5, // LDA #$A5
        0x8D, 0x00, 0x06, // STA $0600
    ]);
    // JMP to itself: the code starts at $0706.
    let [lo, hi] = (0x0706 + u16::try_from(code.len()).unwrap()).to_le_bytes();
    code.extend([0x4C, lo, hi]);
    code
}

/// Fills `$4000-$407F` with `$5A`: `LDX #$7F`, `LDA #$5A`, `STA $4000,X`, `DEX`, `BPL`.
pub(crate) const FILL_5A: [u8; 10] = [0xA2, 0x7F, 0xA9, 0x5A, 0x9D, 0x00, 0x40, 0xCA, 0x10, 0xFA];

/// The 128 bytes at `$4000`.
pub(crate) fn buffer(machine: &Machine) -> Vec<u8> {
    (BUFFER..BUFFER + 128)
        .map(|a| machine.peek_ram(a))
        .collect()
}
