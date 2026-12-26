# atari-mac

An emulator of the Atari 65XE home computer, written in Rust, for macOS.

## Status

The emulator boots AltirraOS and Altirra BASIC to the `Ready` prompt in a window, and you can
type BASIC programs. The plans and progress are in the
[GitHub issues](https://github.com/hpolloni/atari-mac/issues?q=is%3Aissue%20label%3Aplan).
The [requirement index](docs/spec/requirements/INDEX.md) gives the implementation status of
each requirement.

Use `--disk <file>` to boot an ATR image from D1:. Add `--no-fast-disk` to use the serial bus for SIOV requests.
Disk writes stay in memory. The frontend does not save changes to the input file on exit.

## Scope

The target is an Atari 65XE with 64 KB of RAM, a 6502C CPU, ANTIC, GTIA, POKEY and a 6520 PIA,
in its NTSC and PAL versions. The emulator is exact to the CPU cycle.

These items are not goals:

- A Linux or Windows frontend. The core and the test harness build and run on Linux, but the
  frontend is for macOS only.
- Hardware outside the 65XE: extended memory (130XE), 65C02, 65C816, PBI devices and memory
  upgrades.
- The light pen, and the fifth player (`PRIOR` bit 4) of GTIA.

The full list of non-goals is in [docs/spec/README.md](docs/spec/README.md).

## Running

```sh
make roms                 # downloads the ROMs (one time)
cargo run --release       # opens the window: NTSC, BASIC enabled
cargo run --release -- --pal --scale 3
cargo run --release -- --bas examples/pong.bas
cargo run --release -- --bas examples/sounds.bas   # each SOUND distortion and pitch
cargo run --release -- --bas examples/audctl.bas   # the POKEY AUDCTL modes
```

| Option | Meaning |
| --- | --- |
| `--os <file>`, `--basic <file>` | Use other OS or BASIC ROM files (default: the files in `roms/`) |
| `--cart <file>` | Insert a cartridge: a raw image of 8 KB or 16 KB, or a CAR file (type 1, 2, 41 or 42) |
| `--xex <file>` | Start an executable (XEX): it boots from drive D1: with BASIC disabled (not with `--disk` or `--bas`) |
| `--disk <file>` | Insert an ATR disk image in drive D1: (the OS boots it at power-on) |
| `--no-fast-disk` | Read the disk at the real speed, with no SIOV shortcut (REQ-623) |
| `--cas <file>` | Boot a CAS tape image (holds START at power-on; press RETURN after the tone) |
| `--no-fast-tape` | Read the tape records at the real speed, with no tape shortcut (REQ-644) |
| `--auto-return` | With `--cas`: press RETURN after the prompt tone, so the tape boots with no key press (also headless) |
| `--no-basic` | Hold OPTION at power-on, so the OS boots with BASIC off (RAM at `$A000-$BFFF`); also with `--cas` and `--disk` |
| `--keymap <file>` | Map host keys to Atari keyboard and joystick 1 actions for this run; other keys keep the default map |
| `--pal` | PAL machine (default: NTSC) |
| `--scale <n>` | Window scale, 1 to 8 (default: 2) |
| `--artifacting` | NTSC artifacting filter: false colors for hi-res pixel patterns |
| `--pal-blending` | PAL chroma blending filter (needs `--pal`) |
| `--bas <file>` | Type the BASIC program in a text file at the `Ready` prompt, then `RUN` it |
| `--no-run` | With `--bas`: type the program, but do not `RUN` it |
| `--headless`, `--frames <n>`, `--screenshot <file>` | Run without a window for `n` frames, and save the last frame as a PNG file |
| `--stats` | Each second, write the speed statistics to standard error (frame rate, speed, emulation time, turbo, tape motor, audio underruns) |
| `--log <categories>` | Write log records to standard error. Categories, separated by commas: `tape`, `sio`, `reset`, `media`, `frontend`, `all`; add `:debug` for more detail (for example `sio:debug`) |
| `--trace <file>` | Write one line for each CPU instruction and each interrupt sequence to the file (`-` is standard output): frame, scan line, horizontal position, cycle, address, bytes, disassembly and registers |
| `--trace-from <frame>` | With `--trace`: the first frame of the trace (default 0) |
| `--trace-frames <n>` | With `--trace`: the number of frames of the trace (default 1) |

Keys: F1 inverse, F2 START, F3 SELECT, F4 OPTION, F5 RESET, F6 HELP, F7 BREAK, F9 pause,
F10 cold reset, the arrow keys and the left Option key for joystick 1, Command+Escape quit.
`cargo run --release -- --help` shows the full list.

`--keymap <file>` replaces selected host keys. Each line is `<host-key> = <target>`, and a
`#` starts a comment. For example, `F2 = A` and `W = JOYSTICK UP`; `NONE` removes a key.
The file format and the names are in `docs/design/architecture.md`, "Key map file".
See `examples/keymap.txt` for a complete example.

## ROMs

The emulator uses free replacement ROMs: AltirraOS 3.11 and Altirra BASIC 1.59, by Avery Lee.
Their license permits distribution, but the repository does not contain them. Run `make roms`
to download them (see [roms/README.md](roms/README.md)). The emulator also accepts the original
Atari OS and BASIC ROMs, which you must supply yourself.

The repository contains no commercial software.

## Documentation

| Directory | Contents |
| --- | --- |
| [docs/spec/](docs/spec/README.md) | The requirements (`REQ-NNN`), one file each, with the rules and the ID ranges |
| [docs/spec/requirements/INDEX.md](docs/spec/requirements/INDEX.md) | The index of all requirements, generated by `cargo run -p atari-harness --bin spec-index` |
| [docs/spec/open-items/](docs/spec/open-items/README.md) | Open questions (`OI-NNN`) that need a decision |
| [docs/design/](docs/design/README.md) | How the emulator satisfies the requirements: one document for each area |
| [GitHub issues](https://github.com/hpolloni/atari-mac/issues?q=is%3Aissue%20label%3Aplan) | Plans, work packages and progress |
| [docs/verification/](docs/verification/) | Evidence records for requirements that are verified by inspection or demonstration |

The hardware specification is the Altirra Hardware Reference Manual by Avery Lee, in git at
`reference/altirra-hardware-reference.pdf`. Each hardware requirement cites a section of it.
The other references are in the registry [docs/spec/references/](docs/spec/references/HRM.md)
(see [docs/spec/README.md](docs/spec/README.md)). The Atari 8-Bit FAQ is also in git.
`make reference` downloads the other references to `reference/pinned/`.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/atari-core/` | The emulator core: CPU, ANTIC, GTIA, POKEY, PIA, memory map and media. Its only dependency is `log`. |
| `crates/harness/` | The test harness (`atari-harness`), the specification gates and the golden frame images |
| `src/`, `tests/` | The `atari-mac` frontend binary and its tests |
| `docs/` | Specification, design and plan |
| `docs/spec/references/` | The registry of the references and their section indices |
| `reference/` | The references that are in git: the HRM and the Atari 8-Bit FAQ, with their licenses in [reference/README.md](reference/README.md) |
| `scripts/fetch-roms.sh` | Downloads the ROMs, the test data and the pinned references, and verifies each file |
| `scripts/single-step-6502.sha1` | Checksums of the SingleStepTests 6502 suite |
| `.github/workflows/ci.yml` | The CI workflow |

These directories are downloaded and git ignores them: `roms/*.rom`, `test-data/` and
`reference/pinned/`. Git also ignores `reference/text/`, the place for text that you extract
from a PDF reference on your computer.

## Development

The toolchain is pinned in `rust-toolchain.toml`. `rustup` installs it automatically.

The frontend uses SDL2 for the window, the keyboard and the game controller input, and
`cpal` for sound.

One-time setup:

```sh
brew install sdl2 pkg-config  # SDL2 development files for the frontend
make tools      # installs cargo-deny, cargo-hack, cargo-llvm-cov, cargo-machete, cargo-mutants,
                # cargo-nextest, taplo, typos
make hooks      # enables the pre-commit hook in .githooks/
make roms       # downloads the ROMs and the small test data
make test-data  # also downloads the SingleStepTests 6502 suite (about 1.1 GB)
make reference  # optional: downloads the pinned references to reference/pinned/
```

Run every gate locally (the same gates as CI):

```sh
make check
```

### Gates

| Gate | Tool | Command |
| --- | --- | --- |
| Rust formatting | rustfmt | `cargo fmt --all --check` |
| TOML formatting and lint | taplo | `make toml-check` (`taplo fmt` in check mode, and `taplo lint`) |
| Spelling | typos | `typos` |
| Specification gates and traceability (`docs/design/spec-gates.md`) | `atari_harness::spec` | `make spec-check` |
| Lints (rustc and clippy `all`, `pedantic`, `nursery`, `cargo`, selected `restriction`) | clippy | `cargo clippy --all-targets --all-features` |
| Unit, integration and doc tests | cargo test | `cargo test --all-targets`, `cargo test --doc` |
| Docs build without warnings | rustdoc | `cargo doc --no-deps --document-private-items` |
| Advisories, licenses, duplicate dependencies, sources | cargo-deny | `cargo deny check` |
| Unused dependencies | cargo-machete | `cargo machete` |
| MSRV (`rust-version` in `Cargo.toml`) | cargo-hack | `cargo hack check --rust-version` |
| Every feature combination | cargo-hack | `cargo hack check --feature-powerset` |
| Line coverage of at least 80% | cargo-llvm-cov | `cargo llvm-cov nextest --fail-under-lines 80` (without `media_fuzz`) |
| Each mutant of the changed lines makes a test fail (REQ-060; not in `make pre-commit`) | cargo-mutants | `make mutants` |
| Workflow lint and security (CI only) | actionlint, zizmor, shellcheck | — |

All warnings are errors (`RUSTFLAGS=-D warnings`). `unsafe` code is forbidden. To silence a
lint, use `#[expect(lint, reason = "...")]`. `#[allow]` is rejected.

### CI

CI runs on every push to `main` and on every pull request. The tests run on Linux and macOS.
The job `CI success` collects all results: use it as the required status check. A weekly run
finds new security advisories.

## How the work is done

Start with [AGENTS.md](AGENTS.md). If your coding agent does not load this file automatically,
ask it to read the file before it starts. One agent can complete packages in dependency order.
Parallel agents use separate Git worktrees. The lead merges the changes and checks them again.
In a new worktree,
`make worktree-setup` fast-forwards the branch to `main`, copies the ROMs and links `test-data/`
from the main checkout.

Each change follows this order:

1. A requirement in `docs/spec/` states the behavior, with exact acceptance criteria.
2. A design document in `docs/design/` states the interface and names the tests.
3. The code and the tests are written. Each test names the requirement that it verifies.

## License

The code and the documents of this project are licensed under either of
[the MIT license](LICENSE-MIT) or [the Apache License, Version 2.0](LICENSE-APACHE), at your
option. The files in `reference/` are not covered: each one keeps its own license, given in
[reference/README.md](reference/README.md).

Unless you state otherwise, any contribution that you submit for inclusion in this project, as
defined in the Apache-2.0 license, is dual licensed as above, with no other terms or conditions.
