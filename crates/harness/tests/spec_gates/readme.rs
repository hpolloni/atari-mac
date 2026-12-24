//! The tests of the `readme` gate (REQ-056). A submodule of `spec_gates.rs`, so that the
//! file stays below its line limit.

use super::*;

/// Asserts that `violations` has no violation of `rule` whose message contains `needle`.
#[track_caller]
fn assert_not_reported(violations: &[Violation], rule: u16, needle: &str) {
    let found: Vec<String> = violations
        .iter()
        .filter(|v| v.rule == rule && v.message.contains(needle))
        .map(ToString::to_string)
        .collect();
    assert!(
        found.is_empty(),
        "unexpected violations:\n{}",
        found.join("\n")
    );
}

/// The text of the README of the fixture.
fn readme_of(fixture: &Fixture) -> String {
    fs::read_to_string(fixture.root.join(README)).unwrap()
}

/// Verifies REQ-056: the links and the IDs of the `README.md` of the repository pass the
/// `references` gate.
#[test]
fn readme_links_and_ids_are_checked_on_repository() {
    let root = repo_root();
    let spec = spec::load(&root).unwrap();
    let found: Vec<String> = spec::references(&spec, &root)
        .iter()
        .filter(|v| v.file == Path::new(README))
        .map(ToString::to_string)
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
    assert!(
        spec.documents.iter().any(|d| d.path == Path::new(README)),
        "the gates read README.md"
    );
}

/// Verifies REQ-056: the `references` gate checks the links and the IDs of `README.md`.
#[test]
fn readme_links_and_ids_are_checked() {
    let fixture = Fixture::new();
    fixture.replace(
        README,
        "Text above.\n",
        &format!(
            "Text above.\n\n[x](docs/missing.md), [y](docs/spec/) and {}.\n",
            req(999)
        ),
    );
    let found = fixture.run(spec::references);
    assert_reports(&found, 47, "the link `docs/missing.md` points to no file");
    assert_reports(&found, 47, &format!("`{}` names no file", req(999)));
    assert_not_reported(&found, 47, "docs/spec/");
    assert!(
        found
            .iter()
            .all(|v| v.file == Path::new(README) && v.line == Some(5)),
        "the file and the line: {found:?}"
    );
    let item = format!("OI-{:03}", 7);
    rejects(
        spec::references,
        47,
        &format!("`{item}` names no file"),
        |f| {
            f.replace(
                README,
                "Text above.\n",
                &format!("Text above.\n\nSee {item}.\n"),
            );
        },
    );
}

/// Verifies REQ-056: the `make` targets and the command-line options of the `README.md` of the
/// repository exist.
#[test]
fn readme_gate_passes_on_repository() {
    repository_passes(spec::readme, &[56]);
}

/// Verifies REQ-056: each `make <target>` in a code span or a code block of `README.md` is
/// a target in `Makefile`.
#[test]
fn readme_make_targets_exist() {
    fixture_passes();
    let needle = "`nothing` is not a target in Makefile";
    rejects(spec::readme, 56, needle, |f| {
        f.replace(README, "`make check`", "`make nothing`");
    });
    rejects(spec::readme, 56, needle, |f| {
        f.replace(README, "make test ", "make -k nothing ");
    });
    rejects(spec::readme, 56, "`FLAGS` is not a target", |f| {
        f.replace(README, "`make check`", "`make FLAGS`");
    });
    let fixture = Fixture::new();
    fixture.replace(README, "`make check`", "`make nothing`");
    assert_reports(&fixture.all(), 56, needle);
    let found: Vec<Violation> = fixture.run(spec::readme);
    assert_eq!(found.len(), 1, "{found:?}");
    let line = readme_of(&fixture)
        .lines()
        .position(|l| l.contains("`make nothing`"))
        .map(|index| index + 1);
    assert_eq!(found.first().and_then(|v| v.line), line, "the line");
    let fixture = Fixture::new();
    fixture.replace(README, "Text above.", "Text above: make nothing, `make`.");
    assert!(fixture.run(spec::readme).is_empty(), "prose is not checked");
    rejects(spec::readme, 56, "`check` is not a target", |f| {
        fs::remove_file(f.root.join("Makefile")).unwrap();
    });
}

/// Verifies REQ-056: each command-line option of `README.md` is in the help text of
/// `src/cli.rs`, except options of other programs in a code span that starts with `cargo`.
#[test]
fn readme_options_exist() {
    fixture_passes();
    let needle = "`--ntsc` is not an option in the help text of src/cli.rs";
    rejects(spec::readme, 56, needle, |f| {
        f.replace(README, "`demo --pal`", "`demo --ntsc`");
    });
    rejects(spec::readme, 56, needle, |f| {
        f.replace(README, "Text above.", "Text above, with --ntsc.");
    });
    rejects(spec::readme, 56, needle, |f| {
        f.replace(README, "-- --pal\n", "-- --pal --ntsc\n");
    });
    rejects(spec::readme, 56, needle, |f| {
        f.replace(
            README,
            "Text above.",
            "Use `cargo run --release -- --ntsc`.",
        );
    });
    rejects(spec::readme, 56, "`--pal-blending` is not an option", |f| {
        f.replace(README, "`demo --pal`", "`demo --pal-blending`");
    });
    let fixture = Fixture::new();
    fixture.replace(
        README,
        "Text above.",
        "Use `cargo test --all-targets -- --include-ignored`, `cargo run -p x --bin y -- --z` \
         and `demo -h --help`. A table | --- | and <!-- a comment -->.",
    );
    let found = fixture.run(spec::readme);
    assert!(found.is_empty(), "{found:?}");
    rejects(spec::readme, 56, "src/cli.rs has no help text", |f| {
        f.replace("src/cli.rs", "const USAGE", "const HELP");
    });
}
