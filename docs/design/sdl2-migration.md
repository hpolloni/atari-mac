# SDL2 migration plan

Status: implemented for Slices 1 and 2 (2026-12-24). Slice 3 can start after the OI-059
user decision of 2026-12-24, and Slice 4 waits for the user demonstrations.

## Scope

This document is the plan to replace `minifb` with SDL2 in the `atari-mac` frontend.
SDL2 replaces `minifb` for the window, the keyboard and the game controller input.
`cpal` stays the audio output. The frontend keeps no second window or input implementation
(user decision, 2026-12-24; `docs/design/architecture.md`, "Frontend").

The requirements in scope are REQ-007, REQ-008, REQ-009, REQ-010, REQ-011, REQ-013,
REQ-017, REQ-019, REQ-040 to REQ-042, REQ-058 to REQ-060, REQ-083, REQ-085, REQ-096,
REQ-097, REQ-098 and REQ-099. The core (`crates/atari-core`) and the harness
(`crates/harness`) do not change.

This plan changes no Rust source and no manifest. The slices in "Implementation slices"
are for the coder.

## Current state

| Path | Current role |
| --- | --- |
| `Cargo.toml` | `minifb` 0.29.0 with feature `x11`; `cpal` 0.18.2; `png` 0.18.1 |
| `src/window.rs` | `minifb` window loop on the main thread, emulation thread, `Shared` |
| `src/keymap.rs` | `minifb::Key` to `Action`, `InputState::from_keys` |
| `src/frontend.rs` | `Frontend::step(&mut self, keys: &[Key])`, `render`, `window_size` |
| `src/error.rs` | `FrontendError::Window(minifb::Error)` |
| `src/lib.rs`, `src/main.rs` | Expect of `clippy::multiple_crate_versions` for `minifb` |
| `tests/frontend_log.rs` | `minifb::Key` in input helper calls |
| `tests/cli.rs`, `tests/cli_errors.rs` | `use minifb as _;` |
| `docs/design/architecture.md` | Current `minifb` design, "Frontend", "Default key mapping", "Key map file" |

`src/frontend.rs` is on the line baseline of REQ-059 (`lines src/frontend.rs 2128`). It
must not become longer. Put new code in `src/window.rs` or a new module.

`docs/design/architecture.md` has an uncommitted edit that states the user decision of
2026-12-24. Keep that edit.

## Affected requirements and documents

| Requirement | Change | Verification after the change |
| --- | --- | --- |
| REQ-007 | Text unchanged. The window loop moves to SDL2. | User runs the demonstration again: `--frames 600` with window and audio, and `--headless --frames 6000`. Update `docs/verification/REQ-007.md` only with the user's confirmation. |
| REQ-008 | Text unchanged. Implementation changes from `minifb` to SDL2. | User confirms scale 2, scale 3, title and typing. Update `docs/verification/REQ-008.md` only with the user's confirmation. Add unit test `rgb24_encodes_red_green_blue` to the REQ-008 test plan row. |
| REQ-009 | Acceptance text unchanged. The host key type is the new `HostKey`, not `minifb::Key`. | Existing `src/keymap.rs` unit tests keep their names. Add `sdl_scancodes_map_to_host_keys` in `src/host_key.rs` to its test plan row. |
| REQ-010 | Default key mapping unchanged. REQ-010 is amended with the two-controller hotplug mapping (user decision, OI-059, 2026-12-24; owner answer, 2026-12-24). No new requirement ID range is opened. | Existing `src/keymap.rs` test `joystick_keys` unchanged. The REQ-010 test plan row names the new controller tests. |
| REQ-011 | Text and `cpal` output unchanged. SDL2 audio is not initialized. | User runs the `--audio-stats` demonstration again. Update `docs/verification/REQ-011.md` only with the user's confirmation. |
| REQ-013 | Headless mode unchanged. `--headless` opens no SDL2 window and no SDL2 audio. | `tests/cli.rs` tests unchanged and pass. |
| REQ-017 | Default keys unchanged. | Existing `src/keymap.rs` test `control_keys` and `src/frontend.rs` test `pause_stops_frames` unchanged. |
| REQ-019 | `render` and `convert_row` unchanged. The window copies the rendered pixels to an SDL2 texture. | Existing REQ-019 tests unchanged and pass. |
| REQ-083 | `shown` counts each successful texture present. | Existing statistics tests unchanged and pass. |
| REQ-085 | Frontend log records unchanged. Window errors use the same `window: <message>` text. | Existing log tests unchanged and pass. |
| REQ-096, REQ-097 | Usage errors unchanged. | `tests/cli_errors.rs` unchanged after the dependency import change. |
| REQ-098, REQ-099 | Draft requirements. File format, names and rules do not change. Design text replaces `minifb::Key` with `HostKey`. | Existing key map tests in `src/keymap.rs` keep their names. |
| REQ-040, REQ-041 | No unsafe code in our source. Gates keep their rules. | `make check` on macOS. |
| REQ-058, REQ-059 | New code must stay below the complexity and line limits. `src/frontend.rs` stays at or below 2128 lines. | `make spec-check`. |
| REQ-060 | New changed lines need mutants that a test catches. | `make mutants`. |

No requirement status changes. No new requirement is added. Owner answer (2026-12-24):
amend REQ-010 to cover the SDL2 controller input, and do not open a new requirement ID
range for this migration. The user decision for OI-059 (2026-12-24) is option 4: two game
controllers map to joystick 1 and joystick 2, with hotplug.

Changes to `docs/design/architecture.md` in Slice 2:

- "Frontend": SDL2 for the window, the keyboard and the game controller input; `cpal` for
  audio. Give the build dependency `sdl2` 0.39.0 with `use-pkgconfig`.
- "CI targets": the macOS jobs install SDL2 with Homebrew. Linux jobs exclude `atari-mac`
  and need no SDL2.
- "Emulation thread and frame pacing (REQ-007)": the window update uses an SDL2 texture
  and present without vsync. The measured 1 s stop is a `minifb` observation from
  2026-11-20. The thread split stays.
- "Default key mapping": host keys are `HostKey` values from `src/host_key.rs`. The table
  does not change.
- "Key map file (REQ-098, REQ-099)": replace `minifb::Key` with `HostKey`. The names stay
  the same. The six excluded modifier names stay `LeftShift`, `RightShift`, `LeftCtrl`,
  `RightCtrl`, `LeftSuper` and `RightSuper`.
- "Speed statistics": `shown` adds 1 after each successful texture update and present.
- "Open issues" item 1: point to OI-059.
- "Test plan": add the new test names to the REQ-008 and REQ-009 rows.

## Interfaces

### Host keys

Add `src/host_key.rs` with these public items:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HostKey { /* the 106 keys of the current host key table */ }

pub const ALL: [HostKey; 106] = [/* ... */];

impl HostKey {
    pub fn name(self) -> &'static str;
    pub fn from_scancode(scancode: sdl2::keyboard::Scancode) -> Option<Self>;
}
```

`HostKey` has the variants of the current `HOST_KEYS` table in `src/keymap.rs`:
`Key0` to `Key9`, `A` to `Z`, `F1` to `F15`, the arrows, punctuation, editing keys,
lock keys, modifiers, keypad keys and `LeftAlt`/`RightAlt`/`LeftSuper`/`RightSuper`.
It has no `Unknown` and no `Count`.

`HostKey::name` gives the names in `docs/design/architecture.md`, "Key map file":
`Key0` to `Key9` give `"0"` to `"9"`; each other variant gives its variant name. These are
the names that draft REQ-098 expects. `HostKey::name` and `HostKey::from_scancode` use one
private static table with one row per key: `(HostKey, &'static str, Scancode)`. The loop
keeps the complexity of both functions low. Do not use a 106-arm `match`; it fails REQ-058.

SDL2 scancode differences from the variant names:

| `HostKey` | `Scancode` | Name |
| --- | --- | --- |
| `Key0` to `Key9` | `Num0` to `Num9` | `"0"` to `"9"` |
| `Enter` | `Return` | `"Enter"` |
| `Backquote` | `Grave` | `"Backquote"` |
| `Equal` | `Equals` | `"Equal"` |
| `NumPad0` to `NumPad9` | `Kp0` to `Kp9` | `"NumPad0"` to `"NumPad9"` |
| `NumPadDot`, `NumPadSlash`, `NumPadAsterisk`, `NumPadMinus`, `NumPadPlus`, `NumPadEnter` | `KpPeriod`, `KpDivide`, `KpMultiply`, `KpMinus`, `KpPlus`, `KpEnter` | variant names |
| `LeftShift`, `RightShift`, `LeftCtrl`, `RightCtrl` | `LShift`, `RShift`, `LCtrl`, `RCtrl` | variant names |
| `LeftAlt`, `RightAlt`, `LeftSuper`, `RightSuper` | `LAlt`, `RAlt`, `LGui`, `RGui` | variant names |
| `Menu` | `Application` | `"Menu"` |
| `NumLock` | `NumLockClear` | `"NumLock"` |
| `Pause` | `Pause` | `"Pause"` |

All other variants use the same scancode name. Each public item and each enum variant has a
doc comment (`missing_docs` and `missing_docs_in_private_items`).

`src/keymap.rs` changes only the host key type:

```rust
use crate::host_key::HostKey;

pub const fn map_key(key: HostKey, mods: Modifiers) -> Option<Action>;
pub fn from_keys(keys: &[HostKey], previous: &Self) -> Self;
```

`src/frontend.rs` changes only the host key type:

```rust
pub fn step(&mut self, keys: &[HostKey]) -> Result<Flow, FrontendError>;
```

No SDL2 type appears in `src/keymap.rs`, `src/frontend.rs` or `src/error.rs`.

### Window interface

`src/window.rs` keeps this public interface:

```rust
pub fn run(
    frontend: &mut Frontend,
    title: &str,
    options: &Options,
    audio: &AudioOutput,
) -> Result<Duration, FrontendError>;
```

`Shared` keeps its role. Its key field is `Mutex<Vec<HostKey>>`. The other fields stay:
`frame: Mutex<Option<Vec<u8>>>`, `stop: AtomicBool`, `shown: AtomicU64`.

`src/error.rs` changes one variant:

```rust
/// The window cannot be opened or updated.
Window(String),
```

`Display` stays `window: {error}`. `exit_code` stays 1. `source()` returns `None` for this
variant. The unit test `messages_name_the_file_and_exit_codes` uses
`FrontendError::Window("no".to_owned())`, expects `"window: no"`, and expects no source.

### SDL2 setup on the main thread

`window::run` owns all SDL2 objects. It stays on the main thread, as the macOS window
thread does now. The emulation thread uses no SDL2 function. `window::run` does this:

1. Call `sdl2::init()`. Map an error to `FrontendError::Window`.
2. Get `sdl.video()` and `sdl.event_pump()`. Get `sdl.game_controller()` for the game
   controller input (REQ-010, Slice 3).
3. Set the hint `SDL_RENDER_SCALE_QUALITY` to `nearest`.
4. Create the window with `WindowBuilder::new(&video, title, width as u32, height as u32)`
   and `.allow_highdpi()`. Do not call `.resizable()`. `(width, height)` is
   `window_size(scale)` (768 x 480 at scale 2, 1152 x 720 at scale 3).
5. Create the canvas with `CanvasBuilder::new(window).build()`. Do not call
   `.present_vsync()`. The frontend owns the frame rate (REQ-007).
6. Create a streaming texture of the same size with format `PixelFormatEnum::RGB24`.
   Create a `Vec<u8>` of `width * height * 3` bytes.
7. Clear the canvas to black and present it once before the emulation thread starts, as
   `minifb` showed the first frame before the loop.
8. Start the emulation thread with `thread::scope`, as now.

Do not initialize the SDL2 audio subsystem. `cpal` owns the audio stream.

### Events and presentation

The main loop polls with `event_pump.poll_iter()` before it shows a frame and before the
`IDLE` sleep (2 ms, unchanged):

| SDL2 event | Action |
| --- | --- |
| `Event::Quit` | Stop the loop and the emulation thread. Return success with the elapsed time. |
| `Event::Window { win_event: WindowEvent::Close, .. }` | Same as `Event::Quit`. |
| `Event::Window { win_event: WindowEvent::FocusLost, .. }` | Clear the `HostKey` set, so no key stays down. |
| `Event::KeyDown { scancode, repeat: false, .. }` | Add `HostKey::from_scancode(scancode)` to the set. Ignore an unknown scancode. |
| `Event::KeyDown { repeat: true, .. }` | Ignore the auto-repeat. |
| `Event::KeyUp { scancode, .. }` | Remove the host key from the set. |
| `Event::TextInput`, `Event::TextEditing` | Ignore. The key map uses keys only. |
| `Event::Controller*` | Slice 3 (REQ-010, "Game controller" in `docs/design/architecture.md`). |

The key set goes to `shared.keys` after the event batch. The emulation thread reads a copy
at the start of each step, as now.

After the event batch, if `shared.frame` has a frame:

1. Call `render(&frame, standard, filters, scale, &mut pixels)` with the existing `Vec<u32>`
   output. Do not change `render`.
2. Convert the `0x00RRGGBB` pixels to RGB24 bytes with a private
   `fn rgb24(pixels: &[u32], out: &mut Vec<u8>)` in `src/window.rs`.
3. Call `texture.update(None, &rgb, width * 3)`.
4. Call `canvas.copy(&texture, None, None)` and `canvas.present()`.
5. Add 1 to `shared.shown` only when steps 3 and 4 succeed.

If no new frame is ready, pump the events, sleep `IDLE` and continue. On a texture or
present error, keep the error value, stop the loop, set `shared.stop`, join the emulation
thread, and return the window error after the join. Keep the order of the current code: an
emulation error wins over a window error, and the emulation thread always joins.

### SDL2 types

Use `sdl2` 0.39.0. The relevant types are `sdl2::Sdl`, `sdl2::VideoSubsystem`,
`sdl2::EventPump`, `sdl2::event::Event`, `sdl2::event::WindowEvent`,
`sdl2::keyboard::Scancode`, `sdl2::video::WindowBuilder`, `sdl2::render::CanvasBuilder`,
`sdl2::render::TextureCreator`, `sdl2::render::Canvas`, `sdl2::pixels::PixelFormatEnum` and
`sdl2::hint`. The controller types (`sdl2::controller::GameControllerSubsystem`,
`GameController`, `Axis`, `Button`) are for Slice 3.

## Preserved behavior

- **Frame pacing (REQ-007).** `Pacer`, `Pacing`, `after_step`, `MAX_LATE`,
  `TURBO_PRESENT_INTERVAL`, `IDLE`, the audio ring correction and the separate emulation
  thread do not change. The canvas has no vsync. The wait and the frame catch-up work as
  before.
- **Scaling and display filters (REQ-008, REQ-019).** `window_size`, `render` and
  `convert_row` do not change. The texture has `window_size(scale)` pixels. The window
  logical content size is `window_size(scale)`. On a Retina display `allow_highdpi` gives a
  larger drawable area; the nearest-neighbor hint scales the texture to it. Each frame
  buffer pixel is a block of `scale` x `scale` logical pixels. The title is
  `window_title(media)`.
- **Keyboard and joystick keys (REQ-009, REQ-010, REQ-017, REQ-098, REQ-099).** The
  default mappings, the new-key rule, Command + Escape, F9, F10 and the key map names do
  not change. `HostKey` maps SDL2 scancodes, so the mapping is by physical key as with
  `minifb`. Auto-repeat does not create a new key edge. A focus loss releases all keys.
- **Audio (REQ-011).** `audio.rs` and `cpal` do not change. The audio stream opens before
  the machine exists, as now. SDL2 audio stays uninitialized. The `--audio-stats` output
  does not change.
- **Headless mode (REQ-013, REQ-083).** `--headless` calls no `window::run`. It opens no
  SDL2 subsystem, no window and no audio stream. Screenshots, frame times, statistics and
  golden images do not change.
- **Failure behavior.** A window failure returns `FrontendError::Window` with the SDL2
  message. The message is `window: <message>` and the exit status is 1. A close button or
  `Event::Quit` stops the emulation and exits with success, as a closed `minifb` window
  does now. A missing or unreadable SDL2 library fails the build with the message of the
  `sdl2-sys` build script; README and CI install SDL2.
- **Determinism (REQ-014).** The core and harness do not change and do not use SDL2. The
  headless tests compare the same bytes as before.

## Dependency, build, lint and license impact

| Item | Impact |
| --- | --- |
| Crate | Add `sdl2 = { version = "0.39.0", default-features = false, features = ["use-pkgconfig"] }` in `Cargo.toml`. Remove `minifb`. Update the dependency comments. |
| Transitive crates | `sdl2-sys` 0.39.0, `bitflags` 2.x (same version as the workspace), `libc`, `version-compare`, `cfg-if`, `pkg-config`. `minifb` and its Redox/WASM crates leave the lock. `sdl2` 0.38.1 and `bitflags` 1.3.2 leave the lock. |
| Licenses | `sdl2` is MIT. `sdl2-sys` is MIT AND Zlib. Homebrew `sdl2` is `sdl2-compat` 2.32.76 with the Zlib license. `deny.toml` already allows MIT and Zlib. Do not add a license. |
| `deny.toml` | Keep the target list and the allow list. Update the `[graph]` comment: it no longer names `minifb`. |
| `cargo-deny` | `cargo deny --all-features --locked check` must report no duplicate version, license, source or advisory problem. |
| `cargo-machete` | `sdl2` is a used direct dependency; `minifb` is removed. |
| System library | `use-pkgconfig` needs `pkg-config` and SDL2 development files. On macOS: `brew install sdl2 pkg-config`. Homebrew `sdl2` is an alias of `sdl2-compat`; it supplies `sdl2.pc`, the headers and `libSDL2-2.0.0.dylib`. The crate needs SDL 2.0.14 or later. |
| README | Add `brew install sdl2 pkg-config` to the one-time setup in "Development". Name SDL2 in the frontend description. |
| CI | Add `brew install sdl2 pkg-config` before the cargo commands in the macOS jobs `frontend` and `test` in `.github/workflows/ci.yml`. Linux jobs do not build `atari-mac`; they need no SDL2. |
| Lints | `sdl2` 0.39.0 has MSRV 1.80, below the workspace MSRV 1.100.0. Remove `#[expect(clippy::multiple_crate_versions, ...)]` from `src/lib.rs` and `src/main.rs`; with `minifb` gone, the duplicate `bitflags` is gone and the expect would be unfulfilled. Keep `unsafe_code = "forbid"`; our source writes no `unsafe`. |
| Alternative | `features = ["bundled", "static-link"]` builds SDL2 from source with `cmake`. It needs `cmake` and a longer build, and gives no behavior difference. Use the Homebrew library unless the lead chooses otherwise. |
| Build time | Adding a macOS `brew install` step costs about one bottle download in CI. The `sdl2` crate is small; `sdl2-sys` uses the system library. |
| Gate scripts | `Makefile` does not change. On macOS `make pre-commit` and `make check` need SDL2 installed. On Linux `PACKAGES` excludes `atari-mac` as before. |

`Cargo.lock` is updated in Slice 2. Verify that `cargo tree -i bitflags@1.3.2` finds no
package and `cargo tree -i sdl2@0.38.1` finds no package after the update.

## Implementation slices

Each slice has its own tests. Slice 1 and Slice 2 are one change for the final state: the
final frontend uses SDL2 only. Do not merge Slice 1 without Slice 2.

### Slice 1: SDL2 dependency and `HostKey` module

Files:

- `Cargo.toml`: add `sdl2` 0.39.0 with `use-pkgconfig`; keep `minifb` until Slice 2.
- `Cargo.lock`: add the `sdl2` and `sdl2-sys` entries.
- `src/host_key.rs`: new module with `HostKey`, `ALL`, `name`, `from_scancode` and the
  static table. Add unit tests `host_keys_have_unique_names` and
  `sdl_scancodes_map_to_host_keys`.
- `src/lib.rs`: add `pub mod host_key;` and its row in the module table.
- `README.md`: add `brew install sdl2 pkg-config` to the one-time setup.
- `.github/workflows/ci.yml`: add the `brew install sdl2 pkg-config` step to the macOS
  jobs `frontend` and `test`.

Checks: `cargo test --workspace --all-targets --all-features --locked`,
`cargo clippy --workspace --all-targets --all-features --locked`,
`cargo deny --all-features --locked check`, `cargo machete`.

### Slice 2: SDL2 window, keyboard and input

Files:

- `Cargo.toml`: remove `minifb` and its comment. Keep `sdl2`.
- `Cargo.lock`: regenerate; remove `minifb` and its crates, `sdl2` 0.38.1 and `bitflags`
  1.3.2.
- `deny.toml`: update the `[graph]` comment only.
- `src/window.rs`: rewrite to the interface in "Window interface" and "Events and
  presentation". Keep `run`'s signature. Add unit test `rgb24_encodes_red_green_blue`.
  The unit test `sdl_scancodes_map_to_host_keys` is in `src/host_key.rs`. The private
  `rgb24` helper keeps the loop code simple.
- `src/keymap.rs`: `minifb::Key` to `HostKey` in `map_key`, `InputState::from_keys` and the
  tests. Keep the test names and the test tables. Do not change `Action` or `Modifiers`.
- `src/frontend.rs`: `Frontend::step` takes `&[HostKey]`. Replace `Key::` with `HostKey::`
  in tests. Check that the file has at most 2128 lines (REQ-059).
- `src/error.rs`: `Window(String)` and the updated unit test.
- `src/lib.rs`: remove the `multiple_crate_versions` expect. Change the `window` module
  description from `minifb` to SDL2.
- `src/main.rs`: remove the `multiple_crate_versions` expect.
- `tests/frontend_log.rs`: import `atari_mac::host_key::HostKey` and replace `Key::`.
- `tests/cli.rs`, `tests/cli_errors.rs`: replace `use minifb as _;` with
  `use sdl2 as _;` (or remove it if `cargo machete` and the build stay green).
- `docs/design/architecture.md`: the changes in "Affected requirements and documents".
- `docs/design/sdl2-migration.md`: mark this plan as implemented in the change commit.

Checks: the commands in "Verification and gates". The tree must build with no `minifb`
entry in `Cargo.toml` and `Cargo.lock`, and `cargo tree -i minifb` must fail.

### Slice 3: Game controller input

The user decision for OI-059 (2026-12-24) is option 4: two game controllers map to joystick
1 and joystick 2, with hotplug. The requirement for this slice is REQ-010; no new
requirement is added. The design is in `docs/design/architecture.md`, "Game controller".
The plan is:

- `src/controller.rs` (new): a pure `ControllerState` with the five switches of one
  joystick (`up`, `down`, `left`, `right`, `fire`) and `apply(axis, value)` /
  `set_button(button, down)` methods. The mapping has a dead zone at half range (magnitude
  below 16384) for the left stick, the D-pad buttons for directions, and the bottom face
  button for fire. Unit tests name the mapping in the REQ-010 test plan row.
- `src/keymap.rs`: `InputState` gets `joystick2: JoystickState`.
  `InputState::from_input(keys: &[HostKey], controllers: &[ControllerState; 2], previous:
  &Self)` merges the host keys and the two controllers into joystick 1 and joystick 2.
  `from_keys` stays as a wrapper with empty controllers, so REQ-009, REQ-010 and REQ-017
  tests stay valid.
- `src/frontend.rs`: add `Frontend::step_with_input(keys, controllers)`. `step(keys)` calls
  it with empty controllers. `apply` calls `Machine::set_joystick(0, ...)` and
  `Machine::set_joystick(1, ...)`. `src/frontend.rs` must stay at or below 2128 lines; if
  the new wrapper does not fit, move the input helper to a new module first.
- `src/window.rs`: get `sdl.game_controller()`, open controllers in the lowest free slot
  of two slots, handle `ControllerDeviceAdded`, `ControllerDeviceRemoved`,
  `ControllerDeviceRemapped`, `ControllerButtonDown`, `ControllerButtonUp` and
  `ControllerAxisMotion`, and clear the slot state on removal. Keep the controller state
  in `Shared`.
- `src/lib.rs`: add `pub mod controller;` if the module is used by the frontend.
- `docs/spec/requirements/REQ-010.md`: amended with the user decision (done by the OI-059
  decision). Do not add a new requirement ID.
- `docs/design/architecture.md`: the "Game controller" subsection and test plan names
  (added by the controller decision).
- `docs/design/sdl2-migration.md`: record the decision and the chosen mapping.

### Slice 4: Demonstration, evidence and final gates

- Build the release binary with the SDL2 window: `cargo build --release --locked`.
- Run the demonstrations in "Verification and gates". The user confirms REQ-007, REQ-008
  and REQ-011. Write the evidence records only after the user confirms them.
- Run `make check` and `make mutants` on macOS. Run the Linux gate commands on a checkout
  without `atari-mac`.

## Verification and gates

### Test and gate commands

Run these on macOS with SDL2 installed and the ROMs present (`make roms`):

```sh
make pre-commit
make check
make spec-check
cargo run -p atari-harness --bin spec-index
cargo deny --all-features --locked check
cargo machete
cargo tree -i minifb
cargo tree -i sdl2@0.38.1
```

`make pre-commit` runs `fmt-check`, `spec-check`, `clippy` and `test`. `make check` adds
`toml-check`, `typos`, `coverage`, `doc-test`, `release`, `doc`, `deny`, `machete`, `msrv`,
`features` and `mutants`, and takes more than 10 minutes. Run `make mutants` after the code
change (REQ-060). Run `spec-index` after a change to a requirement or an open item.

The Linux gate commands stay as in `.github/workflows/ci.yml`: the jobs use
`--workspace --exclude atari-mac`, and the `deny` job runs without building code.

### New and changed tests

| Test | File | Requirement |
| --- | --- | --- |
| `host_keys_have_unique_names` | `src/host_key.rs` | REQ-009, REQ-098 (names) |
| `sdl_scancodes_map_to_host_keys` | `src/host_key.rs` | REQ-009 |
| `sdl_events_update_host_keys` | `src/window.rs` | REQ-009 |
| `rgb24_encodes_red_green_blue` | `src/window.rs` | REQ-008 |
| Existing `every_table_entry_maps`, `every_atari_key_has_a_host_key` | `src/keymap.rs` | REQ-009 |
| Existing `joystick_keys` | `src/keymap.rs` | REQ-010 |
| `controller_stick_and_buttons_map_switches` | `src/controller.rs` | REQ-010 |
| `controller_and_keys_map_two_joysticks` | `src/keymap.rs` | REQ-010 |
| `sdl_events_hotplug_controllers` | `src/window.rs` | REQ-010 |
| Existing `control_keys`, `pause_stops_frames` | `src/keymap.rs`, `src/frontend.rs` | REQ-017 |
| Existing `messages_name_the_file_and_exit_codes` | `src/error.rs` | updated for `Window(String)` |
| Existing `headless_writes_screenshot`, filters tests | `tests/cli.rs` | REQ-013, REQ-019 |
| Existing stats and log tests | `src/stats.rs`, `tests/cli.rs`, `tests/frontend_log.rs` | REQ-083, REQ-085 |

Add each new test name to the test plan row of its requirement in
`docs/design/architecture.md` (REQ-049). Each test has a `/// Verifies REQ-NNN` comment.

### Demonstrations to repeat after Slice 2

1. REQ-007 criterion 1: `target/release/atari-mac --frames 600` with the window and audio.
   The elapsed time must be within 1% of 10.01 s.
2. REQ-007 criterion 2: `target/release/atari-mac --headless --frames 6000`. The command
   must finish below 10.0 s.
3. REQ-008: `cargo run --release` shows a 768 x 480 window with 2 x 2 pixel blocks;
   `cargo run --release -- --scale 3` shows 1152 x 720; the title is `atari-mac` without
   media; typing `PRINT 2+2` and Return shows `4`.
4. REQ-011: `SOUND 0,121,10,8` with `--audio-stats` gives `0 underruns` and a steady tone.

The evidence records `docs/verification/REQ-007.md`, `docs/verification/REQ-008.md` and
`docs/verification/REQ-011.md` change only after the user confirms these results.

## Open issues

1. **Game controller input (OI-059).** Decided by the user on 2026-12-24: two controllers
   map to joystick 1 and joystick 2, with hotplug. The requirement is REQ-010 and no new
   requirement ID range is opened. Slice 3 implements the mapping in this plan and in
   `docs/design/architecture.md`, "Game controller".
2. **SDL2 linkage.** The plan uses the system SDL2 with `use-pkgconfig` and Homebrew
   `brew install sdl2 pkg-config`. The alternative is `features = ["bundled",
   "static-link"]`, which needs `cmake` and has no runtime system dependency. The behavior
   is the same. The lead may select the bundled alternative.
3. **Key remap work.** REQ-098 and REQ-099 are draft and are not implemented in this
   checkout. `HostKey` keeps the key names that the draft documents, so the key map work
   keeps its format. If the module split `src/keymap/` from the draft lands after this
   change, import `HostKey` from `crate::host_key`.
4. **User review.** REQ-007, REQ-008 and REQ-011 use demonstration evidence that the user
   confirmed for `minifb`. The migration changes the window implementation, so the owner
   arranges a new demonstration and records only what the user confirms.
