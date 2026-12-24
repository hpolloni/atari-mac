//! The README rules (REQ-056): the `make` targets and the command-line options that
//! `README.md` names.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::{README, Spec, Violation, text};

/// The rule of the README checks.
const RULE: u16 = 56;

/// The text of `README.md` in the loaded documents, if the file exists.
fn readme_text(spec: &Spec) -> Option<&str> {
    spec.documents
        .iter()
        .find(|d| d.path == Path::new(README))
        .map(|d| d.text.as_str())
}

/// The targets of the rules of a `Makefile`: the names before `:` of the lines that do not
/// start with a space, a tab or `#`, and that are not variable assignments.
fn make_targets(makefile: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in makefile.lines() {
        if line.starts_with([' ', '\t', '#', '.']) {
            continue;
        }
        let Some((names, rest)) = line.split_once(':') else {
            continue;
        };
        if rest.starts_with('=') || names.contains('=') {
            continue;
        }
        out.extend(names.split_whitespace().map(str::to_owned));
    }
    out
}

/// The command-line options (`--name`) in `text`. The name starts with a letter, and the
/// character before `--` is not part of a word.
fn options(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (start, _) in text.match_indices("--") {
        let before = text.get(..start).and_then(|t| t.chars().next_back());
        if before.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            continue;
        }
        let rest = text.get(start + 2..).unwrap_or_default();
        if !rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
            continue;
        }
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .unwrap_or(rest.len());
        let name = rest.get(..end).unwrap_or_default().trim_end_matches('-');
        out.push(format!("--{name}"));
    }
    out
}

/// The help text of the frontend: the string of `const USAGE` in `src/cli.rs`.
fn usage(cli: &str) -> Option<&str> {
    let start = cli.find("const USAGE: &str = \"")?;
    let rest = cli.get(start..)?;
    let open = rest.find('"')? + 1;
    let body = rest.get(open..)?;
    body.get(..body.find("\";")?)
}

/// The part of a command whose options are options of the frontend. A command that starts
/// with `cargo` has options of other programs: only the arguments after ` -- ` of a
/// `cargo run` of the default binary are options of the frontend.
fn frontend_part(command: &str) -> &str {
    let command = command.trim();
    let mut words = command.split_whitespace();
    if words.next() != Some("cargo") {
        return command;
    }
    let other = ["-p", "--package", "--bin", "--example", "--manifest-path"];
    let default_run = words.next() == Some("run")
        && !command
            .split_whitespace()
            .take_while(|w| *w != "--")
            .any(|w| other.contains(&w));
    match command.split_once(" -- ") {
        Some((_, args)) if default_run => args,
        _ => "",
    }
}

/// The targets of each `make <target>` in a command.
fn make_target(command: &str) -> Vec<String> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let mut out = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if *word != "make" {
            continue;
        }
        let target = words
            .iter()
            .skip(index + 1)
            .find(|w| !w.starts_with('-') && !w.contains('='));
        if let Some(target) = target {
            out.push((*target).to_owned());
        }
    }
    out
}

/// A line of a fenced code block without its shell comment.
fn without_comment(line: &str) -> &str {
    let mut end = line.len();
    for (index, _) in line.match_indices('#') {
        let before = line.get(..index).and_then(|t| t.chars().next_back());
        if before.is_none_or(char::is_whitespace) {
            end = index;
            break;
        }
    }
    line.get(..end).unwrap_or_default()
}

/// The commands and the text of one README line in which options and `make` targets count.
struct Parts<'a> {
    /// The code spans, or the line of a code block.
    commands: Vec<&'a str>,
    /// The text outside the code spans.
    prose: String,
}

/// Splits one line of `README.md` into its commands and its prose.
fn parts(line: &str, in_fence: bool) -> Parts<'_> {
    if in_fence {
        Parts {
            commands: vec![without_comment(line)],
            prose: String::new(),
        }
    } else {
        Parts {
            commands: text::code_spans(line),
            prose: text::without_code(line),
        }
    }
}

/// REQ-056: the `make` targets and the command-line options of `README.md` exist.
///
/// Each `make <target>` in a code span or a code block names a target in `Makefile`, and
/// each command-line option (`--name`) is in the help text of the frontend (`src/cli.rs`).
/// Options in a command that starts with `cargo` are options of other programs, except the
/// arguments after ` -- ` of `cargo run`.
#[must_use]
pub fn readme(spec: &Spec, root: &Path) -> Vec<Violation> {
    let file = Path::new(README);
    let Some(readme) = readme_text(spec) else {
        return vec![Violation::new(RULE, file, None, "the file does not exist")];
    };
    let mut out = Vec::new();
    let makefile = fs::read_to_string(root.join("Makefile")).unwrap_or_default();
    let targets = make_targets(&makefile);
    let cli = spec
        .documents
        .iter()
        .find(|d| d.path == Path::new("src/cli.rs"));
    let help = cli.and_then(|d| usage(&d.text));
    if help.is_none() {
        let message = "src/cli.rs has no help text (`const USAGE: &str`)";
        out.push(Violation::new(RULE, file, None, message));
    }
    let known: BTreeSet<String> = options(help.unwrap_or_default()).into_iter().collect();
    let mut in_fence = false;
    for (index, line) in readme.lines().enumerate() {
        let number = Some(index + 1);
        if text::is_fence(line) {
            in_fence = !in_fence;
            continue;
        }
        let parts = parts(line, in_fence);
        for command in &parts.commands {
            for target in make_target(command) {
                if !targets.contains(&target) {
                    let message =
                        format!("`make {target}`: `{target}` is not a target in Makefile");
                    out.push(Violation::new(RULE, file, number, message));
                }
            }
        }
        let texts = parts
            .commands
            .iter()
            .map(|c| frontend_part(c))
            .chain([parts.prose.as_str()]);
        for option in texts.flat_map(options) {
            if !known.contains(&option) {
                let message = format!("`{option}` is not an option in the help text of src/cli.rs");
                out.push(Violation::new(RULE, file, number, message));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makefile_targets_skip_assignments() {
        let targets = make_targets("A := 1\nB=2\n.PHONY: x\nx y: z\n\tcmd: no\n# c: no\n");
        let names: Vec<&str> = targets.iter().map(String::as_str).collect();
        assert_eq!(names, ["x", "y"]);
    }

    #[test]
    fn options_need_a_word_boundary_and_a_letter() {
        assert_eq!(
            options("a --pal-blending, x--no, --- | <!-- c --> `--9` --scale"),
            ["--pal-blending", "--scale"]
        );
        assert_eq!(options("x_--a x---b ab --pal"), ["--pal"]);
    }

    #[test]
    fn cargo_commands_check_only_the_frontend_arguments() {
        assert_eq!(frontend_part("cargo test --all-targets"), "");
        assert_eq!(frontend_part("cargo run --release -- --pal"), "--pal");
        assert_eq!(frontend_part("cargo run -p x --bin y -- --z"), "");
        assert_eq!(frontend_part("demo --pal"), "demo --pal");
    }

    #[test]
    fn make_targets_and_comments_of_commands() {
        assert_eq!(make_target("make -j4 V=1 check && make"), ["check"]);
        assert_eq!(without_comment("make roms  # make x"), "make roms  ");
        assert_eq!(without_comment("a#b"), "a#b");
        assert_eq!(usage("x"), None);
        assert_eq!(usage("pub const USAGE: &str = \"x --a\";\n"), Some("x --a"));
    }
}
