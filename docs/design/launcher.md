# Launcher design

## Scope

This document tells how the frontend satisfies the requirements of the launcher:

| Requirement | Topic |
| --- | --- |
| REQ-700 | Launcher window: the settings of one run and `Start` |
| REQ-701 | The launcher gives `atari-mac` the command-line options of the settings |
| REQ-702 | The message of the command line before the run; disabled controls |
| REQ-703 | Media slots: file dialog, drag and drop, removal |
| REQ-704 | Machine, display, key map, shortcut and ROM settings |

The command line (`src/cli.rs`) keeps every option for the user: REQ-096 and REQ-097, also
the debug and automation options, and `atari-mac` without the launcher behaves as it does
now. The launcher is a second binary, `atari-launcher`, in the root crate. It gives
`atari-mac` the options of REQ-701.

The window toolkit is open (OI-060). This design follows option 1 of OI-060, the
recommendation: `egui` with `eframe`. The settings model, the rule table and the start of
the child process do not depend on the toolkit. With option 2 or 3, only "The window" and
"The window toolkit" change.

## Interfaces

### Binary

`Cargo.toml` gets a second binary and a default:

```toml
[package]
default-run = "atari-mac"

[[bin]]
name = "atari-launcher"
path = "src/bin/atari-launcher.rs"
```

`src/bin/atari-launcher.rs` calls `atari_mac::launcher::run()`, and writes an error of the
window to standard error. `cargo run --release` still runs `atari-mac`.

### Launch model (`src/launcher.rs`)

`src/launcher.rs` holds the settings and the rules. It has no window, no process and no
file dialog, so unit tests reach all of it. The window is `src/launcher/ui.rs` (below).

```rust
/// The user settings of one run (REQ-700 to REQ-704). These are the user fields of
/// `Options`; the debug options are not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchConfig {
    pub os: PathBuf,
    pub basic: PathBuf,
    pub cart: Option<PathBuf>,
    pub disk: Option<PathBuf>,
    pub cas: Option<PathBuf>,
    pub auto_return: bool,
    pub fast_tape: bool,
    pub xex: Option<PathBuf>,
    pub fast_disk: bool,
    pub no_basic: bool,
    pub scale: usize,
    pub standard: VideoStandard,
    pub filters: DisplayFilters,
    pub bas: Option<PathBuf>,
    pub keymap: Option<PathBuf>,
    pub no_run: bool,
}

impl Default for LaunchConfig { /* the user fields of Options::default() */ }

impl LaunchConfig {
    /// The `Options` of the run. The debug fields have their defaults: `headless` false,
    /// `frames` None, `screenshot` None, `audio_stats` false, `stats` false, `log` None and
    /// `trace` None.
    pub fn options(&self) -> Options;
    /// The command-line arguments of REQ-701, without the program name.
    pub fn args(&self) -> Vec<OsString>;
    /// `atari-mac` and the arguments, separated by single spaces (REQ-701 criterion 5).
    pub fn command_line(&self) -> String;
}

/// A control of the launcher window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Os, Basic, Cart, Disk, Cas, AutoReturn, FastTape, Xex, FastDisk, NoBasic, Scale,
    Standard, Artifacting, PalBlending, Bas, Keymap, Run,
}

/// One broken rule of the command line: its message (REQ-097, REQ-019 criterion 5) and the
/// controls that the rule names. A rule without a launcher control has no fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conflict {
    pub message: &'static str,
    pub fields: &'static [Field],
}

/// All broken rules of `config`, in the order of REQ-097 criterion 8.
#[must_use]
pub fn conflicts(config: &LaunchConfig) -> Vec<Conflict>;

/// The message of the disabled control `field`, or `None` when the control is enabled
/// (REQ-702 criteria 6 and 7).
#[must_use]
pub fn disable_reason(config: &LaunchConfig, field: Field) -> Option<&'static str>;

/// Turns off the settings whose control is disabled or whose slot is empty (REQ-702
/// criterion 9).
pub fn adjust(config: &mut LaunchConfig);
```

### Rule table (`src/cli.rs`)

The combination rules become one public function in `src/cli.rs`:

```rust
/// The rules of REQ-097 criterion 8 and REQ-019 criterion 5 on `options`.
#[must_use]
pub fn conflicts(options: &Options) -> Vec<Conflict>;
```

`cli::check_combinations` and `cli::check_filters` become this one function. `Conflict` and
`Field` are in `src/launcher.rs`; `src/cli.rs` imports them. `cli::parse` takes the message
of the first item for `FrontendError::Usage`, so the messages and their order of REQ-096
and REQ-097 do not change. The rule texts are the string literals that `src/cli.rs` has
today; the `Field` lists are the only new part. A rule that names no control of the
launcher, for example `--headless needs --frames`, has an empty field list.

`launcher::conflicts(config)` calls `cli::conflicts(&config.options())`.

### Starting a run

`launcher::run()` opens the window. When `launcher::conflicts` is empty and no run is
active, `start` does this:

1. `adjust(&mut config)`.
2. `let path = emulator_path()?;` — the directory of `std::env::current_exe()` and the file
   name `atari-mac`.
3. `Command::new(path).args(config.args()).spawn()` — standard input, standard output and
   standard error are inherited.
4. The run state is `Running(Child)`. `Start` is disabled and the status line says
   `Starting atari-mac…`.
5. The window loop calls `Child::try_wait()` each frame. When the child exits, the state is
   `Idle` and `Start` is enabled. For a non-zero exit code, the status line says
   `atari-mac exited with status <n>`.
6. When `spawn` fails, the state stays `Idle` and the status line says
   `cannot start atari-mac: <error>`.

The launcher does not wait in the window thread. The emulator is a different process: its
`minifb` window and its `cpal` stream share neither the main thread nor the event loop with
the launcher. While the emulator runs, the launcher does not change the run.

The emulator checks the files at start and writes its error to the inherited standard error
(REQ-012 criterion 2, REQ-080 criteria 4 and 5, REQ-081 criterion 2, REQ-098 criterion 6).
The launcher does not read a media file or the key map file.

## State

The launcher keeps this state in memory. Nothing is saved between two starts (OI-061):

| State | Initial value |
| --- | --- |
| `config: LaunchConfig` | `LaunchConfig::default()` (REQ-700 criterion 1) |
| `run: Idle \| Running(Child)` | `Idle` |
| status line | empty; a conflict message, `Starting atari-mac…` or an exit message replaces it |
| `Advanced` section | closed (REQ-704 criterion 4) |
| last directory of a file dialog | none; the dialog starts in the directory of the file of the slot or setting |

## Behavior

### Controls and options

| Control | Field | Setting | Option when not default | Default |
| --- | --- | --- | --- | --- |
| `OS ROM` (`Advanced`) | `Os` | `os` | `--os <file>` | `roms/altirraos-xl.rom` |
| `BASIC ROM` (`Advanced`) | `Basic` | `basic` | `--basic <file>` | `roms/altirra-basic.rom` |
| `Cartridge` (`CART`) | `Cart` | `cart` | `--cart <file>` | empty |
| `Disk D1:` (`D1:`) | `Disk` | `disk` | `--disk <file>` | empty |
| `Tape` (`TAPE`) | `Cas` | `cas` | `--cas <file>` | empty |
| `Press RETURN after the prompt tone` | `AutoReturn` | `auto_return` | `--auto-return` | off |
| `Executable` (`XEX`) | `Xex` | `xex` | `--xex <file>` | empty |
| `BASIC program` (`BASIC`) | `Bas` | `bas` | `--bas <file>` | empty |
| `Key map` (`Advanced`) | `Keymap` | `keymap` | `--keymap <file>` | none |
| `RUN after typing` | `Run` | `!no_run` | `--no-run` when off | on |
| `Start with BASIC off` | `NoBasic` | `no_basic` | `--no-basic` | off |
| `Fast tape` (`Advanced`) | `FastTape` | `fast_tape` | `--no-fast-tape` when off | on |
| `Fast disk` (`Advanced`) | `FastDisk` | `fast_disk` | `--no-fast-disk` when off | on |
| `Video standard` | `Standard` | `standard` | `--pal` | `NTSC` |
| `Window scale` | `Scale` | `scale` | `--scale <n>` | 2 |
| `Artifacting` | `Artifacting` | `filters.artifacting` | `--artifacting` | off |
| `PAL chroma blending` | `PalBlending` | `filters.pal_blending` | `--pal-blending` | off |

### Arguments

`LaunchConfig::args` gives the options in this order, each option and its value as two
arguments (the form of REQ-096):

1. `--os <file>`, `--basic <file>`
2. `--cart <file>`, `--disk <file>`, `--cas <file>`, `--auto-return`
3. `--xex <file>`, `--bas <file>`, `--no-run`
4. `--no-basic`, `--no-fast-tape`, `--no-fast-disk`
5. `--pal`, `--scale <n>`, `--artifacting`, `--pal-blending`
6. `--keymap <file>`

An option is omitted when its setting has the default value. Examples: the default settings
give `atari-mac`; the cartridge `game.car` with `PAL` and scale 3 gives
`atari-mac --cart game.car --pal --scale 3`; the key map `keys.map` with the default
settings gives `atari-mac --keymap keys.map`.

### The window

- The header shows `ATARI 65XE LAUNCHER` and the video standard with its frame rate:
  `NTSC · 59.92 Hz` or `PAL · 49.86 Hz`.
- The left column is `Media`, with the five slots in the order of the table: tag, type
  name, file name or `Empty — drop a file`, and the button `Choose…` (empty) or `×` (file).
- The right column has `Machine` (`Video standard`, `Window scale`, `Start with BASIC off`),
  `Display` (`Artifacting`, `PAL chroma blending`) and `Advanced` (the two shortcuts, the
  two ROM rows and the key map row).
- The footer has the status line and the button `Start`.
- Below the footer, the window shows the command line of REQ-701 criterion 5 in monospace
  text that the user can select, for example `atari-mac --cart game.car`.

The colors are dark: a dark brown background, cream text, and an amber accent for `Start`
and the slot tags. A thin stripe of four colors (red, orange, yellow, green) runs along the
top edge.

### Media slots

- A slot holds no file or one file. `Choose…` opens a file dialog with the extension filter
  of the slot: `.car`, `.bin` and `.rom` for `Cartridge`; `.atr` for `Disk D1:`; `.cas` for
  `Tape`; `.xex` for `Executable`; `.bas` for `BASIC program`. A chosen file replaces the
  file of the slot.
- A file dropped on a slot sets the file of that slot. The slot is highlighted while a file
  is over it. A drop that is not on a slot does nothing. With option 1 of OI-060,
  `eframe::egui::Context::input` gives the dropped files (`raw.dropped_files`) and the
  pointer position.
- `×` sets the slot empty.
- With a file in `Tape`, the slot shows the checkbox `Press RETURN after the prompt tone`.
  With a file in `BASIC program`, the slot shows the checkbox `RUN after typing`. Without
  the file, the sub-row is not shown (REQ-703 criteria 4 and 5).
- The slot shows the file name only (the last path component); the tooltip shows the full
  path.

### Key map

- `Advanced` has the row `Key map`. Without a file, the row shows `None`. With a file, the
  row shows the file name only; the tooltip shows the full path.
- `Choose…` opens a file dialog without an extension filter. A chosen file replaces the key
  map file of the run. `×` sets the key map file empty.
- The launcher does not read the key map file. When `keymap` is set, `args()` includes
  `--keymap <file>`. `atari-mac` reads the file at start (REQ-098 criterion 6). An invalid
  file writes its error to the inherited standard error and exits with status 2; the status
  line of the launcher then shows `atari-mac exited with status 2`.

### Validation

`adjust(&mut config)` runs after each change of a setting, before the draw and before a
start:

| Condition | Setting that becomes off |
| --- | --- |
| `standard` is `PAL` | `filters.artifacting` |
| `standard` is `NTSC` | `filters.pal_blending` |
| `bas` is set | `no_basic` |
| `cas` is not set | `auto_return` |
| `bas` is not set | `no_run` (so `RUN after typing` is on) |

`disable_reason(config, field)` gives the reason of a control that the state disables:

| Field | Condition | Message |
| --- | --- | --- |
| `Artifacting` | `PAL` | `--artifacting needs an NTSC machine, but the machine is PAL` |
| `PalBlending` | `NTSC` | `--pal-blending needs a PAL machine, but the machine is NTSC` |
| `NoBasic` | `bas` is set | `--no-basic and --bas cannot be used together: --bas types the program into BASIC` |
| other fields | — | `None` |

The window disables the control and shows the message below the control in place of its
hint. On a change of `Video standard`, `adjust` turns the checkbox of the other filter off
(REQ-704 criterion 5).

`conflicts(config)` gives the broken rules of `cli::conflicts(&config.options())`, in the
order of REQ-097 criterion 8. Because of `adjust`, the rules for the filters, `--no-basic`,
`--auto-return`, `--no-run` and the debug options are not broken through the window. These
rules remain:

| Fields | Message (REQ-097) |
| --- | --- |
| `Xex`, `Disk` | `--xex and --disk cannot be used together: both use drive D1:` |
| `Xex`, `Bas` | `--xex and --bas cannot be used together: an executable starts with BASIC disabled` |
| `Cas`, `Bas` | `--cas and --bas cannot be used together: both make key presses at the start` |
| `Cas`, `Xex` | `--cas and --xex cannot be used together: both make key presses at the start` |

For each conflict, the window marks the controls in `Conflict::fields` (a red border and a
red tag on a slot), shows the message of the first conflict in the footer, and disables
`Start`. The box of the command line shows the arguments of the invalid state too, because
`args()` does not check the rules.

`Start` is enabled when `conflicts(config)` is empty and `run` is `Idle`.

### The window toolkit (OI-060)

With option 1 of OI-060, `src/launcher/ui.rs` draws `LaunchConfig` in an `eframe::App` and
calls `adjust`, `disable_reason`, `conflicts` and `start`; it keeps no rule of its own.
`eframe::run_native` runs the event loop on the main thread of `atari-launcher`. The file
dialog is `rfd::FileDialog::new().add_filter(..).pick_file()`; the panel is modal, as in
other macOS applications. The new crates `eframe`, `egui` and `rfd` need the review of
`cargo-deny`, and `src/lib.rs` gets a `#[expect(clippy::multiple_crate_versions, reason =
"...")]` if the lock file gets two versions of a crate. The `minifb` window of `atari-mac`
is not in this process.

## Test plan

| Requirement | Test |
| --- | --- |
| REQ-700 | Demonstration: the steps in the acceptance criteria; evidence `docs/verification/REQ-700.md` |
| REQ-701 | `src/launcher.rs` `defaults_give_no_arguments` (criterion 3: `args()` is empty, `options()` equals `Options::default()`, and `command_line()` is `atari-mac`), `each_setting_gives_its_option` (criteria 1 and 2: one table row per setting, also `Key map`), `arguments_round_trip_to_options` (criterion 4: a config with all media paths, a key map file and every setting non-default whose arguments `cli::parse` accepts gives `Options` equal to `config.options()`), `command_line_follows_settings` (criterion 5) |
| REQ-702 | `src/launcher.rs` `each_combination_rule_names_its_fields` (criteria 1 to 4: `Executable` with `Disk D1:`, `Executable` with `BASIC program`, `Tape` with `BASIC program`, `Tape` with `Executable`), `conflicts_follow_the_command_line_order` (criterion 5: the first conflict of a state that breaks two rules), `messages_equal_the_command_line` (criterion 5: for each conflict, `FrontendError::Usage(conflict.message.to_owned())` and the error of `cli::parse` on `args()` give the same text), `disabled_controls_have_their_reason` (criteria 6 and 7), `adjust_clears_disabled_settings` (criterion 9: each row of the `adjust` table, and `cli::parse(args())` accepts the result), `valid_config_has_no_conflict` (criterion 8) |
| REQ-703 | Demonstration: the steps in the acceptance criteria; evidence `docs/verification/REQ-703.md` |
| REQ-704 | Demonstration: the steps in the acceptance criteria; evidence `docs/verification/REQ-704.md` |

## Open issues

1. OI-060 is open: the window toolkit. This design follows option 1 (`egui`). With option 2,
   `LaunchConfig` and `conflicts` stay in the library, and the Swift binary calls
   `atari-mac` with the arguments of REQ-701. The rule texts must then come from one place,
   for example a hidden option of `atari-mac` that prints the message of a setting state.
2. OI-061 is open: saving the settings and the recent files between starts. With option 2,
   `LaunchConfig` gets a file, loaded at start and written at exit.
3. The launcher finds `atari-mac` in its own directory (`current_exe`). A macOS application
   bundle with `atari-launcher` and `atari-mac` inside it, an icon and a Finder launch is
   not part of this design. In an application bundle, the standard error of `atari-mac`
   goes nowhere; a later change can read the standard error of the child and show it in the
   launcher.
4. The default ROM paths `roms/altirraos-xl.rom` and `roms/altirra-basic.rom` are relative
   to the current directory, as on the command line. A launcher that starts outside the
   repository directory needs other ROM paths or files next to the binary. This design
   keeps the paths of the command line.
