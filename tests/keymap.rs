//! End-to-end tests for the `--keymap` option (REQ-098, REQ-099).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The free OS ROM (fetched by `scripts/fetch-roms.sh`).
const OS_ROM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/roms/altirraos-xl.rom");
/// The free BASIC ROM.
const BASIC_ROM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/roms/altirra-basic.rom");

/// A new, empty directory for one test.
fn temp_dir(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    if dir.exists() {
        fs::remove_dir_all(&dir).expect("remove the old test directory");
    }
    fs::create_dir_all(&dir).expect("create the test directory");
    dir
}

/// Runs the binary with the free ROMs and `args`.
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atari-mac"))
        .args(["--os", OS_ROM, "--basic", BASIC_ROM])
        .args(args)
        .output()
        .expect("failed to run the atari-mac binary")
}

/// Standard error of a run.
fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Writes a key map file in `dir` and gives its path.
fn map_file(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, text).expect("write the key map");
    path
}

/// Verifies REQ-098: `--keymap <file>` loads a valid file and the run succeeds.
#[test]
fn keymap_option_loads_file() {
    let dir = temp_dir("keymap_option_loads_file");
    let map = map_file(&dir, "keys.map", "F2 = A\nW = JOYSTICK UP\n");
    let path = map.to_str().expect("UTF-8 path");
    let output = run(&["--headless", "--frames", "1", "--keymap", path]);
    assert!(
        output.status.success(),
        "exit status {}: {}",
        output.status,
        stderr(&output)
    );
    let output = run(&["--headless", "--frames", "1"]);
    assert!(
        output.status.success(),
        "without --keymap: {}",
        stderr(&output)
    );
}

/// Verifies REQ-098: bad key map files stop startup before the machine, with file and line.
#[test]
fn keymap_bad_file_stops_startup() {
    let dir = temp_dir("keymap_bad_file_stops_startup");
    let cases = [
        ("syntax.map", "F2 A\n", 1, "expected <host-key> = <target>"),
        (
            "duplicate.map",
            "F2 = A\nF2 = B\n",
            2,
            "duplicate host key F2",
        ),
        ("fixed.map", "F2 = START\n", 1, "START is not remappable"),
        ("host.map", "NoKey = A\n", 1, "unknown host key NoKey"),
        (
            "modifier.map",
            "LeftShift = A\n",
            1,
            "LeftShift is not a host key",
        ),
    ];
    for (name, text, line, message) in cases {
        let map = map_file(&dir, name, text);
        let path = map.to_str().expect("UTF-8 path");
        let output = run(&[
            "--keymap",
            path,
            "--os",
            "/nonexistent/os.rom",
            "--headless",
            "--frames",
            "1",
        ]);
        let text = stderr(&output);
        assert_eq!(output.status.code(), Some(2), "{name}: {text}");
        assert!(
            text.contains(path),
            "{name}: the message names the file: {text}"
        );
        assert!(
            text.contains(&format!("line {line}:")),
            "{name}: the message names line {line}: {text}"
        );
        assert!(text.contains(message), "{name}: {text}");
        assert!(
            !text.contains("/nonexistent/os.rom"),
            "{name}: the map error comes before the machine: {text}"
        );
    }
    let non_utf8 = dir.join("non-utf8.map");
    fs::write(&non_utf8, [0xFF_u8]).expect("write the non-UTF-8 file");
    let path = non_utf8.to_str().expect("UTF-8 path");
    let output = run(&[
        "--keymap",
        path,
        "--os",
        "/nonexistent/os.rom",
        "--headless",
        "--frames",
        "1",
    ]);
    let text = stderr(&output);
    assert_eq!(output.status.code(), Some(2), "non-UTF-8: {text}");
    assert!(text.contains(path), "non-UTF-8 names the file: {text}");
    assert!(text.contains("not UTF-8"), "non-UTF-8 message: {text}");
    let missing = dir.join("missing.map");
    let path = missing.to_str().expect("UTF-8 path");
    let output = run(&[
        "--keymap",
        path,
        "--os",
        "/nonexistent/os.rom",
        "--headless",
        "--frames",
        "1",
    ]);
    let text = stderr(&output);
    assert_eq!(output.status.code(), Some(2), "missing file: {text}");
    assert!(text.contains(path), "missing file names the file: {text}");
    assert!(
        !text.contains("/nonexistent/os.rom"),
        "missing file error comes before the machine: {text}"
    );
}

/// Verifies REQ-098: `--help` and the README options table list `--keymap <file>`.
#[test]
fn keymap_help_lists_option() {
    let output = run(&["--help"]);
    assert!(output.status.success(), "--help exit status");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("--keymap <file>"),
        "--help lists --keymap <file>"
    );
    let readme = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md"))
        .expect("read README.md");
    assert!(
        readme.contains("`--keymap <file>`"),
        "README lists --keymap <file>"
    );
}

/// Verifies REQ-098: a second `--keymap` option replaces the first.
#[test]
fn keymap_repeated_option_uses_last() {
    let dir = temp_dir("keymap_repeated_option_uses_last");
    let good = map_file(&dir, "good.map", "F2 = A\n");
    let bad = map_file(&dir, "bad.map", "NoKey = A\n");
    let good = good.to_str().expect("UTF-8 path");
    let bad = bad.to_str().expect("UTF-8 path");
    let args = [
        "--headless",
        "--frames",
        "1",
        "--keymap",
        bad,
        "--keymap",
        good,
    ];
    let output = run(&args);
    assert!(
        output.status.success(),
        "last file is valid: {}",
        stderr(&output)
    );
    let args = [
        "--headless",
        "--frames",
        "1",
        "--keymap",
        good,
        "--keymap",
        bad,
    ];
    let output = run(&args);
    let text = stderr(&output);
    assert_eq!(output.status.code(), Some(2), "last file is bad: {text}");
    assert!(text.contains(bad), "the last file is the error: {text}");
    assert!(text.contains("line 1:"), "{text}");
}

/// Verifies REQ-099: with no host key down, `--keymap` does not change the frames.
#[test]
fn keymap_does_not_change_unpressed_run() {
    let dir = temp_dir("keymap_does_not_change_unpressed_run");
    let map = map_file(&dir, "keys.map", "F2 = A\nEscape = JOYSTICK FIRE\n");
    let path = map.to_str().expect("UTF-8 path");
    let plain = dir.join("plain.png");
    let mapped = dir.join("mapped.png");
    let plain_arg = plain.to_str().expect("UTF-8 path");
    let mapped_arg = mapped.to_str().expect("UTF-8 path");
    let output = run(&["--headless", "--frames", "5", "--screenshot", plain_arg]);
    assert!(output.status.success(), "plain run: {}", stderr(&output));
    let output = run(&[
        "--headless",
        "--frames",
        "5",
        "--screenshot",
        mapped_arg,
        "--keymap",
        path,
    ]);
    assert!(output.status.success(), "mapped run: {}", stderr(&output));
    assert_eq!(
        fs::read(&plain).expect("plain PNG"),
        fs::read(&mapped).expect("mapped PNG"),
        "the frames are equal"
    );
}
