//! The tests of the traceability gate (REQ-027, REQ-049). A submodule of
//! `spec_gates.rs`.

use super::*;

/// Verifies REQ-027 and REQ-049: the trace from the test plans to the code and back passes
/// on the repository.
#[test]
fn trace_gate_passes_on_repository() {
    repository_passes(trace, &[27, 49]);
}

/// Verifies REQ-027 and REQ-049: bad `Verifies` comments, a test that its test plan does
/// not name, and the rules for implemented requirements each fail.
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
    rejects(
        trace,
        49,
        "the test plan names `second_test` in demo.rs, which is not",
        |f| {
            f.replace(
                design,
                "`demo.rs` `first_test`",
                "`demo.rs` `first_test`, `second_test`",
            );
        },
    );
    rejects(
        trace,
        49,
        "the test `second_test` in demo.rs has no `Verifies` comment",
        |f| {
            f.replace(
                design,
                "`demo.rs` `first_test`",
                "`demo.rs` `first_test`, `second_test`",
            );
            f.replace(
                code,
                "\n\n/// Verifies",
                "\n\n#[test]\nfn second_test() {}\n\n/// Verifies",
            );
        },
    );
}

/// Verifies REQ-049 criterion 4: a test plan entry without a `.rs` file fails, also when
/// a function of that name exists in some file.
#[test]
fn trace_gate_needs_a_file_for_each_test() {
    fixture_passes();
    let design = "docs/design/demo.md";
    rejects(
        trace,
        49,
        "the test plan names `first_test` without a `.rs` file",
        |f| {
            f.replace(design, "`demo.rs` `first_test`", "`first_test`");
        },
    );
    rejects(
        trace,
        49,
        &format!("`first_test` verifies {}, but the test plan", req(1)),
        |f| {
            f.replace(design, "`demo.rs` `first_test`", "`first_test`");
        },
    );
}

/// Verifies REQ-027: a `test` requirement without a test, ignored or not, fails.
#[test]
fn trace_gate_requires_a_test_for_each_test_requirement() {
    fixture_passes();
    let three = req(3);
    rejects(
        trace,
        27,
        &format!("{three}: no test names {three}, ignored or not"),
        |f| {
            f.replace(
                "crates/demo/tests/demo.rs",
                &format!("/// Verifies {three}."),
                "/// A test.",
            );
        },
    );
    let fixture = Fixture::new();
    fixture.replace(
        &Fixture::req_file(3),
        "verification: test",
        "verification: inspection",
    );
    fixture.replace(
        "crates/demo/tests/demo.rs",
        &format!("/// Verifies {three}."),
        "/// A test.",
    );
    assert!(
        !fixture
            .run(trace)
            .iter()
            .any(|v| v.message.contains("ignored or not")),
        "only a `test` requirement needs a test"
    );
}

/// Verifies REQ-027: an ignored test needs the reason `planned: #N`, and its
/// requirements must not be implemented.
#[test]
fn trace_gate_rejects_bad_ignore_reasons() {
    fixture_passes();
    let code = "crates/demo/tests/demo.rs";
    let three = req(3);
    let reason = "#[ignore = \"planned: #20\"]";
    for (bad, needle) in [
        ("#[ignore = \"later\"]", "the ignore reason is `later`, not"),
        ("#[ignore = \"planned: #020\"]", "is `planned: #020`, not"),
        ("#[ignore = \"planned:  #20\"]", "is `planned:  #20`, not"),
        ("#[ignore = \"planned: #20 \"]", "is `planned: #20 `, not"),
        ("#[ignore = \"planned: #\"]", "is `planned: #`, not"),
        ("#[ignore]", "ignored without the reason `planned: #N`"),
    ] {
        rejects(trace, 27, needle, |f| f.replace(code, reason, bad));
    }
    rejects(
        trace,
        27,
        &format!("`third_test` is ignored, but the requirement {three} is implemented"),
        |f| {
            f.replace(
                &Fixture::req_file(3),
                "status: draft",
                "status: implemented",
            );
        },
    );
}

/// Verifies REQ-049: the test plan rules apply to each requirement.
#[test]
fn trace_gate_checks_test_plans_of_all_requirements() {
    fixture_passes();
    let design = "docs/design/demo.md";
    let three = req(3);
    rejects(
        trace,
        49,
        &format!("{three}: the test plan names `fourth_test` in demo.rs, which is not"),
        |f| {
            f.replace(
                design,
                "`demo.rs` `third_test`",
                "`demo.rs` `third_test`, `fourth_test`",
            );
        },
    );
    rejects(
        trace,
        49,
        &format!("{three}: the test `fourth_test` in demo.rs has no `Verifies` comment"),
        |f| {
            f.replace(
                design,
                "`demo.rs` `third_test`",
                "`demo.rs` `third_test`, `fourth_test`",
            );
            f.replace(
                "crates/demo/tests/demo.rs",
                "\n\n/// Verifies",
                "\n\n#[test]\nfn fourth_test() {}\n\n/// Verifies",
            );
        },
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

/// Asserts that the `trace` gate reports `first_test` in both directions: the test plan
/// names a test that is not found, and the test is not in its test plan.
#[track_caller]
fn first_test_not_matched(fixture: &Fixture, plan: &str) {
    let violations = fixture.run(trace);
    assert_reports(
        &violations,
        49,
        &format!("the test plan names `first_test` in {plan}, which is not"),
    );
    assert_reports(
        &violations,
        49,
        &format!("`first_test` verifies {}, but the test plan", req(1)),
    );
}

/// Verifies REQ-049: a file name without a directory in a test plan names a module, so a
/// test in `x/tests/y.rs` matches the plan file `x.rs` in both directions.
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
/// crate directory is not a module directory.
#[test]
fn trace_gate_rejects_other_modules() {
    first_test_not_matched(&moved_test("crates/demo/src/x/tests/y.rs", "z.rs"), "z.rs");
    first_test_not_matched(&moved_test("crates/x/src/lib.rs", "x.rs"), "x.rs");
    first_test_not_matched(&moved_test("crates/demo/src/zx/y.rs", "x.rs"), "x.rs");
}

/// Verifies REQ-049: a plan file with a directory matches that file only, so a test in
/// `other/x.rs` does not match the plan file `crates/a/x.rs`.
#[test]
fn trace_gate_matches_paths_exactly() {
    let plan = "crates/a/x.rs";
    first_test_not_matched(&moved_test("crates/demo/src/other/x.rs", plan), plan);
    first_test_not_matched(&moved_test("crates/a/x/tests/y.rs", plan), plan);
    let fixture = moved_test("crates/a/x.rs", plan);
    assert!(fixture.run(trace).is_empty(), "{plan} matches itself");
}
