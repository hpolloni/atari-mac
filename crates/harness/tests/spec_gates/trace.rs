//! The tests of the traceability gate (REQ-027, REQ-049). A submodule of
//! `spec_gates.rs`.

use super::*;

/// Verifies REQ-027 and REQ-049: the trace from the code to the test plans passes on the
/// repository.
#[test]
fn trace_gate_passes_on_repository() {
    repository_passes(trace, &[27, 49]);
}

/// Verifies REQ-027 and REQ-049: bad `Verifies` comments, a test that its test plan does
/// not name, and an implemented requirement without a test that runs each fail.
#[test]
fn trace_gate_rejects_bad_files() {
    fixture_passes();
    let code = "crates/demo/tests/demo.rs";
    let design = "docs/design/demo.md";
    rejects(
        trace,
        27,
        "`helper`: a `Verifies` comment is not on a #[test]",
        |f| {
            f.write(
                "crates/demo/src/lib.rs",
                &format!("//! Lib.\n\n/// Verifies {}.\nfn helper() {{}}\n", req(1)),
            );
        },
    );
    let missing = format!("names {}, which does not exist", req(999));
    rejects(trace, 27, &missing, |f| {
        f.replace(
            code,
            &format!("Verifies {}.", req(1)),
            &format!("Verifies {}.", req(999)),
        );
    });
    rejects(trace, 27, "which is withdrawn", |f| {
        f.replace(&Fixture::req_file(3), "status: draft", "status: withdrawn");
    });
    let not_named = format!("`first_test` verifies {}, but the test plan", req(1));
    rejects(trace, 49, &not_named, |f| {
        f.replace(design, "`first_test`", "`first_test_renamed`");
    });
    rejects(trace, 27, "no test that runs names", |f| {
        f.replace(
            code,
            "#[test]\nfn first_test",
            "#[test]\n#[ignore = \"x\"]\nfn first_test",
        );
    });
}

/// Verifies REQ-049 criterion 2: the check identifies a test by its file and its function
/// name. A test plan entry without a `.rs` file matches no code test, so the test reports
/// that the test plan does not name it.
#[test]
fn trace_gate_needs_a_file_for_each_test() {
    fixture_passes();
    let design = "docs/design/demo.md";
    let not_named = format!("`first_test` verifies {}, but the test plan", req(1));
    let fixture = Fixture::new();
    fixture.replace(design, "`demo.rs` `first_test`", "`first_test`");
    let violations = fixture.run(trace);
    assert_reports(&violations, 49, &not_named);
    assert_eq!(
        violations.len(),
        1,
        "only the code-to-plan direction: {violations:?}"
    );
}

/// Verifies REQ-027 criterion 1: a `test` requirement that is not implemented needs no
/// test. An implemented requirement needs a test that runs.
#[test]
fn trace_gate_requires_a_running_test_for_an_implemented_requirement() {
    fixture_passes();
    let code = "crates/demo/tests/demo.rs";
    let (one, three) = (req(1), req(3));
    // REQ-003 is draft: it needs no test, even none that names it.
    let fixture = Fixture::new();
    fixture.replace(code, &format!("/// Verifies {three}."), "/// A test.");
    let found = fixture.run(trace);
    assert!(
        found.is_empty(),
        "a draft requirement needs no test: {found:?}"
    );
    // An implemented requirement with only an ignored test fails.
    rejects(trace, 27, "no test that runs names", |f| {
        f.replace(
            code,
            "#[test]\nfn first_test",
            "#[test]\n#[ignore]\nfn first_test",
        );
    });
    // An implemented requirement whose test has no `Verifies` comment fails.
    let orphan = format!("no test that runs names {one}");
    rejects(trace, 27, &orphan, |f| {
        f.replace(code, &format!("/// Verifies {one}."), "/// A test.");
    });
}

/// Verifies REQ-027: an ignored test has no required reason. An ignored test passes when
/// its requirement is not implemented, and an implemented requirement passes when another
/// test that runs names it.
#[test]
fn trace_gate_accepts_any_ignore_reason() {
    fixture_passes();
    let code = "crates/demo/tests/demo.rs";
    let design = "docs/design/demo.md";
    let three = req(3);
    // REQ-003 is draft: an ignored test with any reason passes.
    let fixture = Fixture::new();
    fixture.replace(
        code,
        "#[ignore = \"planned: #20\"]",
        "#[ignore = \"later\"]",
    );
    let found = fixture.run(trace);
    assert!(found.is_empty(), "any ignore reason passes: {found:?}");
    // An implemented requirement passes when another test that runs names it.
    let fixture = Fixture::new();
    fixture.replace(
        code,
        "#[ignore = \"planned: #20\"]",
        "#[ignore = \"later\"]",
    );
    fixture.replace(
        &Fixture::req_file(3),
        "status: draft",
        "status: implemented",
    );
    fixture.replace(
        design,
        "`demo.rs` `third_test`",
        "`demo.rs` `third_test`, `demo.rs` `fourth_test`",
    );
    fixture.replace(
        code,
        &format!("/// Verifies {three}."),
        &format!("/// Verifies {three}.\n#[test]\nfn fourth_test() {{}}\n\n/// Verifies {three}."),
    );
    let found = fixture.run(trace);
    assert!(found.is_empty(), "a running test covers {three}: {found:?}");
}

/// Verifies REQ-049: a test plan can name a test that is not in the code yet, and the
/// trace gate passes.
#[test]
fn trace_gate_allows_tests_not_written_yet() {
    fixture_passes();
    let design = "docs/design/demo.md";
    let code = "crates/demo/tests/demo.rs";
    let fixture = Fixture::new();
    fixture.replace(design, "`demo.rs` `third_test`", "`demo.rs` `future_test`");
    fixture.write(
        code,
        &format!("/// Verifies {}.\n#[test]\nfn first_test() {{}}\n", req(1)),
    );
    let found = fixture.run(trace);
    assert!(
        found.is_empty(),
        "a test plan may name a test that is not in the code: {found:?}"
    );
}

/// Verifies REQ-049 criterion 1: a code test that its test plan does not name fails, for
/// each requirement.
#[test]
fn trace_gate_checks_test_plans_of_all_requirements() {
    fixture_passes();
    let design = "docs/design/demo.md";
    let (one, three) = (req(1), req(3));
    let fixture = Fixture::new();
    fixture.replace(design, "`first_test`", "`other_test`");
    fixture.replace(design, "`demo.rs` `third_test`", "`demo.rs` `another_test`");
    let violations = fixture.run(trace);
    assert_reports(
        &violations,
        49,
        &format!("`first_test` verifies {one}, but the test plan"),
    );
    assert_reports(
        &violations,
        49,
        &format!("`third_test` verifies {three}, but the test plan"),
    );
    assert_eq!(
        violations.len(),
        2,
        "one per unplanned test: {violations:?}"
    );
}

/// A fixture whose test `first_test` (REQ-001, a `done` package) is in the file `code`
/// and whose test plan names it in the file `plan`.
fn moved_test(code: &str, plan: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.replace(
        "crates/demo/tests/demo.rs",
        &format!(
            "/// Verifies {}.\n#[test]\nfn first_test() {{}}\n\n",
            req(1)
        ),
        "",
    );
    fixture.write(
        code,
        &format!("/// Verifies {}.\n#[test]\nfn first_test() {{}}\n", req(1)),
    );
    fixture.replace(
        "docs/design/demo.md",
        "`demo.rs` `first_test`",
        &format!("`{plan}` `first_test`"),
    );
    fixture
}

/// Asserts that the only violation of the `trace` gate is that `first_test` is not in its
/// test plan: the gate checks the code-to-plan direction only.
#[track_caller]
fn first_test_not_matched(fixture: &Fixture) {
    let violations = fixture.run(trace);
    assert_reports(
        &violations,
        49,
        &format!("`first_test` verifies {}, but the test plan", req(1)),
    );
    assert_eq!(
        violations.len(),
        1,
        "the plan-to-code direction is not checked: {violations:?}"
    );
}

/// Verifies REQ-049: a file name without a directory in a test plan names a module, so a
/// test in `x/tests/y.rs` matches the plan file `x.rs`.
#[test]
fn trace_gate_matches_submodule_files() {
    for code in [
        "crates/demo/src/x/tests/y.rs",
        "crates/demo/src/x.rs",
        "crates/demo/tests/x/y.rs",
    ] {
        let fixture = moved_test(code, "x.rs");
        let violations = fixture.run(trace);
        assert!(
            violations.is_empty(),
            "{code} with x.rs: {:?}",
            violations
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        );
    }
}

/// Verifies REQ-049: a test in `x/tests/y.rs` does not match the plan file `z.rs`, and a
/// crate directory is not a module directory. The test reports that the test plan does not
/// name it.
#[test]
fn trace_gate_rejects_other_modules() {
    first_test_not_matched(&moved_test("crates/demo/src/x/tests/y.rs", "z.rs"));
    first_test_not_matched(&moved_test("crates/x/src/lib.rs", "x.rs"));
    first_test_not_matched(&moved_test("crates/demo/src/zx/y.rs", "x.rs"));
}

/// Verifies REQ-049: a plan file with a directory matches that file only, so a test in
/// `other/x.rs` does not match the plan file `crates/a/x.rs`.
#[test]
fn trace_gate_matches_paths_exactly() {
    let plan = "crates/a/x.rs";
    first_test_not_matched(&moved_test("crates/demo/src/other/x.rs", plan));
    first_test_not_matched(&moved_test("crates/a/x/tests/y.rs", plan));
    let fixture = moved_test("crates/a/x.rs", plan);
    assert!(fixture.run(trace).is_empty(), "{plan} matches itself");
}
