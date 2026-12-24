#!/usr/bin/env python3
"""Offline tests for `sync-slices.py`.

The tests never contact GitHub. They replace `fetch_issues` and the index path
with test data, and they run every check of the sync script:

    python3 scripts/test_sync_slices.py
"""

from __future__ import annotations

import importlib.util
import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

# Keep the scripts directory free of `__pycache__` when the tests run.
sys.dont_write_bytecode = True

_SPEC = importlib.util.spec_from_file_location(
    "sync_slices", Path(__file__).resolve().parent / "sync-slices.py"
)
sync_slices = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(sync_slices)


class FakeResult:
    """The result object that `subprocess.run` returns."""

    def __init__(self, returncode=0, stdout="", stderr=""):
        self.returncode = returncode
        self.stdout = stdout
        self.stderr = stderr


DEFAULT_PACKAGES = (
    "  - id: WP-0\n"
    "    title: Interfaces\n"
    "    status: done\n"
    "    requirements: []\n"
    "  - id: WP-1\n"
    "    title: CPU\n"
    "    status: done\n"
    "    requirements: [REQ-100, REQ-101]"
)


def make_block(
    slice_id="SLICE-01",
    title="Boot to BASIC and type a command",
    status="done",
    depends_on='"none"',
    packages=DEFAULT_PACKAGES,
):
    """Build one metadata block with the default valid data."""
    lines = [
        f"id: {slice_id}",
        f"title: {title}",
        f"status: {status}",
        f"depends_on: {depends_on}",
        "packages:",
    ]
    if packages:
        lines.append(packages)
    return "\n".join(lines)


def make_body(block, heading="## Slice metadata", after="\n\n"):
    """Build an issue body that ends with the metadata section."""
    before = "# SLICE-01: Boot to BASIC\n\n## Goal\n\nThe plan text.\n\n"
    return f"{before}{heading}\n\n```yaml\n{block}\n```\n{after}"


def make_issue(
    number=12,
    slice_id="SLICE-01",
    title_text="Boot to BASIC and type a command",
    state="CLOSED",
    status=None,
    body=None,
):
    """Build one issue dict with the default valid data."""
    if status is None:
        status = "done" if state == "CLOSED" else "in-progress"
    if body is None:
        body = make_body(
            make_block(slice_id=slice_id, title=title_text, status=status)
        )
    nn = slice_id.split("-", 1)[1]
    return {
        "number": number,
        "title": f"SLICE-{nn}: {title_text}",
        "state": state,
        "body": body,
    }


class FetchTests(unittest.TestCase):
    """The `gh issue list` command and its error handling."""

    def test_command_arguments(self):
        captured = {}

        def fake_run(command, **kwargs):
            captured["command"] = command
            return FakeResult(stdout="[]")

        with mock.patch.object(sync_slices.subprocess, "run", fake_run):
            sync_slices.fetch_issues()
        self.assertEqual(
            captured["command"],
            [
                "gh", "issue", "list",
                "--state", "all",
                "--label", "slice",
                "--repo", "hpolloni/atari-mac",
                "--json", "number,title,state,body",
                "--limit", str(sync_slices.ISSUE_LIMIT),
            ],
        )

    def test_gh_missing(self):
        with mock.patch.object(
            sync_slices.subprocess, "run", side_effect=FileNotFoundError
        ):
            with self.assertRaises(sync_slices.SyncError) as ctx:
                sync_slices.fetch_issues()
        self.assertIn("gh", str(ctx.exception))

    def test_gh_failure(self):
        result = FakeResult(returncode=1, stderr="auth required")
        with mock.patch.object(sync_slices.subprocess, "run",
                               return_value=result):
            with self.assertRaises(sync_slices.SyncError) as ctx:
                sync_slices.fetch_issues()
        self.assertIn("auth required", str(ctx.exception))

    def test_invalid_json(self):
        result = FakeResult(stdout="not json")
        with mock.patch.object(sync_slices.subprocess, "run",
                               return_value=result):
            with self.assertRaises(sync_slices.SyncError):
                sync_slices.fetch_issues()

    def test_json_not_a_list(self):
        result = FakeResult(stdout='{"number": 12}')
        with mock.patch.object(sync_slices.subprocess, "run",
                               return_value=result):
            with self.assertRaises(sync_slices.SyncError):
                sync_slices.fetch_issues()

    def test_truncated_result(self):
        many = json.dumps([{"number": i} for i in range(sync_slices.ISSUE_LIMIT)])
        result = FakeResult(stdout=many)
        with mock.patch.object(sync_slices.subprocess, "run",
                               return_value=result):
            with self.assertRaises(sync_slices.SyncError) as ctx:
                sync_slices.fetch_issues()
        self.assertIn("incomplete", str(ctx.exception))


class ExtractTests(unittest.TestCase):
    """The extraction of the fenced YAML block from one issue body."""

    def test_valid_extraction(self):
        block = make_block()
        body = make_body(block)
        self.assertEqual(sync_slices.extract_metadata_block(body, 12), block)

    def test_missing_heading(self):
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.extract_metadata_block("# Plan\n\nNo section.\n", 12)
        self.assertIn("## Slice metadata", str(ctx.exception))

    def test_heading_without_content(self):
        with self.assertRaises(sync_slices.SyncError):
            sync_slices.extract_metadata_block("## Slice metadata\n", 12)

    def test_another_heading_between(self):
        body = "## Slice metadata\n\n## Notes\n\n```yaml\nid: X\n```\n"
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.extract_metadata_block(body, 12)
        self.assertIn("another heading", str(ctx.exception))

    def test_missing_fence(self):
        body = "## Slice metadata\n\nid: SLICE-01\n"
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.extract_metadata_block(body, 12)
        self.assertIn("```yaml", str(ctx.exception))

    def test_wrong_fence_language(self):
        body = "## Slice metadata\n\n```yml\nid: SLICE-01\n```\n"
        with self.assertRaises(sync_slices.SyncError):
            sync_slices.extract_metadata_block(body, 12)

    def test_unclosed_fence(self):
        body = "## Slice metadata\n\n```yaml\nid: SLICE-01\n"
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.extract_metadata_block(body, 12)
        self.assertIn("not closed", str(ctx.exception))

    def test_content_after_block(self):
        body = make_body(make_block(), after="\n\n## Extra\n\nMore text.\n")
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.extract_metadata_block(body, 12)
        self.assertIn("last section", str(ctx.exception))

    def test_empty_block(self):
        body = "## Slice metadata\n\n```yaml\n```\n"
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.extract_metadata_block(body, 12)
        self.assertIn("empty", str(ctx.exception))

    def test_last_heading_wins(self):
        first = make_body(make_block(), heading="## Slice metadata")
        body = first.rstrip("\n") + "\n\n## Slice metadata\n\n```yaml\n" + \
            make_block(title="Other") + "\n```\n"
        result = sync_slices.extract_metadata_block(body, 12)
        self.assertIn("title: Other", result)

    def test_blank_lines_trimmed(self):
        body = "## Slice metadata\n\n```yaml\n\nid: SLICE-01\n\n```\n"
        result = sync_slices.extract_metadata_block(body, 12)
        self.assertEqual(result, "id: SLICE-01")

    def test_trailing_blank_lines_after_fence_are_allowed(self):
        body = make_body(make_block(), after="\n\n   \n")
        self.assertEqual(
            sync_slices.extract_metadata_block(body, 12), make_block()
        )


class ParseIssueTests(unittest.TestCase):
    """The checks of one issue: title, ID, status and state."""

    def parse(self, issue):
        return sync_slices.parse_issue(issue)

    def test_valid_issue(self):
        record = self.parse(make_issue())
        self.assertEqual(record["number"], 12)
        self.assertEqual(record["slice_id"], "SLICE-01")
        self.assertEqual(record["status"], "done")
        self.assertEqual(record["block"], make_block())

    def test_valid_open_issue(self):
        record = self.parse(
            make_issue(number=21, slice_id="SLICE-12",
                       title_text="Code quality gates", state="OPEN",
                       status="in-progress")
        )
        self.assertEqual(record["status"], "in-progress")

    def test_bad_issue_number(self):
        for number in (0, -1, "12", None, True):
            issue = make_issue()
            issue["number"] = number
            with self.subTest(number=number):
                with self.assertRaises(sync_slices.SyncError):
                    self.parse(issue)

    def test_bad_state(self):
        issue = make_issue()
        issue["state"] = "MERGED"
        with self.assertRaises(sync_slices.SyncError):
            self.parse(issue)

    def test_title_without_slice_id(self):
        issue = make_issue()
        issue["title"] = "Boot to BASIC and type a command"
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("SLICE-NN: title", str(ctx.exception))

    def test_title_with_one_digit_slice_id(self):
        issue = make_issue()
        issue["title"] = "SLICE-1: Boot to BASIC"
        with self.assertRaises(sync_slices.SyncError):
            self.parse(issue)

    def test_title_without_text(self):
        issue = make_issue()
        issue["title"] = "SLICE-01:"
        with self.assertRaises(sync_slices.SyncError):
            self.parse(issue)

    def test_id_does_not_match_title(self):
        issue = make_issue(body=make_body(make_block(slice_id="SLICE-02")))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("does not match", str(ctx.exception))

    def test_bad_id_format(self):
        issue = make_issue(body=make_body(make_block(slice_id="slice-01")))
        with self.assertRaises(sync_slices.SyncError):
            self.parse(issue)

    def test_title_does_not_match_issue_title(self):
        issue = make_issue(body=make_body(make_block(title="Other title")))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("does not match", str(ctx.exception))

    def test_quoted_title_is_accepted(self):
        block = make_block(title='"Boot to BASIC and type a command"')
        issue = make_issue(body=make_body(block))
        record = self.parse(issue)
        self.assertEqual(record["slice_id"], "SLICE-01")

    def test_bad_status(self):
        issue = make_issue(status="finished", state="OPEN")
        issue["body"] = make_body(make_block(status="finished"))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("status", str(ctx.exception))

    def test_done_issue_must_be_closed(self):
        issue = make_issue(state="OPEN", status="done")
        issue["body"] = make_body(make_block(status="done"))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("close the issue", str(ctx.exception))

    def test_planned_issue_must_be_open(self):
        issue = make_issue(state="CLOSED", status="planned")
        issue["body"] = make_body(make_block(status="planned"))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("does not match", str(ctx.exception))

    def test_missing_fields(self):
        for drop in ("id", "title", "status", "depends_on", "packages"):
            if drop == "packages":
                block = make_block(packages="")
            else:
                block_lines = make_block().split("\n")
                kept = [
                    line for line in block_lines
                    if not line.startswith(drop + ":")
                ]
                block = "\n".join(kept)
            issue = make_issue(body=make_body(block))
            with self.subTest(missing=drop):
                with self.assertRaises(sync_slices.SyncError) as ctx:
                    self.parse(issue)
                if drop == "packages":
                    self.assertIn("no work packages", str(ctx.exception))
                else:
                    self.assertIn("misses", str(ctx.exception))

    def test_unknown_field(self):
        block = make_block().replace(
            'depends_on: "none"\n', 'depends_on: "none"\nowner: someone\n', 1
        )
        issue = make_issue(body=make_body(block))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("unknown field", str(ctx.exception))

    def test_duplicate_field(self):
        block = make_block().replace(
            "title: Boot to BASIC and type a command\n",
            "title: Boot to BASIC and type a command\ntitle: Again\n",
            1,
        )
        issue = make_issue(body=make_body(block))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("appears twice", str(ctx.exception))

    def test_empty_depends_on(self):
        issue = make_issue(body=make_body(make_block(depends_on='""')))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("depends_on", str(ctx.exception))

    def test_indented_line_outside_packages(self):
        block = "  orphan: yes\n" + make_block()
        issue = make_issue(body=make_body(block))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(issue)
        self.assertIn("outside the packages block", str(ctx.exception))

    def test_junk_line(self):
        block = make_block() + "\nsome prose here"
        issue = make_issue(body=make_body(block))
        with self.assertRaises(sync_slices.SyncError):
            self.parse(issue)


class PackagesTests(unittest.TestCase):
    """The checks of the packages block."""

    def parse(self, packages):
        issue = make_issue(body=make_body(make_block(packages=packages)))
        return sync_slices.parse_issue(issue)

    def test_empty_packages_value(self):
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse("")
        self.assertIn("no work packages", str(ctx.exception))

    def test_packages_with_inline_value(self):
        block = make_block().replace("packages:", "packages: []")
        issue = make_issue(body=make_body(block))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.parse_issue(issue)
        self.assertIn("remove the value", str(ctx.exception))

    def test_package_without_id(self):
        packages = "  - title: CPU\n    status: done\n    requirements: []"
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("before the first work package", str(ctx.exception))

    def test_package_missing_fields(self):
        packages = "  - id: WP-1\n    title: CPU\n    status: done"
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("requirements", str(ctx.exception))

    def test_package_unknown_field(self):
        packages = (
            "  - id: WP-1\n    title: CPU\n    status: done\n"
            "    requirements: []\n    owner: someone"
        )
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("unknown field", str(ctx.exception))

    def test_bad_work_package_id(self):
        packages = (
            "  - id: package-1\n    title: CPU\n    status: done\n"
            "    requirements: []"
        )
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("WP-N", str(ctx.exception))

    def test_bad_package_status(self):
        packages = (
            "  - id: WP-1\n    title: CPU\n    status: finished\n"
            "    requirements: []"
        )
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("status", str(ctx.exception))

    def test_requirements_not_a_flow_list(self):
        packages = (
            "  - id: WP-1\n    title: CPU\n    status: done\n"
            "    requirements: REQ-100"
        )
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("flow list", str(ctx.exception))

    def test_requirements_with_range(self):
        packages = (
            "  - id: WP-1\n    title: CPU\n    status: done\n"
            "    requirements: [REQ-100 to REQ-200]"
        )
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("REQ-NNN", str(ctx.exception))

    def test_requirements_duplicate(self):
        packages = (
            "  - id: WP-1\n    title: CPU\n    status: done\n"
            "    requirements: [REQ-100, REQ-100]"
        )
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("twice", str(ctx.exception))

    def test_requirements_block_style_rejected(self):
        packages = (
            "  - id: WP-1\n    title: CPU\n    status: done\n"
            "    requirements:\n      - REQ-100"
        )
        with self.assertRaises(sync_slices.SyncError):
            self.parse(packages)

    def test_empty_requirements_allowed(self):
        packages = (
            "  - id: WP-1\n    title: CPU\n    status: done\n"
            "    requirements: []"
        )
        record = self.parse(packages)
        self.assertEqual(record["slice_id"], "SLICE-01")

    def test_field_after_packages_block(self):
        block = make_block() + "\ndepends_on: \"SLICE-01\""
        issue = make_issue(body=make_body(block))
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.parse_issue(issue)
        self.assertIn("follows the packages block", str(ctx.exception))

    def test_indent_before_first_package(self):
        packages = "    orphan: yes\n" + DEFAULT_PACKAGES
        with self.assertRaises(sync_slices.SyncError) as ctx:
            self.parse(packages)
        self.assertIn("before the first work package", str(ctx.exception))


class BuildIndexTests(unittest.TestCase):
    """The checks across issues and the output format."""

    def test_no_issues(self):
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.build_index([])
        self.assertIn("no issues", str(ctx.exception))

    def test_sorts_by_slice_id(self):
        issues = [
            make_issue(number=14, slice_id="SLICE-05", title_text="Disk drive"),
            make_issue(number=10, slice_id="SLICE-03", title_text="Sound"),
            make_issue(number=12, slice_id="SLICE-01"),
        ]
        text = sync_slices.build_index(issues)
        positions = [text.index(f"id: SLICE-{nn}") for nn in ("01", "03", "05")]
        self.assertEqual(positions, sorted(positions))

    def test_output_format(self):
        issues = [
            make_issue(number=12, slice_id="SLICE-01"),
            make_issue(number=11, slice_id="SLICE-02",
                       title_text="Graphics", state="CLOSED"),
        ]
        text = sync_slices.build_index(issues)
        self.assertTrue(text.startswith("---\nissue: 12\n"))
        self.assertIn("---\nissue: 11\n", text)
        self.assertFalse(text.rstrip("\n").endswith("---"))
        self.assertTrue(text.endswith("\n"))
        self.assertFalse(text.endswith("\n\n"))

    def test_deterministic_output(self):
        issues = [
            make_issue(number=12, slice_id="SLICE-01"),
            make_issue(number=11, slice_id="SLICE-02", title_text="Graphics"),
            make_issue(number=10, slice_id="SLICE-03", title_text="Sound"),
        ]
        first = sync_slices.build_index(issues)
        second = sync_slices.build_index(list(reversed(issues)))
        self.assertEqual(first, second)

    def test_duplicate_slice_id(self):
        issues = [
            make_issue(number=12, slice_id="SLICE-01"),
            make_issue(number=13, slice_id="SLICE-01",
                       title_text="Boot to BASIC and type a command"),
        ]
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.build_index(issues)
        self.assertIn("appears twice", str(ctx.exception))
        self.assertIn("12", str(ctx.exception))
        self.assertIn("13", str(ctx.exception))

    def test_duplicate_issue_number(self):
        issues = [
            make_issue(number=12, slice_id="SLICE-01"),
            make_issue(number=12, slice_id="SLICE-02", title_text="Graphics"),
        ]
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.build_index(issues)
        self.assertIn("issue number appears twice", str(ctx.exception))

    def test_errors_are_collected(self):
        bad_one = make_issue(number=12, slice_id="SLICE-01")
        bad_one["title"] = "Broken title"
        bad_two = make_issue(number=13, slice_id="SLICE-02",
                             title_text="Graphics")
        bad_two["state"] = "MERGED"
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.build_index([bad_one, bad_two])
        message = str(ctx.exception)
        self.assertIn("issue 12", message)
        self.assertIn("issue 13", message)

    def test_metadata_is_verbatim(self):
        depends = '"The committed specification (`docs/spec/`, `docs/design/`)"'
        block = (
            "id: SLICE-01\n"
            "title: Boot to BASIC and type a command\n"
            "status: done\n"
            f"depends_on: {depends}\n"
            "packages:\n"
            "  - id: WP-1\n"
            "    title: CPU  \n"
            "    status: done\n"
            "    requirements: [REQ-100]"
        )
        issue = make_issue(body=make_body(block))
        text = sync_slices.build_index([issue])
        self.assertIn(f"depends_on: {depends}\n", text)
        self.assertIn("    title: CPU  \n", text)


class WriteAtomicTests(unittest.TestCase):
    """The atomic write of the index file."""

    def test_write_and_no_temp_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "docs" / "plan" / "slices.yaml"
            sync_slices.write_atomic(target, "text\n")
            self.assertEqual(target.read_text(encoding="utf-8"), "text\n")
            siblings = list(target.parent.iterdir())
            self.assertEqual(siblings, [target])

    def test_overwrite_existing_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "slices.yaml"
            sync_slices.write_atomic(target, "old\n")
            sync_slices.write_atomic(target, "new\n")
            self.assertEqual(target.read_text(encoding="utf-8"), "new\n")

    def test_file_mode(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "slices.yaml"
            sync_slices.write_atomic(target, "text\n")
            self.assertEqual(os.stat(target).st_mode & 0o777, 0o644)


class CheckLocalTests(unittest.TestCase):
    """The comparison of the local index with GitHub."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.index = Path(self.tmp.name) / "slices.yaml"
        self.issues = [
            make_issue(number=12, slice_id="SLICE-01"),
            make_issue(number=11, slice_id="SLICE-02", title_text="Graphics"),
        ]
        self.expected = sync_slices.build_index(self.issues)

    def write_local(self, text):
        self.index.write_text(text, encoding="utf-8")

    def test_up_to_date(self):
        self.write_local(self.expected)
        out = io.StringIO()
        with redirect_stdout(out):
            code = sync_slices.check_local(self.expected, self.index)
        self.assertEqual(code, 0)
        self.assertIn("up to date", out.getvalue())

    def test_missing_file(self):
        with self.assertRaises(sync_slices.SyncError) as ctx:
            sync_slices.check_local(self.expected, self.index)
        self.assertIn("does not exist", str(ctx.exception))

    def test_differing_document(self):
        changed = self.expected.replace("title: Graphics", "title: Pictures")
        self.write_local(changed)
        out = io.StringIO()
        with redirect_stdout(out):
            code = sync_slices.check_local(self.expected, self.index)
        self.assertEqual(code, 1)
        self.assertIn("differs", out.getvalue())

    def test_issue_number_difference(self):
        changed = self.expected.replace("issue: 11", "issue: 99")
        self.write_local(changed)
        out = io.StringIO()
        with redirect_stdout(out):
            code = sync_slices.check_local(self.expected, self.index)
        self.assertEqual(code, 1)
        self.assertIn("issue number", out.getvalue())

    def test_slice_missing_locally(self):
        first, _, _ = self.expected.partition("---\nissue: 11\n")
        self.write_local(first)
        out = io.StringIO()
        with redirect_stdout(out):
            code = sync_slices.check_local(self.expected, self.index)
        self.assertEqual(code, 1)
        self.assertIn("the local index does not", out.getvalue())

    def test_extra_local_slice(self):
        extra = self.expected + "---\nissue: 99\nid: SLICE-13\n"
        self.write_local(extra)
        out = io.StringIO()
        with redirect_stdout(out):
            code = sync_slices.check_local(self.expected, self.index)
        self.assertEqual(code, 1)
        self.assertIn("GitHub has no issue for it", out.getvalue())

    def test_content_before_first_separator(self):
        self.write_local("junk\n" + self.expected)
        with self.assertRaises(sync_slices.SyncError):
            sync_slices.check_local(self.expected, self.index)

    def test_duplicate_local_slice(self):
        _, separator, second = self.expected.partition("---\nissue: 11\n")
        self.write_local(self.expected + separator + second)
        out = io.StringIO()
        with redirect_stdout(out):
            code = sync_slices.check_local(self.expected, self.index)
        self.assertEqual(code, 1)
        self.assertIn("twice", out.getvalue())


class MainTests(unittest.TestCase):
    """The whole run with a replaced fetch and index path."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.index = Path(self.tmp.name) / "slices.yaml"
        self.issues = [
            make_issue(number=12, slice_id="SLICE-01"),
            make_issue(number=11, slice_id="SLICE-02", title_text="Graphics"),
        ]
        self.expected = sync_slices.build_index(self.issues)

    def run_main(self, argv, issues=None):
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(
            sync_slices, "fetch_issues",
            return_value=self.issues if issues is None else issues,
        ):
            with mock.patch.object(sync_slices, "INDEX_PATH", self.index):
                with redirect_stdout(out), redirect_stderr(err):
                    code = sync_slices.main(argv)
        return code, out.getvalue(), err.getvalue()

    def test_write_mode(self):
        code, out, err = self.run_main([])
        self.assertEqual(code, 0)
        self.assertEqual(self.index.read_text(encoding="utf-8"), self.expected)
        self.assertIn("wrote", out)

    def test_write_mode_again_is_up_to_date(self):
        self.run_main([])
        code, out, err = self.run_main([])
        self.assertEqual(code, 0)
        self.assertIn("up to date", out)

    def test_check_mode_up_to_date(self):
        self.index.write_text(self.expected, encoding="utf-8")
        code, out, err = self.run_main(["--check"])
        self.assertEqual(code, 0)
        self.assertIn("up to date", out)

    def test_check_mode_out_of_date(self):
        changed = self.expected.replace("title: Graphics", "title: Pictures")
        self.index.write_text(changed, encoding="utf-8")
        code, out, err = self.run_main(["--check"])
        self.assertEqual(code, 1)
        self.assertIn("out of date", out)

    def test_check_mode_malformed_local_file(self):
        self.index.write_text("old\n", encoding="utf-8")
        code, out, err = self.run_main(["--check"])
        self.assertEqual(code, 1)
        self.assertIn("error:", err)

    def test_check_mode_missing_file(self):
        code, out, err = self.run_main(["--check"])
        self.assertEqual(code, 1)
        self.assertIn("does not exist", err)

    def test_validation_error(self):
        bad = make_issue(number=12, slice_id="SLICE-01")
        bad["title"] = "Broken"
        code, out, err = self.run_main([], issues=[bad])
        self.assertEqual(code, 1)
        self.assertIn("issue 12", err)

    def test_fetch_error(self):
        def boom():
            raise sync_slices.SyncError("gh is missing")

        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(sync_slices, "fetch_issues", side_effect=boom):
            with mock.patch.object(sync_slices, "INDEX_PATH", self.index):
                with redirect_stdout(out), redirect_stderr(err):
                    code = sync_slices.main([])
        self.assertEqual(code, 2)
        self.assertIn("error:", err.getvalue())

    def test_check_does_not_write(self):
        self.index.write_text("old\n", encoding="utf-8")
        before = self.index.read_text(encoding="utf-8")
        self.run_main(["--check"])
        after = self.index.read_text(encoding="utf-8")
        self.assertEqual(before, after)


if __name__ == "__main__":
    unittest.main()
