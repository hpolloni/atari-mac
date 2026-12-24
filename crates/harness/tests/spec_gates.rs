//! Specification gates (`docs/design/spec-gates.md`, REQ-043 to REQ-056).
//!
//! Each gate runs on the real repository, where only the violations of
//! `docs/spec/gate-baseline.txt` are permitted, and on a small synthetic repository in a
//! temporary directory. The synthetic repository passes all gates; each test then breaks one
//! file and checks that the gate reports the rule.

/// The tests, the fixture and the helpers. The module has `cfg(test)`, so that the
/// helpers can use `unwrap` as the tests do.
#[cfg(test)]
mod spec_gates {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};
    use std::{env, fs, process};

    use atari_harness::data::repo_root;
    use atari_harness::spec::{
        self, Baseline, MATRIX, OPEN_ITEM_INDEX, README, REQUIREMENT_INDEX, RULES, Spec, SpecError,
        Storage, Violation,
    };

    /// A gate as a function of the specification and the repository root.
    type Gate = fn(&Spec, &Path) -> Vec<Violation>;

    /// A number for each fixture, so that parallel tests use different directories.
    static FIXTURES: AtomicUsize = AtomicUsize::new(0);

    /// `REQ-NNN` for a number. The tests build IDs with this function, so that the source of
    /// this file names no requirement that does not exist (REQ-047).
    fn req(id: u16) -> String {
        format!("REQ-{id:03}")
    }

    /// Runs `gate` on the real repository. Fails for each violation that the baseline does not
    /// list, and for each baseline line of `rules` that matches no violation.
    fn repository_passes(gate: Gate, rules: &[u16]) {
        let root = repo_root();
        let spec = spec::load(&root).unwrap();
        let baseline = Baseline::read(&root).unwrap();
        let new: Vec<String> = baseline
            .filter(&gate(&spec, &root))
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(new.is_empty(), "new violations:\n{}", new.join("\n"));
        let stale = baseline.stale(&spec::check(&spec, &root), rules);
        assert!(
            stale.is_empty(),
            "baseline lines that match no violation:\n{}",
            stale.join("\n")
        );
    }

    /// The text of a requirement file of the fixture.
    fn requirement(
        id: u16,
        status: &str,
        verification: &str,
        source: &str,
        depends_on: &str,
    ) -> String {
        let id = req(id);
        format!(
            "---\nid: {id}\ntitle: Title of {id}\nstatus: {status}\npriority: must\narea: product\n\
             source: {source}\nverification: {verification}\ndepends_on: [{depends_on}]\n---\n\
             # {id}: Title of {id}\n\n## Requirement\n\nThe emulator shall do one thing.\n\n\
             ## Rationale\n\nA reason.\n\n## Acceptance criteria\n\n1. A test checks the value \
             `$FF`.\n\n## Notes\n\nA note.\n"
        )
    }

    /// The SHA-256 of `abc` (FIPS 180-4, appendix B.1): the content of the committed reference
    /// file of the fixture.
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// A commit hash for the URL of the pinned reference of the fixture.
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    /// The text of a registry entry of the fixture (REQ-046).
    fn registry_entry(id: &str, storage: &str, url: &str, file: &str) -> String {
        format!(
            "---\nid: {id}\ntitle: Title of {id}\nedition: First edition\nauthor: An author\n\
             license: none found\nstorage: {storage}\nurl: {url}\nsha256: {ABC_SHA256}\n\
             file: {file}\n---\n# {id}: Title of {id}\n\n## License\n\nThe reference has no \
             license text.\n"
        )
    }

    /// A synthetic repository in a temporary directory. It is removed when dropped.
    struct Fixture {
        /// The root directory.
        root: PathBuf,
    }

    impl Fixture {
        /// A repository that passes all gates: three requirements (two implemented), one
        /// open item, one evidence record, one design document, one test file, a README, a
        /// Makefile and the help text in `src/cli.rs`.
        fn new() -> Self {
            let number = FIXTURES.fetch_add(1, Ordering::Relaxed);
            let name = format!("atari-spec-gates-{}-{number}", process::id());
            let root = env::temp_dir().join(name);
            let _removed = fs::remove_dir_all(&root);
            let fixture = Self { root };
            fixture.write_files();
            let _counts = spec::generate(&fixture.root).unwrap();
            fixture
        }

        /// Writes the files of the good repository.
        fn write_files(&self) {
            let (one, two, three) = (req(1), req(2), req(3));
            self.write(
                "docs/spec/README.md",
                &format!(
                    "# Specification\n\n## ID ranges\n\n| Range | Area | `area` value | Source |\n\
                     | --- | --- | --- | --- |\n| {one} to {three} | Product | `product` | Here |\n"
                ),
            );
            self.write(
                "docs/spec/vague-words.txt",
                "# Comment\ncorrect\nas expected\n",
            );
            self.write_registry();
            self.write(
                &format!("docs/spec/requirements/{one}.md"),
                &requirement(
                    1,
                    "implemented",
                    "test",
                    "HRM 3.3 Cycle timing (Clock speed)",
                    "",
                ),
            );
            self.write(
                &format!("docs/spec/requirements/{two}.md"),
                &requirement(2, "implemented", "inspection", "Project decision", &one),
            );
            self.write(
                &format!("docs/spec/requirements/{three}.md"),
                &requirement(
                    3,
                    "draft",
                    "test",
                    "HRM 1.1 Introduction; HRM 3.3 Cycle timing; DEMO",
                    "",
                ),
            );
            self.write(
                "docs/spec/open-items/OI-001.md",
                &format!(
                    "---\nid: OI-001\ntitle: A question\nstatus: open\narea: [product]\n\
                     affects: [{one}, docs/design/demo.md]\nraised: \"2026-11-19, review\"\n---\n\
                     # OI-001: A question\n\n## Question\n\nWhat?\n\n## Decision\n\nNot decided.\n"
                ),
            );
            self.write(
                &format!("docs/verification/{two}.md"),
                &format!(
                    "---\nrequirement: {two}\ndate: 2026-12-01\ncommit: 0123abc\n\
                     method: inspection\nresult: pass\nby: lead\n---\n# Evidence\n\n\
                     ### Criterion 1\n\nSteps and result.\n"
                ),
            );
            self.write(
                "docs/design/demo.md",
                &format!(
                    "# Demo design\n\nIt uses [the README](../spec/README.md).\n\n## Test plan\n\n\
                     | Requirement | Test |\n| --- | --- |\n| {one} | `demo.rs` `first_test` |\n\
                     | {two} | `docs/verification/{two}.md` |\n| {three} | `demo.rs` `third_test` |\n\n\
                     ## Open issues\n\nNone.\n"
                ),
            );
            self.write(
                "crates/demo/tests/demo.rs",
                &format!(
                    "/// Verifies {one}.\n#[test]\nfn first_test() {{}}\n\n/// Verifies {three}.\n\
                     #[test]\n#[ignore = \"planned: #20\"]\nfn third_test() {{}}\n"
                ),
            );
            self.write(
                README,
                "# Demo\n\nText above.\n\nRun `make check` and `demo --pal`. \
                 See [the specification](docs/spec/README.md).\n\n\
                 ```sh\nmake test   # make no-target is a comment\n\
                 cargo run --release -- --pal\n```\n",
            );
            self.write(
                "Makefile",
                "FLAGS := -D\n\ncheck: test\n\ttrue\n\ntest:\n\ttrue\n",
            );
            self.write(
                "src/cli.rs",
                "//! The command line.\n\n/// The help text.\npub const USAGE: &str = \"\\\n\
                 Usage: demo [options]\n  --pal       PAL machine\n  -h, --help  Show this text\";\n",
            );
        }

        /// Writes the registry of the good repository (REQ-046): the committed reference `HRM`
        /// with two sections, and the pinned reference `DEMO` without sections.
        fn write_registry(&self) {
            self.write(
                "docs/spec/references/HRM.md",
                &registry_entry(
                    "HRM",
                    "commit",
                    "https://example.com/hrm.pdf",
                    "reference/hrm.pdf",
                ),
            );
            self.write(
                "docs/spec/references/HRM.sections.txt",
                "# Header\n1.1\tIntroduction\n3.3\tCycle timing\n",
            );
            self.write("reference/hrm.pdf", "abc");
            self.write(
                "docs/spec/references/DEMO.md",
                &registry_entry(
                    "DEMO",
                    "pin",
                    &format!("https://github.com/demo/demo/raw/{COMMIT}/demo.bin"),
                    "reference/pinned/demo.bin",
                ),
            );
            self.write(
                "docs/spec/references/DEMO.sections.txt",
                "# A reference without sections.\n",
            );
        }

        /// Writes a file below the root.
        fn write(&self, rel: &str, text: &str) {
            let path = self.root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        /// Replaces `from` with `to` in a file. `from` must be in the file.
        fn replace(&self, rel: &str, from: &str, to: &str) {
            let text = fs::read_to_string(self.root.join(rel)).unwrap();
            assert!(text.contains(from), "{rel} does not contain {from:?}");
            self.write(rel, &text.replacen(from, to, 1));
        }

        /// The path of a requirement file.
        fn req_file(id: u16) -> String {
            format!("docs/spec/requirements/{}.md", req(id))
        }

        /// Loads the fixture.
        fn spec(&self) -> Spec {
            spec::load(&self.root).unwrap()
        }

        /// The violations of `gate` on the fixture.
        fn run(&self, gate: Gate) -> Vec<Violation> {
            gate(&self.spec(), &self.root)
        }

        /// The violations of all gates on the fixture.
        fn all(&self) -> Vec<Violation> {
            spec::check(&self.spec(), &self.root)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _removed = fs::remove_dir_all(&self.root);
        }
    }

    /// Asserts that `violations` has one of `rule` whose message contains `needle`.
    #[track_caller]
    fn assert_reports(violations: &[Violation], rule: u16, needle: &str) {
        assert!(
            violations
                .iter()
                .any(|v| v.rule == rule && v.message.contains(needle)),
            "no REQ-{rule:03} violation with {needle:?} in:\n{}",
            violations
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    /// Breaks a fresh fixture with `edit`, and asserts that `gate` reports `rule` with `needle`.
    #[track_caller]
    fn rejects(gate: Gate, rule: u16, needle: &str, edit: impl FnOnce(&Fixture)) {
        let fixture = Fixture::new();
        edit(&fixture);
        assert_reports(&fixture.run(gate), rule, needle);
    }

    /// The `schema` gate.
    fn schema(spec: &Spec, _root: &Path) -> Vec<Violation> {
        spec::schema(spec)
    }

    /// The `structure` gate.
    fn structure(spec: &Spec, _root: &Path) -> Vec<Violation> {
        spec::structure(spec)
    }

    /// The `vague_words` gate.
    fn vague_words(spec: &Spec, _root: &Path) -> Vec<Violation> {
        spec::vague_words(spec)
    }

    /// The `sources` gate.
    fn sources(spec: &Spec, root: &Path) -> Vec<Violation> {
        spec::sources(spec, root)
    }

    /// The `test_plans` gate.
    fn test_plans(spec: &Spec, _root: &Path) -> Vec<Violation> {
        spec::test_plans(spec)
    }

    /// The `trace` gate.
    fn trace(spec: &Spec, _root: &Path) -> Vec<Violation> {
        spec::trace(spec)
    }

    /// The `evidence` gate.
    fn evidence(spec: &Spec, _root: &Path) -> Vec<Violation> {
        spec::evidence(spec)
    }

    /// The `schema` and `open_items` gates.
    fn open_items(spec: &Spec, root: &Path) -> Vec<Violation> {
        let mut all = spec::schema(spec);
        all.extend(spec::open_items(spec, root));
        all
    }

    /// The good fixture passes all gates, so the bad-file tests do not find false violations.
    #[track_caller]
    fn fixture_passes() {
        let violations = Fixture::new().all();
        assert!(
            violations.is_empty(),
            "the good fixture has violations:\n{}",
            violations
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    /// Verifies REQ-043: the requirement frontmatter of the repository passes the schema check.
    #[test]
    fn schema_gate_passes_on_repository() {
        repository_passes(schema, &[43, 53, 54]);
    }

    /// Verifies REQ-043: each rule of the schema check rejects a bad file, with the file and
    /// the rule in the message.
    #[test]
    fn schema_gate_rejects_bad_files() {
        fixture_passes();
        let one = Fixture::req_file(1);
        rejects(schema, 43, "missing key `priority`", |f| {
            f.replace(&one, "priority: must\n", "");
        });
        rejects(schema, 43, "unknown key `owner`", |f| {
            f.replace(&one, "priority: must\n", "priority: must\nowner: lead\n");
        });
        rejects(schema, 43, "`status` is `done`, not one of", |f| {
            f.replace(&one, "status: implemented", "status: done");
        });
        rejects(schema, 43, "`priority` is `high`", |f| {
            f.replace(&one, "priority: must", "priority: high");
        });
        rejects(schema, 43, "`verification` is `review`", |f| {
            f.replace(&one, "verification: test", "verification: review");
        });
        rejects(schema, 43, "`area` `space`", |f| {
            f.replace(&one, "area: product", "area: space");
        });
        rejects(schema, 43, "but the file is", |f| {
            f.replace(&one, &format!("id: {}", req(1)), &format!("id: {}", req(3)));
        });
        rejects(schema, 43, "is also the ID of", |f| {
            f.replace(&one, &format!("id: {}", req(1)), &format!("id: {}", req(3)));
        });
        rejects(
            schema,
            43,
            "`title` is not the text of the first heading",
            |f| {
                f.replace(&one, "title: Title", "title: Other title");
            },
        );
        rejects(schema, 43, "`depends_on` is not a list", |f| {
            f.replace(&one, "depends_on: []", "depends_on: none");
        });
        rejects(schema, 43, "is not a requirement ID", |f| {
            f.replace(&one, "depends_on: []", "depends_on: [REQ-1x]");
        });
        let missing = format!("`depends_on` {} does not exist", req(999));
        rejects(schema, 43, &missing, |f| {
            f.replace(
                &one,
                "depends_on: []",
                &format!("depends_on: [{}]", req(999)),
            );
        });
        rejects(schema, 43, "is the requirement itself", |f| {
            f.replace(&one, "depends_on: []", &format!("depends_on: [{}]", req(1)));
        });
        rejects(schema, 43, "is withdrawn", |f| {
            f.replace(&Fixture::req_file(3), "status: draft", "status: withdrawn");
            f.replace(&one, "depends_on: []", &format!("depends_on: [{}]", req(3)));
        });
        let cycle = format!("cycle: {} -> {} -> {}", req(1), req(2), req(1));
        rejects(schema, 43, &cycle, |f| {
            f.replace(&one, "depends_on: []", &format!("depends_on: [{}]", req(2)));
        });
        rejects(schema, 43, "no YAML frontmatter", |f| {
            f.write(&one, &format!("# {}: Title\n", req(1)));
        });
        rejects(schema, 43, "`title` is not a string", |f| {
            f.replace(&one, "title: Title of", "title: [Title]\nx: Title of");
        });
        let fixture = Fixture::new();
        fixture.replace(&one, "status: implemented", "status: [implemented");
        let error = spec::load(&fixture.root).unwrap_err();
        assert!(
            matches!(&error, SpecError::Yaml { path, line, .. }
                if path.ends_with(&one) && *line > 1),
            "a YAML error gives the file and the line: {error}"
        );
        assert!(error.to_string().contains(&one), "message names the file");
    }

    /// Verifies REQ-044: the requirement files of the repository have the required structure.
    #[test]
    fn structure_gate_passes_on_repository() {
        repository_passes(structure, &[44]);
    }

    /// Verifies REQ-044: a missing or misplaced section, a statement without `shall`, criteria
    /// without `1. ` and an unknown heading each fail.
    #[test]
    fn structure_gate_rejects_bad_files() {
        fixture_passes();
        let one = Fixture::req_file(1);
        rejects(structure, 44, "`## Rationale` is missing", |f| {
            f.replace(&one, "## Rationale\n\nA reason.\n\n", "");
        });
        rejects(structure, 44, "are not in this order", |f| {
            f.replace(&one, "## Rationale\n\nA reason.\n\n", "");
            f.replace(&one, "## Notes", "## Rationale\n\nA reason.\n\n## Notes");
        });
        rejects(structure, 44, "has no `shall`", |f| {
            f.replace(&one, "The emulator shall do", "The emulator does");
        });
        rejects(structure, 44, "no line that starts with `1. `", |f| {
            f.replace(&one, "1. A test", "- A test");
        });
        rejects(structure, 44, "`## Extra` is not permitted", |f| {
            f.replace(&one, "## Notes", "## Extra\n\nText.\n\n## Notes");
        });
        let fixture = Fixture::new();
        fixture.replace(&one, "status: implemented", "status: withdrawn");
        fixture.replace(&one, "## Rationale\n\nA reason.\n\n", "");
        assert!(
            fixture.run(structure).is_empty(),
            "a withdrawn requirement is not checked"
        );
    }

    /// Verifies REQ-044: a section that appears twice fails, also a second `## Requirement`
    /// after `## Acceptance criteria`, where the first occurrences are in the correct order.
    #[test]
    fn structure_gate_rejects_duplicate_sections() {
        fixture_passes();
        let one = Fixture::req_file(1);
        rejects(
            structure,
            44,
            "the section `## Requirement` appears 2 times",
            |f| {
                f.replace(
                    &one,
                    "## Notes",
                    "## Requirement\n\nThe emulator shall do two things.\n\n## Notes",
                );
            },
        );
        rejects(
            structure,
            44,
            "the section `## Notes` appears 2 times",
            |f| {
                f.replace(&one, "A note.\n", "A note.\n\n## Notes\n\nMore.\n");
            },
        );
    }

    /// Verifies REQ-045: the requirement statements and criteria of the repository have no
    /// vague words.
    #[test]
    fn vague_words_gate_passes_on_repository() {
        repository_passes(vague_words, &[45]);
        let words = fs::read_to_string(repo_root().join("docs/spec/vague-words.txt")).unwrap();
        let words: Vec<&str> = words.lines().filter(|l| !l.starts_with('#')).collect();
        for word in [
            "correct",
            "correctly",
            "properly",
            "appropriate",
            "as expected",
            "reasonable",
            "etc",
            "and so on",
            "user-friendly",
            "fast",
            "quickly",
        ] {
            assert!(words.contains(&word), "the list has {word:?}");
        }
    }

    /// Verifies REQ-045: a vague word fails with the file, the criterion number and the word; a
    /// word in backticks or inside another word does not.
    #[test]
    fn vague_words_gate_rejects_bad_files() {
        fixture_passes();
        let one = Fixture::req_file(1);
        rejects(vague_words, 45, "criterion 2: vague word `correct`", |f| {
            f.replace(&one, "`$FF`.\n", "`$FF`.\n2. The value is Correct.\n");
        });
        rejects(
            vague_words,
            45,
            "requirement statement: vague word `as expected`",
            |f| f.replace(&one, "one thing.", "one thing as expected."),
        );
        let fixture = Fixture::new();
        fixture.replace(&one, "`$FF`.", "`correct` and incorrect values.");
        let found = fixture.run(vague_words);
        assert!(found.is_empty(), "code spans and other words: {found:?}");
        let fixture = Fixture::new();
        fixture.replace(&one, "1. A test", "1. A correct test");
        let found = fixture.run(vague_words);
        assert!(
            found
                .iter()
                .all(|v| v.file.ends_with(&one) && v.line.is_some()),
            "the message gives the file and the line: {found:?}"
        );
    }

    /// Verifies REQ-046: the registry, the section indices, the committed files and the
    /// sources of the repository pass (criteria 1 to 8). The HRM and the FAQ are committed
    /// references with section indices.
    #[test]
    fn sources_gate_passes_on_repository() {
        repository_passes(sources, &[46]);
        let spec = spec::load(&repo_root()).unwrap();
        let entry = |id: &str| spec.registry.iter().find(|r| r.id == id).unwrap();
        for (id, file) in [
            ("HRM", "reference/altirra-hardware-reference.pdf"),
            ("FAQ", "reference/atari-8bit-faq.txt"),
        ] {
            assert_eq!(entry(id).storage, Storage::Commit, "{id} storage");
            assert_eq!(entry(id).file, file, "{id} file");
        }
        for (id, key, title) in [
            ("HRM", "2.5", "Peripheral Interface Adapter (PIA)"),
            ("HRM", "4.9", "WSYNC"),
            ("HRM", "D.2", "NTSC color encoding"),
            ("FAQ", "1.7", "What is the Atari 65XE?"),
        ] {
            assert_eq!(
                entry(id).sections.get(key).map(String::as_str),
                Some(title),
                "{id} {key}"
            );
        }
    }

    /// Verifies REQ-046: a registry entry without a key, with an empty value, a bad
    /// checksum or storage value, an ID that is not upper case or not the file name, or
    /// without a `## License` section fails (criterion 1). A section index that is missing or
    /// has a bad line fails (criterion 2).
    #[test]
    fn sources_gate_rejects_bad_registry() {
        fixture_passes();
        let hrm = "docs/spec/references/HRM.md";
        let index = "docs/spec/references/HRM.sections.txt";
        rejects(sources, 46, "missing key `edition`", |f| {
            f.replace(hrm, "edition: First edition\n", "");
        });
        rejects(sources, 46, "`author` is empty", |f| {
            f.replace(hrm, "author: An author", "author: \"\"");
        });
        rejects(
            sources,
            46,
            "is not 64 lower-case hexadecimal digits",
            |f| {
                f.replace(hrm, ABC_SHA256, &ABC_SHA256.to_uppercase());
            },
        );
        rejects(sources, 46, "`storage` is `git`", |f| {
            f.replace(hrm, "storage: commit", "storage: git");
        });
        rejects(sources, 46, "no `## License` section", |f| {
            f.replace(hrm, "## License", "## Rights");
        });
        rejects(sources, 46, "other than upper-case letters", |f| {
            let text = registry_entry("Demo", "pin", "https://x.org/a", "reference/pinned/a");
            f.write("docs/spec/references/Demo.md", &text);
            f.write("docs/spec/references/Demo.sections.txt", "");
        });
        rejects(
            sources,
            46,
            "`id` is `DEMO`, but the file is DEMO2.md",
            |f| {
                let text = fs::read_to_string(f.root.join("docs/spec/references/DEMO.md")).unwrap();
                f.write("docs/spec/references/DEMO2.md", &text);
                f.write("docs/spec/references/DEMO2.sections.txt", "");
            },
        );
        rejects(sources, 46, "the section index does not exist", |f| {
            fs::remove_file(f.root.join(index)).unwrap();
        });
        rejects(sources, 46, "no TAB between the key and the title", |f| {
            f.replace(index, "1.1\tIntroduction", "1.1 Introduction");
        });
        rejects(sources, 46, "the key `1 1` is empty or has a space", |f| {
            f.replace(index, "1.1\tIntroduction", "1 1\tIntroduction");
        });
        rejects(sources, 46, "the key `3.3` is on more than one line", |f| {
            f.replace(index, "1.1\tIntroduction", "3.3\tIntroduction");
        });
    }

    /// Verifies REQ-046: a citation that is not separated by `; `, a wrong section title, a key
    /// for a reference without sections (criterion 3), an `HRM` citation that is not first
    /// (criterion 4), an unknown ID, an unknown key or a missing key (criterion 5), and a
    /// project decision without notes (criterion 6) each fail.
    #[test]
    fn sources_gate_rejects_bad_files() {
        fixture_passes();
        let one = Fixture::req_file(1);
        let two = Fixture::req_file(2);
        let three = Fixture::req_file(3);
        let source = "source: HRM 3.3 Cycle timing (Clock speed)";
        rejects(sources, 46, "cites HRM 9.9, which is not in", |f| {
            f.replace(&one, "HRM 3.3", "HRM 9.9");
        });
        rejects(
            sources,
            46,
            "starts with `A`, which has no registry entry",
            |f| {
                f.replace(&one, source, "source: A book");
            },
        );
        rejects(sources, 46, "has no section key of", |f| {
            f.replace(&one, source, "source: HRM");
        });
        rejects(sources, 46, "but the title in", |f| {
            f.replace(&one, source, "source: HRM 3.3 Clock timing");
        });
        rejects(sources, 46, "but the title in", |f| {
            f.replace(&three, "Introduction; HRM", "Introduction, HRM");
        });
        rejects(sources, 46, "starts with `Project`, which has no", |f| {
            f.replace(
                &one,
                source,
                "source: Project decision; HRM 3.3 Cycle timing",
            );
        });
        rejects(
            sources,
            46,
            "has no sections, so the citation is only `DEMO`",
            |f| {
                f.replace(&three, "; DEMO", "; DEMO 1.1");
            },
        );
        rejects(
            sources,
            46,
            "the first citation is not an `HRM` citation",
            |f| {
                f.replace(
                    &three,
                    "HRM 1.1 Introduction; HRM 3.3 Cycle timing; DEMO",
                    "DEMO; HRM 1.1 Introduction",
                );
            },
        );
        rejects(sources, 46, "no `Notes` section", |f| {
            f.replace(&two, "\n## Notes\n\nA note.\n", "");
        });
        let fixture = Fixture::new();
        fixture.replace(&one, source, "source: DEMO");
        assert!(
            fixture.run(sources).is_empty(),
            "a source with one reference other than the HRM passes"
        );
    }

    /// Verifies REQ-046: a `commit` reference whose file has a different SHA-256, is missing,
    /// is outside `reference/` or is not in git fails (criterion 7).
    #[test]
    fn sources_gate_checks_committed_files() {
        fixture_passes();
        let hrm = "docs/spec/references/HRM.md";
        rejects(sources, 46, "the SHA-256 of `reference/hrm.pdf` is", |f| {
            f.write("reference/hrm.pdf", "abc\n");
        });
        rejects(
            sources,
            46,
            "`file` `reference/hrm.pdf` does not exist",
            |f| {
                fs::remove_file(f.root.join("reference/hrm.pdf")).unwrap();
            },
        );
        rejects(sources, 46, "is not in reference/ outside", |f| {
            f.replace(hrm, "file: reference/hrm.pdf", "file: docs/hrm.pdf");
            f.write("docs/hrm.pdf", "abc");
        });
        rejects(sources, 46, "is not in reference/ outside", |f| {
            f.replace(
                hrm,
                "file: reference/hrm.pdf",
                "file: reference/pinned/hrm.pdf",
            );
            f.write("reference/pinned/hrm.pdf", "abc");
        });
        let fixture = Fixture::new();
        let git = |args: &[&str]| {
            let output = process::Command::new("git")
                .args(args)
                .current_dir(&fixture.root)
                .output()
                .unwrap();
            assert!(output.status.success(), "git {args:?}: {output:?}");
        };
        git(&["init", "--quiet"]);
        assert_reports(
            &fixture.run(sources),
            46,
            "`file` `reference/hrm.pdf` is not in git",
        );
        git(&["add", "reference/hrm.pdf"]);
        assert!(fixture.run(sources).is_empty(), "a tracked file passes");
    }

    /// Verifies REQ-046: a `pin` reference with a file outside `reference/pinned/`, or with a
    /// URL without a commit hash, an archive.org item path or a Wayback Machine timestamp,
    /// fails (criterion 8). The three URL forms pass.
    #[test]
    fn sources_gate_checks_pinned_urls() {
        fixture_passes();
        let demo = "docs/spec/references/DEMO.md";
        let url = format!("https://github.com/demo/demo/raw/{COMMIT}/demo.bin");
        rejects(sources, 46, "is not in reference/pinned/", |f| {
            f.replace(
                demo,
                "file: reference/pinned/demo.bin",
                "file: reference/demo.bin",
            );
        });
        for bad in [
            "https://example.com/demo.bin",
            "https://github.com/demo/demo/raw/main/demo.bin",
            "https://github.com/demo/demo/raw/0123456789abcdef/demo.bin",
            "https://archive.org/details/demo",
            "https://archive.org/download/demo",
            "https://archive.org/download//demo.pdf",
            "https://archive.org/download/demo/",
            "https://web.archive.org/web/2024/https://example.com/demo.bin",
            "https://web.archive.org/web/*/https://example.com/demo.bin",
        ] {
            rejects(
                sources,
                46,
                "has no commit hash, archive.org item path",
                |f| {
                    f.replace(demo, &url, bad);
                },
            );
        }
        for good in [
            "https://raw.githubusercontent.com/a/b/0123456789abcdef0123456789abcdef01234567/c.txt",
            "https://archive.org/download/demo-item/demo.pdf",
            "https://web.archive.org/web/20240102030405/https://example.com/demo.bin",
            "https://web.archive.org/web/20240102030405id_/https://example.com/demo.bin",
        ] {
            let fixture = Fixture::new();
            fixture.replace(demo, &url, good);
            assert!(fixture.run(sources).is_empty(), "{good} passes");
        }
    }

    /// Verifies REQ-047: the references and links of the repository resolve.
    #[test]
    fn references_gate_passes_on_repository() {
        repository_passes(spec::references, &[47]);
    }

    /// Verifies REQ-047: a reference to a missing file, a range end that does not exist, a
    /// withdrawn requirement outside the records and a broken link each fail with the file, the
    /// line and the reference.
    #[test]
    fn references_gate_rejects_bad_files() {
        fixture_passes();
        let design = "docs/design/demo.md";
        let missing = format!("`{}` names no file", req(999));
        rejects(spec::references, 47, &missing, |f| {
            f.replace(
                design,
                "# Demo design\n",
                &format!("# Demo design\n\nSee {}.\n", req(999)),
            );
        });
        let range_end = format!("`{}` names no file", req(9));
        rejects(spec::references, 47, &range_end, |f| {
            let range = format!("{} to {}", req(1), req(9));
            f.replace(
                design,
                "# Demo design\n",
                &format!("# Demo design\n\n{range}.\n"),
            );
        });
        rejects(spec::references, 47, "`OI-002` names no file", |f| {
            f.replace(design, "# Demo design\n", "# Demo design\n\nSee OI-002.\n");
        });
        rejects(spec::references, 47, "the link `../missing.md`", |f| {
            f.replace(
                design,
                "# Demo design\n",
                "# Demo design\n\n[x](../missing.md)\n",
            );
        });
        let withdrawn = format!("`{}` is withdrawn", req(3));
        rejects(spec::references, 47, &withdrawn, |f| {
            f.replace(&Fixture::req_file(3), "status: draft", "status: withdrawn");
            f.replace(
                design,
                "# Demo design\n",
                &format!("# Demo design\n\nUse {}.\n", req(3)),
            );
        });
        let fixture = Fixture::new();
        fixture.replace(&Fixture::req_file(3), "status: draft", "status: withdrawn");
        let note = format!(
            "# Demo design\n\n{} is withdrawn. Family REQ-2xx.\n",
            req(3)
        );
        fixture.replace(design, "# Demo design\n", &note);
        let found: Vec<Violation> = fixture
            .run(spec::references)
            .into_iter()
            .filter(|v| v.line == Some(3))
            .collect();
        assert!(found.is_empty(), "permitted references: {found:?}");
        let fixture = Fixture::new();
        fixture.replace(
            design,
            "# Demo design\n",
            &format!("# Demo design\n\n{}\n", req(999)),
        );
        let found = fixture.run(spec::references);
        assert!(
            found
                .iter()
                .any(|v| v.file.ends_with(design) && v.line == Some(3)),
            "the message gives the file and the line: {found:?}"
        );
    }

    /// Verifies REQ-047 criterion 3: only the whole words `withdrawn` and `merged` excuse a
    /// withdrawn requirement, and `not withdrawn` or `not merged` does not.
    #[test]
    fn references_gate_matches_whole_words() {
        fixture_passes();
        let design = "docs/design/demo.md";
        let three = req(3);
        // The violations of the references gate on line 3 of the design, with `line` there
        // and REQ-003 withdrawn. The test file names REQ-003 too, so the line must be checked.
        let on_line = |line: &str| -> Vec<Violation> {
            let fixture = Fixture::new();
            fixture.replace(&Fixture::req_file(3), "status: draft", "status: withdrawn");
            fixture.replace(
                design,
                "# Demo design\n",
                &format!("# Demo design\n\n{line}\n"),
            );
            fixture
                .run(spec::references)
                .into_iter()
                .filter(|v| v.file.ends_with(design) && v.line == Some(3))
                .collect()
        };
        let withdrawn = format!("`{three}` is withdrawn");
        for line in [
            format!("{three} emerged later."),
            format!("{three} is unmerged."),
            format!("{three} is not withdrawn."),
            format!("{three} was not merged."),
            format!("{three} is withdrawnish."),
        ] {
            assert_reports(&on_line(&line), 47, &withdrawn);
        }
        for line in [
            format!("{three} is withdrawn."),
            format!("{three} was merged into {}.", req(1)),
            format!("Merged: {three}."),
            format!("{three} (withdrawn), {} is not withdrawn.", req(1)),
        ] {
            let found = on_line(&line);
            assert!(found.is_empty(), "{line:?} is permitted: {found:?}");
        }
    }

    /// Verifies REQ-048: each requirement of the repository is in exactly one test plan, with
    /// a test or an evidence record.
    #[test]
    fn test_plans_gate_passes_on_repository() {
        repository_passes(test_plans, &[48]);
    }

    /// Verifies REQ-048: a requirement in no test plan or in two, a `test` row without a test
    /// and an `inspection` row without the evidence file each fail.
    #[test]
    fn test_plans_gate_rejects_bad_files() {
        fixture_passes();
        let design = "docs/design/demo.md";
        let one = req(1);
        rejects(
            test_plans,
            48,
            &format!("{one} is in no design test plan"),
            |f| {
                f.replace(design, &format!("| {one} | `demo.rs` `first_test` |\n"), "");
            },
        );
        rejects(
            test_plans,
            48,
            &format!("{one} is in the test plans of"),
            |f| {
                f.write(
                "docs/design/other.md",
                &format!("# Other\n\n## Test plan\n\n| Requirement | Test |\n| --- | --- |\n| {one} | `x.rs` `other_test` |\n"),
            );
            },
        );
        rejects(test_plans, 48, "names no test in backticks", |f| {
            f.replace(design, "`demo.rs` `first_test`", "the first test");
        });
        let two = req(2);
        rejects(
            test_plans,
            48,
            &format!("does not name docs/verification/{two}.md"),
            |f| {
                f.replace(design, &format!("`docs/verification/{two}.md`"), "a review");
            },
        );
    }

    /// Verifies REQ-051: the evidence records of the repository are valid and complete.
    #[test]
    fn evidence_gate_passes_on_repository() {
        repository_passes(evidence, &[51]);
    }

    /// Verifies REQ-051: a missing record, a failed result and bad record fields each fail.
    #[test]
    fn evidence_gate_rejects_bad_files() {
        fixture_passes();
        let two = req(2);
        let record = format!("docs/verification/{two}.md");
        rejects(
            evidence,
            51,
            &format!("docs/verification/{two}.md does not exist"),
            |f| {
                fs::remove_file(f.root.join(&record)).unwrap();
            },
        );
        rejects(evidence, 51, "has `result: fail`", |f| {
            f.replace(&record, "result: pass", "result: fail");
        });
        rejects(evidence, 51, "is not an ISO 8601 date", |f| {
            f.replace(&record, "2026-12-01", "1 December 2026");
        });
        rejects(evidence, 51, "missing key `by`", |f| {
            f.replace(&record, "by: lead\n", "");
        });
        rejects(evidence, 51, "`method` is `demonstration`", |f| {
            f.replace(&record, "method: inspection", "method: demonstration");
        });
        rejects(evidence, 51, "`method` is `test`", |f| {
            f.replace(&record, "method: inspection", "method: test");
        });
        rejects(
            evidence,
            51,
            "the body has no subsection `Criterion 1`",
            |f| {
                f.replace(&record, "### Criterion 1\n", "");
            },
        );
        rejects(evidence, 51, "is not the ID in the file name", |f| {
            f.replace(
                &record,
                &format!("requirement: {two}"),
                &format!("requirement: {}", req(1)),
            );
        });
    }

    /// Verifies REQ-051 criterion 2: each acceptance criterion `N` has its own subsection
    /// whose heading starts with `Criterion N`. Other subsections do not count for a criterion.
    #[test]
    fn evidence_gate_checks_each_criterion() {
        fixture_passes();
        let two = req(2);
        let record = format!("docs/verification/{two}.md");
        let two_criteria = |f: &Fixture| {
            f.replace(
                &Fixture::req_file(2),
                "`$FF`.\n",
                "`$FF`.\n2. A person sees the value.\n",
            );
        };
        let needle = format!("no subsection `Criterion 2` for criterion 2 of {two}");
        rejects(evidence, 51, &needle, |f| {
            two_criteria(f);
            f.replace(
                &record,
                "### Criterion 1\n",
                "### Criterion 1\n\nA.\n\n### Notes\n",
            );
        });
        let needle = format!("no subsection `Criterion 1` for criterion 1 of {two}");
        rejects(evidence, 51, &needle, |f| {
            two_criteria(f);
            f.replace(
                &record,
                "### Criterion 1\n",
                "### Criterion 2\n\nA.\n\n### Criterion 2\n",
            );
        });
        rejects(evidence, 51, &needle, |f| {
            f.replace(&record, "### Criterion 1\n", "### Criterion 10\n");
        });
        let fixture = Fixture::new();
        two_criteria(&fixture);
        fixture.replace(
            &record,
            "### Criterion 1\n",
            "## Criterion 1: the value\n\nA.\n\n## Criterion 2\n",
        );
        let found = fixture.run(evidence);
        assert!(found.is_empty(), "one subsection per criterion: {found:?}");
    }

    /// Verifies REQ-052: the matrix of the repository has one row for each requirement that is
    /// not withdrawn, and the counts and violations.
    #[test]
    fn matrix_has_one_row_per_requirement_on_repository() {
        let root = repo_root();
        let spec = spec::load(&root).unwrap();
        let report = spec::matrix(
            &spec,
            &spec::check(&spec, &root),
            &Baseline::read(&root).unwrap(),
        );
        assert!(
            report.contains("| Requirement | Verification | State | Tests | Evidence |"),
            "header"
        );
        let table = report.split("\n## ").next().unwrap();
        for r in &spec.requirements {
            let rows = table
                .lines()
                .filter(|l| l.starts_with(&format!("| {} |", req(r.id))))
                .count();
            assert_eq!(rows, usize::from(r.active()), "rows of {}", req(r.id));
        }
        assert!(report.contains("\nCounts: "), "counts line");
        assert!(report.contains("\n## Violations\n"), "violations section");
    }

    /// Verifies REQ-052: the matrix has one row for each requirement that is not withdrawn,
    /// with its state, tests and evidence, and the counts and violations.
    #[test]
    fn matrix_has_one_row_per_requirement() {
        let fixture = Fixture::new();
        let report = fs::read_to_string(fixture.root.join(MATRIX)).unwrap();
        let (one, two, three) = (req(1), req(2), req(3));
        for row in [
            format!("| {one} | test | tested | crates/demo/tests/demo.rs `first_test` |  |"),
            format!(
                "| {two} | inspection | not a test requirement |  | docs/verification/{two}.md (pass) |"
            ),
            format!(
                "| {three} | test | pending | crates/demo/tests/demo.rs `third_test` (ignored) |  |"
            ),
        ] {
            assert!(report.contains(&row), "row {row} in:\n{report}");
        }
        assert!(
            report.contains(
                "Counts: not a test requirement: 1, pending: 1, tested: 1. Violations: 0 new, \
                 0 in the baseline."
            ),
            "counts: {report}"
        );
        let missing = Fixture::new();
        missing.replace(
            "crates/demo/tests/demo.rs",
            &format!("/// Verifies {three}.\n#[test]\n#[ignore = \"planned: #20\"]\nfn third_test"),
            "fn helper",
        );
        let report = spec::matrix(&missing.spec(), &[], &Baseline::default());
        let row = format!("| {three} | test | missing |  |  |");
        assert!(report.contains(&row), "row {row} in:\n{report}");
        fixture.replace(
            &Fixture::req_file(1),
            "status: implemented",
            "status: withdrawn",
        );
        let spec = fixture.spec();
        let violations = spec::check(&spec, &fixture.root);
        let first = violations.first().unwrap();
        let baseline = Baseline::parse(&first.key());
        let report = spec::matrix(&spec, &violations, &baseline);
        assert!(
            !report.contains(&format!("| {one} |")),
            "no row for a withdrawn requirement"
        );
        let counts = format!(
            "Violations: {} new, 1 in the baseline.",
            violations.len() - 1
        );
        assert!(report.contains(&counts), "{counts} in:\n{report}");
        assert!(
            report.contains("| Rule | File | Line | Message |"),
            "violation table"
        );
        let known = report
            .split("### Baseline violations by rule")
            .nth(1)
            .unwrap();
        let rows: Vec<&str> = known.lines().filter(|l| l.starts_with("| REQ-")).collect();
        assert_eq!(rows, [format!("| REQ-{:03} | 1 |", first.rule)], "{report}");
    }

    /// Verifies REQ-053: the open items of the repository pass the `schema` and `open_items`
    /// gates.
    #[test]
    fn open_item_gate_passes_on_repository() {
        repository_passes(open_items, &[53]);
    }

    /// Verifies REQ-053: an open item with bad frontmatter or a `Decision` section that does
    /// not agree with its status fails.
    #[test]
    fn open_item_gate_rejects_bad_files() {
        fixture_passes();
        let item = "docs/spec/open-items/OI-001.md";
        rejects(open_items, 53, "`status` is `closed`", |f| {
            f.replace(item, "status: open", "status: closed");
        });
        rejects(open_items, 53, "missing key `affects`", |f| {
            f.replace(item, "affects:", "touches:");
        });
        rejects(
            open_items,
            53,
            "`affects` item `docs/design/missing.md` does not exist",
            |f| {
                f.replace(item, "docs/design/demo.md", "docs/design/missing.md");
            },
        );
        let missing = format!("`affects` item `{}` does not exist", req(999));
        rejects(open_items, 53, &missing, |f| {
            f.replace(item, &req(1), &req(999));
        });
        rejects(
            open_items,
            53,
            "is `decided`, but the `Decision` section has no decision",
            |f| {
                f.replace(item, "status: open", "status: decided");
            },
        );
        rejects(
            open_items,
            53,
            "is `open`, but the `Decision` section has a decision",
            |f| {
                f.replace(item, "Not decided.", "Option 1.");
            },
        );
        let fixture = Fixture::new();
        fixture.replace(item, "status: open", "status: decided");
        fixture.replace(item, "Not decided.", "Option 1.");
        assert!(
            fixture.run(open_items).is_empty(),
            "a decided item with a decision"
        );
    }

    /// Verifies REQ-053 criterion 1: an `affects` path that is absolute, or whose `..` leaves
    /// the repository, fails, also when the path exists on the host.
    #[test]
    fn open_item_gate_rejects_paths_outside_the_repository() {
        fixture_passes();
        let item = "docs/spec/open-items/OI-001.md";
        for path in ["/bin/sh", "docs/../..", "../outside.md"] {
            let needle = format!("`affects` item `{path}` is not a path in the repository");
            rejects(open_items, 53, &needle, |f| {
                f.replace(item, "docs/design/demo.md", path);
            });
        }
        let fixture = Fixture::new();
        fixture.replace(item, "docs/design/demo.md", "docs/../docs/design/demo.md");
        let found = fixture.run(open_items);
        assert!(found.is_empty(), "a `..` inside the repository: {found:?}");
    }

    /// Verifies REQ-053: the generated indexes of the repository are up to date.
    #[test]
    fn indexes_are_up_to_date_on_repository() {
        let root = repo_root();
        let spec = spec::load(&root).unwrap();
        let stale: Vec<String> = spec::indexes(&spec, &root)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(stale.is_empty(), "{}", stale.join("\n"));
    }

    /// Verifies REQ-053: the generated indexes of the fixture are up to date, and a stale index
    /// fails.
    #[test]
    fn indexes_are_up_to_date() {
        for path in [REQUIREMENT_INDEX, OPEN_ITEM_INDEX] {
            let fixture = Fixture::new();
            fixture.write(path, "# Old\n");
            assert_reports(&fixture.run(spec::indexes), 53, "not up to date");
            let _counts = spec::generate(&fixture.root).unwrap();
            assert!(
                fixture.run(spec::indexes).is_empty(),
                "{path} is generated again"
            );
        }
        let fixture = Fixture::new();
        fixture.replace(
            &Fixture::req_file(1),
            "title: Title of",
            "title: New title of",
        );
        let found = fixture.run(spec::indexes);
        assert!(
            found.iter().any(|v| v.file == Path::new(REQUIREMENT_INDEX)),
            "a changed title makes the index stale: {found:?}"
        );
        let fixture = Fixture::new();
        let one = req(1);
        let rows = [
            (
                REQUIREMENT_INDEX,
                format!(
                    "| [{one}]({one}.md) | Title of {one} | implemented | must | product | test |"
                ),
            ),
            (
                OPEN_ITEM_INDEX,
                "| [OI-001](OI-001.md) | A question | product | open |".to_owned(),
            ),
        ];
        for (path, row) in rows {
            let text = fs::read_to_string(fixture.root.join(path)).unwrap();
            assert!(text.contains(&row), "{row} in {path}:\n{text}");
        }
    }

    mod api;
    mod files;
    mod readme;
    mod rules;
    mod trace;

    /// Verifies REQ-055: all gates run on the repository in no more than 10 seconds, and the
    /// baseline has no line that matches no violation. The gates include the `readme` gate
    /// of REQ-056.
    #[test]
    fn gates_run_within_10_seconds() {
        let root = repo_root();
        #[expect(
            clippy::disallowed_methods,
            reason = "the gate measures the host time; the core reads no clock (REQ-014)"
        )]
        let start = Instant::now();
        let spec = spec::load(&root).unwrap();
        let violations = spec::check(&spec, &root);
        let elapsed = start.elapsed();
        assert!(RULES.contains(&56), "the README rules are gate rules");
        let readme = spec::readme(&spec, &root);
        assert!(
            readme.iter().all(|v| violations.contains(v)),
            "the check runs the readme gate"
        );
        assert!(
            elapsed <= Duration::from_secs(10),
            "the gates took {elapsed:?}"
        );
        let baseline = Baseline::read(&root).unwrap();
        let new: Vec<String> = baseline
            .filter(&violations)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert!(new.is_empty(), "new violations:\n{}", new.join("\n"));
        let stale = baseline.stale(&violations, RULES);
        assert!(
            stale.is_empty(),
            "stale baseline lines:\n{}",
            stale.join("\n")
        );
        assert!(
            baseline.unknown_rules().is_empty(),
            "baseline lines without a rule"
        );
        let makefile = fs::read_to_string(root.join("Makefile")).unwrap();
        assert!(
            makefile.contains("spec-check:\n\tcargo test -p atari-harness --locked --test spec_gates --test traceability"),
            "make spec-check runs the gates"
        );
    }
}
