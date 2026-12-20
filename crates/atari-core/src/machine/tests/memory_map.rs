//! Tests of the memory map, the bank switch and the DMA view of the map
//! (`docs/design/system.md`, "Test plan").

use super::{
    Machine, RESET_MAP, cart_8k, cart_16k, config, cpu_read, cpu_write, machine, machine_with,
    map_view, maxflash, os_rom, set_ddrb_orb, set_portb,
};
use crate::antic::{DmaKind, DmaMemory as _};
use crate::debug::BusAccess;

/// Pokes `code` into the RAM at `start`, ends the power-on reset sequence, starts the CPU at
/// `start`, and runs `cycles` machine cycles. The reset sequence ends when the vector load
/// gives the program counter a value above zero; the test fixtures have a vector above zero.
/// The caller checks the CPU registers afterwards.
fn run_ram_code(m: &mut Machine, code: &[u8], start: u16, cycles: u32) {
    for (addr, byte) in (start..).zip(code) {
        m.poke_ram(addr, *byte);
    }
    for _ in 0..64 {
        if m.cpu().registers().pc != 0 {
            break;
        }
        m.run_cycle();
    }
    assert_ne!(m.cpu().registers().pc, 0, "the reset sequence ended");
    // At this point the CPU waits at a boundary: give it the program address.
    m.cpu_mut().registers_mut().pc = start;
    for _ in 0..cycles {
        m.run_cycle();
    }
}

/// Verifies REQ-209: with `PORTB` pin 7 = 1, a CPU write and then a CPU read of each
/// address in `$5000-$57FF` give the written value (RAM) (criterion 3).
#[test]
fn self_test_disabled_by_bit_7() {
    let mut m = machine();
    set_portb(&mut m, 0xFF);
    for addr in 0x5000..=0x57FF_u16 {
        let [lo, hi] = addr.to_le_bytes();
        let value = lo ^ hi ^ 0xA5;
        cpu_write(&mut m, addr, value);
        assert_eq!(cpu_read(&mut m, addr), value, "RAM at ${addr:04X}");
    }
}

/// Verifies REQ-210: with RD5 inactive, a CPU read of `$A000` gives BASIC byte `$0000` with
/// `PORTB` pins = `$FD`, and RAM with `PORTB` pins = `$FF` (criterion 2).
#[test]
fn basic_after_cartridge_disabled() {
    let mut basic = vec![0xBB; super::super::BASIC_ROM_SIZE];
    basic[0] = 0xB0;
    let mut m = Machine::new(super::MachineConfig {
        basic_rom: Some(basic),
        ..config(os_rom(), Some(maxflash()))
    })
    .unwrap();
    m.poke_ram(0xA000, 0x5A);
    set_portb(&mut m, 0xFD);
    assert_eq!(
        cpu_read(&mut m, 0xA000),
        0x00,
        "RD5 active: cartridge bank 0"
    );
    let _read = cpu_read(&mut m, 0xD510);
    assert_eq!(
        cpu_read(&mut m, 0xA000),
        0xB0,
        "RD5 inactive, BASIC on: BASIC byte $0000"
    );
    set_portb(&mut m, 0xFF);
    assert_eq!(
        cpu_read(&mut m, 0xA000),
        0x5A,
        "RD5 inactive, BASIC off: RAM"
    );
}

/// Verifies REQ-210: with RD4 active, a CPU read of `$8000` gives the cartridge byte; with
/// RD4 inactive, it gives RAM (criterion 3).
#[test]
fn cartridge_rd4_before_ram() {
    let mut m = machine_with(Some(cart_16k()));
    m.poke_ram(0x8000, 0x77);
    assert_eq!(
        cpu_read(&mut m, 0x8000),
        0xCC,
        "RD4 active: the cartridge byte"
    );
    let mut small = machine_with(Some(cart_8k()));
    small.poke_ram(0x8000, 0x77);
    assert_eq!(cpu_read(&mut small, 0x8000), 0x77, "RD4 inactive: RAM");
}

/// Verifies REQ-212: code in RAM: `STA $D301` with `$FE` disables the OS ROM, and the next
/// instruction `LDA $E000` reads the RAM value `$AA` (criterion 1).
#[test]
fn bank_switch_next_cpu_access() {
    let mut m = machine();
    m.poke_ram(0xE000, 0xAA);
    // The setup of criterion 1: all bits output (`DDRB` = `$FF`), the output register
    // `$FF`, and `PBCTL` = `$3C` selects the data register. The OS ROM shows at `$E000`.
    set_portb(&mut m, 0xFF);
    cpu_write(&mut m, 0xD303, 0x3C);
    assert_eq!(cpu_read(&mut m, 0xE000), 0x20, "OS image byte $2000 before");
    // The program of criterion 1, in the RAM at $0300. The last jump loops to itself, so
    // register A keeps its value.
    let code = [
        0xA9, 0xFE, // LDA #$FE
        0x8D, 0x01, 0xD3, // STA $D301: pin 0 goes low, the OS ROM is off after this write
        0xAD, 0x00, 0xE0, // LDA $E000: the next instruction reads RAM
        0x4C, 0x08, 0x03, // $0308: JMP $0308
    ];
    run_ram_code(&mut m, &code, 0x0300, 200);
    assert_eq!(m.cpu().registers().a, 0xAA, "A after LDA $E000");
    // The map changed under the running program: a direct read gives RAM too.
    assert_eq!(cpu_read(&mut m, 0xE000), 0xAA, "RAM after the program");
}

/// Verifies REQ-212: code in RAM: a write of `$01` to `DDRB` (output register `$00`)
/// disables the OS ROM, and the next `LDA $E000` reads the RAM value `$AA` (criterion 2).
#[test]
fn ddrb_switch_next_cpu_access() {
    let mut m = machine();
    m.poke_ram(0xE000, 0xAA);
    // The setup of criterion 2: the output register `$00`, `DDRB` = `$00`, and `PBCTL` =
    // `$38` selects `DDRB`. All bits are inputs; bits 0, 1 and 7 pull up, so the OS ROM
    // shows at `$E000`.
    set_ddrb_orb(&mut m, 0x00, 0x00);
    cpu_write(&mut m, 0xD303, 0x38);
    assert_eq!(cpu_read(&mut m, 0xE000), 0x20, "OS image byte $2000 before");
    // The program of criterion 2, in the RAM at $0300. The write of `$01` makes bit 0 an
    // output at level 0: pin 0 goes low and the OS ROM is off. The last jump loops to
    // itself, so register A keeps its value.
    let code = [
        0xA9, 0x01, // LDA #$01
        0x8D, 0x01, 0xD3, // STA $D301: DDRB = $01
        0xAD, 0x00, 0xE0, // LDA $E000: the next instruction reads RAM
        0x4C, 0x08, 0x03, // $0308: JMP $0308
    ];
    run_ram_code(&mut m, &code, 0x0300, 200);
    assert_eq!(m.cpu().registers().a, 0xAA, "A after LDA $E000");
    // The map changed under the running program: a direct read gives RAM too.
    assert_eq!(cpu_read(&mut m, 0xE000), 0xAA, "RAM after the program");
}

/// The number of NOPs before the first write in the phase search of
/// [`bank_switch_next_dma_access`]. The sled puts the first write after the first few
/// display-list reads, so the test sees the OS byte from those reads before the switch.
const SEARCH_SLED: u16 = 1_000;

/// The bounds of the phase search of [`bank_switch_next_dma_access`]: this many steps of
/// the sled length, and this many machine cycles in one step.
const SEARCH_STEPS: u16 = 64;
const SEARCH_WINDOW: usize = 4_000;

/// What one step of the phase search observed: the CPU write of `$FE` to `$D301` in
/// machine cycle `write_cycle`, and the ANTIC display-list read in the next cycle. `dlist`
/// is the display-list pointer entering that cycle and `dma_data` the byte the read gives.
/// `rom_reads` counts the display-list reads before the write, and `rom_bytes` is `true`
/// while every one of them gave the OS byte `$20`.
struct DmaSwitch {
    /// The index of the machine cycle of the write.
    write_cycle: usize,
    /// The index of the machine cycle of the display-list read.
    dma_cycle: usize,
    /// The display-list pointer entering the cycle of the read.
    dlist: u16,
    /// The byte that the read gives.
    dma_data: u8,
    /// The number of display-list reads before the write.
    rom_reads: usize,
    /// Every display-list read before the write gave `$20`.
    rom_bytes: bool,
}

/// One step of the phase search: a new machine with the display list at `$E000`, the RAM
/// byte `$AA` at `$E000`, and a program at $0300: `SEARCH_SLED + sled` NOPs, then a loop
/// that sets the display list to `$E000` again and writes `$FE` to `$D301`. It runs at most
/// `limit` machine cycles from the start of the machine. It returns `Some` when a write of
/// `$FE` to `$D301` is followed by a display-list DMA read, else `None`.
fn dma_switch_step(sled: u16, limit: usize) -> Option<DmaSwitch> {
    let mut m = machine();
    // The memory control: all bits output, the output register `$FF` (the OS ROM on), and
    // `PBCTL` bit 2 = 1, so a write to `$D301` goes to the output register.
    cpu_write(&mut m, 0xD303, 0x00);
    cpu_write(&mut m, 0xD301, 0xFF);
    cpu_write(&mut m, 0xD303, 0x04);
    cpu_write(&mut m, 0xD301, 0xFF);
    // ANTIC: display-list DMA on (DMACTL bit 5) and the display list at `$E000`.
    cpu_write(&mut m, 0xD400, 0x20);
    cpu_write(&mut m, 0xD403, 0xE0);
    cpu_write(&mut m, 0xD402, 0x00);
    // RAM under the OS ROM area: the byte the switched map shows.
    m.poke_ram(0xE000, 0xAA);
    // The program: the sled, then the loop at its end. Each pass of the loop sets the
    // display-list pointer to `$E000`, so a pass without an interim read starts at
    // `$E000`.
    let start = 0x0300 + SEARCH_SLED + sled;
    let mut code = vec![0xEA; usize::from(start - 0x0300)];
    code.extend_from_slice(&[
        0xA9, 0xE0, // LDA #$E0
        0x8D, 0x03, 0xD4, // STA $D403: DLISTH = $E0
        0xA9, 0x00, // LDA #$00
        0x8D, 0x02, 0xD4, // STA $D402: DLISTL = $00
        0xA9, 0xFE, // LDA #$FE
        0x8D, 0x01, 0xD3, // STA $D301: pin 0 goes low, the OS ROM off
        0x4C, // JMP start: the loop runs again
    ]);
    code.extend_from_slice(&start.to_le_bytes());
    for (addr, byte) in (0x0300_u16..).zip(&code) {
        m.poke_ram(addr, *byte);
    }
    // Run the machine and watch the two events of criterion 3 in every cycle.
    let mut started = false;
    let mut write_cycle: Option<usize> = None;
    let mut rom_reads = 0_usize;
    let mut rom_bytes = true;
    for idx in 0..limit {
        let dlist = m.antic.debug_state().dlist;
        m.run_cycle();
        if !started && m.cpu().registers().pc != 0 {
            // The reset sequence ended: the CPU starts at $0300.
            m.cpu_mut().registers_mut().pc = 0x0300;
            started = true;
        }
        let access = m.last_access;
        let out = m.last_out;
        if matches!(
            access,
            Some(BusAccess {
                addr: 0xD301,
                value: 0xFE,
                write: true
            })
        ) {
            write_cycle = Some(idx);
        }
        if out.halt && out.dma == DmaKind::DisplayList {
            match write_cycle {
                None => {
                    rom_bytes &= out.dma_data == 0x20;
                    rom_reads += 1;
                }
                Some(write) if write + 1 == idx => {
                    return Some(DmaSwitch {
                        write_cycle: write,
                        dma_cycle: idx,
                        dlist,
                        dma_data: out.dma_data,
                        rom_reads,
                        rom_bytes,
                    });
                }
                Some(_) => {}
            }
        }
    }
    None
}

/// Verifies REQ-212: the CPU write that disables the OS ROM is in machine cycle c, and an
/// ANTIC DMA read of `$E000` in cycle c+1 returns `$AA` (criterion 3). The display list at
/// `$E000` makes ANTIC read that page once per mode line. A bounded phase search finds the
/// alignment of the write with a display-list read. The pointer proves the address, the
/// byte proves the source, and the reads before the write show the OS byte `$20` first.
#[test]
fn bank_switch_next_dma_access() {
    let found = (0..SEARCH_STEPS)
        .find_map(|sled| dma_switch_step(sled, SEARCH_WINDOW))
        .expect("a display-list read follows the write inside the search");
    assert_eq!(
        found.dma_cycle,
        found.write_cycle + 1,
        "the read is in the next cycle"
    );
    assert_eq!(found.dlist, 0xE000, "the pointer at the read: $E000");
    assert_eq!(found.dma_data, 0xAA, "the read gives the RAM byte");
    assert!(found.rom_reads > 0, "display-list reads before the write");
    assert!(found.rom_bytes, "every earlier read gave the OS byte $20");
}

/// Verifies REQ-213: with `PORTB` pins = `$FF`, an ANTIC DMA read of `$E000` gives OS image
/// byte `$2000` (criterion 1).
#[test]
fn dma_reads_os_rom() {
    let mut os = os_rom();
    os[0x2000] = 0x5A;
    let mut m = Machine::new(config(os, None)).unwrap();
    set_portb(&mut m, 0xFF);
    m.poke_ram(0xE000, 0xAA);
    assert_eq!(m.mem.dma_read(0xE000), 0x5A, "OS image byte $2000");
}

/// Verifies REQ-213: with `PORTB` pins = `$FE` and RAM at `$E000` = `$AA`, an ANTIC DMA read
/// of `$E000` gives `$AA` (criterion 2).
#[test]
fn dma_reads_ram_under_os() {
    let mut m = machine();
    set_portb(&mut m, 0xFE);
    m.poke_ram(0xE000, 0xAA);
    assert_eq!(m.mem.dma_read(0xE000), 0xAA, "RAM under the OS ROM");
}

/// Verifies REQ-213: an ANTIC DMA read of `$D300` leaves `PACTL` bit 7 = 1, and a counting
/// test cartridge counts exactly one access for one DMA read of `$D500` (criterion 4).
#[test]
fn dma_read_no_side_effects() {
    let mut m = machine_with(Some(cart_16k()));
    cpu_write(&mut m, 0xD302, 0x3C); // PACTL
    m.pia.set_ca1(false); // an active (negative) edge on CA1 sets PACTL bit 7
    assert_eq!(m.pia.peek(2), 0xBC, "PACTL bit 7 = 1 before");
    assert_eq!(m.mem.dma_read(0xD300), 0xFF, "DMA read of $D300");
    assert_eq!(m.pia.peek(2), 0xBC, "PACTL bit 7 = 1 after");

    let count = |m: &Machine| m.mem.cart.as_ref().unwrap().control_accesses;
    assert_eq!(count(&m), 0, "no access before");
    let _value: u8 = m.mem.dma_read(0xD500);
    assert_eq!(count(&m), 1, "one access for one DMA read of $D500");
}

/// Verifies REQ-214: with no cartridge, a CPU read of each address in `$D500-$D5FF` gives
/// `$FF` (criterion 2).
#[test]
fn cartridge_control_without_cartridge_reads_ff() {
    let mut m = machine();
    for addr in 0xD500..=0xD5FF_u16 {
        assert_eq!(cpu_read(&mut m, addr), 0xFF, "CPU read of ${addr:04X}");
    }
}

/// Verifies REQ-214: a test cartridge that returns `None` for `$D500` gives `$FF` for a CPU
/// read of `$D500` (criterion 3).
#[test]
fn undriven_cartridge_control_reads_ff() {
    // A 16 KB cartridge: it drives its ROM at `$8000-$BFFF`, but no cartridge kind drives
    // the data bus for a read of `$D5xx` (the control accesses select a bank only).
    let mut m = machine_with(Some(cart_16k()));
    assert_eq!(cpu_read(&mut m, 0x8000), 0xCC, "the cartridge drives $8000");
    assert_eq!(cpu_read(&mut m, 0xA000), 0xCC, "the cartridge drives $A000");
    assert_eq!(cpu_read(&mut m, 0xD500), 0xFF, "CPU read of $D500");
}

/// Verifies REQ-223: while `PORTB` bits 2-6 read 1 as floating bits, CPU reads of `$C000`,
/// `$A000` and `$5000` give the same values as before the write to `DDRB` (criterion 6).
#[test]
fn floating_bits_do_not_change_map() {
    let mut m = machine();
    // All bits output 1: the pins are `$FF`, and bits 2-6 output 1, so they read 1 as
    // floating bits when they become inputs.
    set_ddrb_orb(&mut m, 0xFF, 0xFF);
    let before = map_view(&mut m);
    assert_eq!(before, RESET_MAP, "the map before the write to DDRB");
    // Bits 2-6 become inputs.
    cpu_write(&mut m, 0xD303, 0x00); // PBCTL: select DDRB
    cpu_write(&mut m, 0xD301, 0x00);
    cpu_write(&mut m, 0xD303, 0x04); // PBCTL: select the data register
    // While the bits float high, a read of PORTB shows them as 1 ...
    assert_eq!(
        cpu_read(&mut m, 0xD301),
        0xFF,
        "bits 2-6 read 1 as floating"
    );
    // ... and the map does not change: the memory map sees only the pull-ups on bits 0, 1
    // and 7 (REQ-211), which keep their levels here.
    assert_eq!(map_view(&mut m), before, "the map while the bits float");
}
