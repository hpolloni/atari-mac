//! Tests of the keyboard scan (REQ-521).
//!
//! A read "on cycle N" is a `peek` after the tick of cycle N, as a CPU read in cycle N sees
//! it. The call contract is in `docs/design/pokey.md`.

use super::{KBCODE, LINE, SK_OVERRUN, irqst, kbcode, key_is_down, keyboard_ready, skstat};
use crate::keyboard;

/// Cycles that each key of the script stays down, and then up (REQ-521).
const KEY_HOLD: u64 = 200 * LINE;

/// Verifies REQ-521: Criterion 3: Two instances run criterion 1. One instance also reads `KBCODE`
/// on each cycle. The reads of `IRQST` and `SKSTAT` (with `peek`) of the two instances are the same
/// on each cycle.
#[test]
fn kbcode_read_no_side_effect() {
    // The script of criterion 1: `SKCTL` = `$03` and `IRQEN` = `$40` come from the setup.
    // Each key is down for 200 x 114 cycles and then up for 200 x 114 cycles.
    let script = [
        (keyboard::A, true),
        (keyboard::A, false),
        (keyboard::S, true),
        (keyboard::S, false),
    ];
    let mut quiet = keyboard_ready(0x03, 0x40);
    let mut reader = keyboard_ready(0x03, 0x40);
    assert_eq!(quiet, reader, "the two instances start the same");
    // The test records the `SKSTAT` at the cycle where each press registers (criterion 1).
    let mut press_a: Option<u8> = None;
    let mut press_s: Option<(u8, u8)> = None;
    for (code, down) in script {
        // An input function applies from the next tick (call contract item 5).
        quiet.set_key(code, down);
        reader.set_key(code, down);
        for _ in 0..KEY_HOLD {
            quiet.tick();
            reader.tick();
            // The machine reads a register after the tick of the cycle (call contract
            // item 2). The reader instance reads `KBCODE` with `read` on each cycle.
            let kbcode_read = reader.read(KBCODE);
            assert_eq!(
                (irqst(&quiet), skstat(&quiet)),
                (irqst(&reader), skstat(&reader)),
                "IRQST and SKSTAT on cycle {}",
                quiet.cycle()
            );
            if key_is_down(&quiet) {
                match code {
                    keyboard::A if press_a.is_none() => press_a = Some(skstat(&quiet)),
                    keyboard::S if press_s.is_none() => {
                        press_s = Some((skstat(&quiet), kbcode_read));
                    }
                    _ => {}
                }
            }
        }
    }
    // Criterion 1: after the press of A registers, `SKSTAT` bit 6 reads 1.
    let a_stat = press_a.unwrap_or_else(|| panic!("the press of A registers"));
    assert_eq!(
        a_stat & SK_OVERRUN,
        SK_OVERRUN,
        "SKSTAT bit 6 after the press of A"
    );
    // Criterion 1: after the press of S registers, `SKSTAT` bit 6 reads 0 and `KBCODE`
    // reads `$3E`.
    let (s_stat, s_code) = press_s.unwrap_or_else(|| panic!("the press of S registers"));
    assert_eq!(s_stat & SK_OVERRUN, 0, "SKSTAT bit 6 after the press of S");
    assert_eq!(s_code, keyboard::S, "KBCODE read after the press of S");
    assert_eq!(
        kbcode(&quiet),
        keyboard::S,
        "KBCODE peeked after the press of S"
    );
    // The reads of `KBCODE` changed no state of the reader instance.
    assert_eq!(quiet, reader, "the state after the script");
}
