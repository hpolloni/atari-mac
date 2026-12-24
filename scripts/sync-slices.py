#!/usr/bin/env python3
"""Write the offline slice index `docs/plan/slices.yaml` from GitHub issues.

GitHub holds the slice plans. Every issue with the `slice` label ends with a
`## Slice metadata` section. This section holds a fenced `yaml` block with the
slice ID, the title, the status, the dependencies and the work packages.

The script reads all issues with `gh issue list`, checks the data, and writes
one YAML document per slice. The documents are in slice ID order. Each document
starts with a `---` line, then the issue number, then the metadata block from
the issue, unchanged.

Usage:

    python3 scripts/sync-slices.py            # write the index
    python3 scripts/sync-slices.py --check    # compare the index with GitHub, change nothing

The script needs the GitHub CLI (`gh`) and a logged-in account. It uses only
the Python standard library. Do not edit the index file by hand.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = "hpolloni/atari-mac"
ISSUE_LIMIT = 1000
ROOT = Path(__file__).resolve().parent.parent
INDEX_PATH = ROOT / "docs" / "plan" / "slices.yaml"

METADATA_HEADING = "## Slice metadata"
STATUSES = ("planned", "in-progress", "done")
REQUIRED_FIELDS = ("id", "title", "status", "depends_on", "packages")
PACKAGE_FIELDS = ("title", "status", "requirements")

HEADING_RE = re.compile(r"^##\s+Slice metadata\s*$")
ANY_HEADING_RE = re.compile(r"^#{1,6}\s")
OPEN_FENCE_RE = re.compile(r"^\s*```yaml\s*$")
CLOSE_FENCE_RE = re.compile(r"^\s*```\s*$")
KEY_LINE_RE = re.compile(r"^([A-Za-z_][A-Za-z0-9_-]*):[ \t]*(.*)$")
ISSUE_TITLE_RE = re.compile(r"^SLICE-(\d{2}):\s*(.+?)\s*$")
SLICE_ID_RE = re.compile(r"^SLICE-(\d{2})$")
WORK_PACKAGE_ID_RE = re.compile(r"^WP-\d+$")
REQ_ID_RE = re.compile(r"^REQ-\d{3}$")
PACKAGE_ITEM_RE = re.compile(r"^(\s*)- id:[ \t]*(\S+)[ \t]*$")
PACKAGE_FIELD_RE = re.compile(r"^(\s+)([A-Za-z_][A-Za-z0-9_-]*):[ \t]*(.*)$")
LOCAL_ID_RE = re.compile(r"^id:[ \t]*(\S+)")


class SyncError(Exception):
    """The input data is wrong, or the operation cannot finish."""


def display_path(path: Path) -> str:
    """Return the path relative to the repository root when possible."""
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)


def fetch_issues() -> list[dict]:
    """Read all issues with the `slice` label from GitHub."""
    command = [
        "gh", "issue", "list",
        "--state", "all",
        "--label", "slice",
        "--repo", REPO,
        "--json", "number,title,state,body",
        "--limit", str(ISSUE_LIMIT),
    ]
    try:
        result = subprocess.run(command, capture_output=True, text=True)
    except FileNotFoundError:
        raise SyncError("the GitHub CLI `gh` is not installed or not in PATH")
    except OSError as exc:
        raise SyncError(f"the command `gh` could not run: {exc}")
    if result.returncode != 0:
        detail = result.stderr.strip() or result.stdout.strip() or "no error message"
        raise SyncError(
            f"`gh issue list` failed with exit code {result.returncode}: {detail}"
        )
    try:
        issues = json.loads(result.stdout)
    except json.JSONDecodeError as exc:
        raise SyncError(f"`gh issue list` returned no valid JSON: {exc}")
    if not isinstance(issues, list):
        raise SyncError("`gh issue list` returned a JSON value that is not a list")
    if len(issues) >= ISSUE_LIMIT:
        raise SyncError(
            f"the issue list reached the limit of {ISSUE_LIMIT} issues; "
            "the results can be incomplete"
        )
    return issues


def extract_metadata_block(body: str, issue_number: int) -> str:
    """Return the fenced YAML block of the last metadata section of one issue."""
    lines = body.splitlines()
    headings = [i for i, line in enumerate(lines) if HEADING_RE.match(line)]
    if not headings:
        raise SyncError(
            f"issue {issue_number}: no `{METADATA_HEADING}` section found"
        )
    pos = headings[-1] + 1
    while pos < len(lines) and not lines[pos].strip():
        pos += 1
    if pos >= len(lines):
        raise SyncError(
            f"issue {issue_number}: the `{METADATA_HEADING}` section has no content"
        )
    line = lines[pos]
    if ANY_HEADING_RE.match(line):
        raise SyncError(
            f"issue {issue_number}: another heading follows `{METADATA_HEADING}`"
        )
    if not OPEN_FENCE_RE.match(line):
        raise SyncError(
            f"issue {issue_number}: the section must contain a fenced ```yaml block"
        )
    pos += 1
    content: list[str] = []
    close_pos = None
    while pos < len(lines):
        if CLOSE_FENCE_RE.match(lines[pos]):
            close_pos = pos
            break
        content.append(lines[pos])
        pos += 1
    if close_pos is None:
        raise SyncError(
            f"issue {issue_number}: the metadata fence is not closed"
        )
    if any(lines[i].strip() for i in range(close_pos + 1, len(lines))):
        raise SyncError(
            f"issue {issue_number}: content follows the metadata block; "
            "the section must be the last section of the issue"
        )
    while content and not content[0].strip():
        content.pop(0)
    while content and not content[-1].strip():
        content.pop()
    if not content:
        raise SyncError(f"issue {issue_number}: the metadata block is empty")
    return "\n".join(content)


def unquote(value: str) -> str:
    """Remove one pair of matching quotes from a YAML scalar."""
    if len(value) >= 2 and value[0] == value[-1] and value[0] in ("'", '"'):
        return value[1:-1]
    return value


def validate_packages(lines: list[str], issue_number: int) -> None:
    """Check the `packages:` block. Raise SyncError when the data is wrong."""
    header = KEY_LINE_RE.match(lines[0])
    if header is None:
        raise SyncError(f"issue {issue_number}: the packages block has no header")
    value = header.group(2).strip()
    if value:
        raise SyncError(
            f"issue {issue_number}: the field `packages` must be a list of "
            f"work packages; remove the value {value!r}"
        )
    items: list[dict] = []
    current: dict | None = None
    for line in lines[1:]:
        match = PACKAGE_ITEM_RE.match(line)
        if match:
            current = {"id": match.group(2), "fields": {}}
            items.append(current)
            continue
        match = PACKAGE_FIELD_RE.match(line)
        if match and current is not None:
            name, field_value = match.group(2), match.group(3).strip()
            if name in current["fields"]:
                raise SyncError(
                    f"issue {issue_number}: the field `{name}` appears twice "
                    f"in work package {current['id']}"
                )
            current["fields"][name] = field_value
            continue
        if line[:1] not in (" ", "\t"):
            key_match = KEY_LINE_RE.match(line)
            if key_match:
                raise SyncError(
                    f"issue {issue_number}: the field `{key_match.group(1)}` "
                    "follows the packages block"
                )
            raise SyncError(
                f"issue {issue_number}: unexpected line {line!r} in the packages block"
            )
        if current is None:
            raise SyncError(
                f"issue {issue_number}: unexpected indented line {line!r} "
                "before the first work package"
            )
        raise SyncError(
            f"issue {issue_number}: unexpected line {line!r} in the packages block"
        )
    if not items:
        raise SyncError(f"issue {issue_number}: the slice has no work packages")
    for item in items:
        package_id = item["id"]
        if not WORK_PACKAGE_ID_RE.match(package_id):
            raise SyncError(
                f"issue {issue_number}: the work package id {package_id!r} "
                "does not match `WP-N`"
            )
        missing = [name for name in PACKAGE_FIELDS if name not in item["fields"]]
        if missing:
            raise SyncError(
                f"issue {issue_number}: the work package {package_id} misses "
                f"the field(s) {', '.join(missing)}"
            )
        unknown = sorted(set(item["fields"]) - set(PACKAGE_FIELDS))
        if unknown:
            raise SyncError(
                f"issue {issue_number}: the work package {package_id} has the "
                f"unknown field(s) {', '.join(unknown)}"
            )
        status = unquote(item["fields"]["status"])
        if status not in STATUSES:
            raise SyncError(
                f"issue {issue_number}: the work package {package_id} has the "
                f"status {status!r}, which is not one of {', '.join(STATUSES)}"
            )
        validate_requirements(item["fields"]["requirements"], package_id, issue_number)


def validate_requirements(value: str, package_id: str, issue_number: int) -> None:
    """Check the requirements list of one work package."""
    if not (value.startswith("[") and value.endswith("]")):
        raise SyncError(
            f"issue {issue_number}: the requirements of {package_id} must be a "
            "flow list like [REQ-100, REQ-101]"
        )
    seen: set[str] = set()
    for token in (part.strip() for part in value[1:-1].split(",")):
        if not token:
            continue
        if not REQ_ID_RE.match(token):
            raise SyncError(
                f"issue {issue_number}: {package_id} has the requirement "
                f"{token!r}, which does not match `REQ-NNN`; name each ID, "
                "no ranges"
            )
        if token in seen:
            raise SyncError(
                f"issue {issue_number}: {package_id} lists the requirement "
                f"{token} twice"
            )
        seen.add(token)


def parse_fields(block: str, issue_number: int) -> dict[str, str]:
    """Check the top-level fields of one metadata block. Return the values."""
    lines = block.split("\n")
    fields: dict[str, str] = {}
    seen: set[str] = set()
    packages_lines: list[str] | None = None
    for i, line in enumerate(lines):
        if line[:1] in (" ", "\t"):
            raise SyncError(
                f"issue {issue_number}: unexpected indented line {line!r} "
                "outside the packages block"
            )
        match = KEY_LINE_RE.match(line)
        if match is None:
            raise SyncError(f"issue {issue_number}: unexpected line {line!r}")
        name, value = match.group(1), match.group(2).strip()
        if name in seen:
            raise SyncError(f"issue {issue_number}: the field `{name}` appears twice")
        seen.add(name)
        if name == "packages":
            packages_lines = lines[i:]
            break
        fields[name] = value
    unknown = sorted(seen - set(REQUIRED_FIELDS))
    if unknown:
        raise SyncError(
            f"issue {issue_number}: the metadata block has the unknown field(s) "
            f"{', '.join(unknown)}; allowed fields: {', '.join(REQUIRED_FIELDS)}"
        )
    missing = [name for name in REQUIRED_FIELDS if name not in seen]
    if missing:
        raise SyncError(
            f"issue {issue_number}: the metadata block misses the field(s) "
            f"{', '.join(missing)}"
        )
    validate_packages(packages_lines, issue_number)
    return fields


def parse_issue(issue: dict) -> dict:
    """Check one issue. Return its number, slice ID, status and metadata block."""
    number = issue.get("number")
    if not isinstance(number, int) or isinstance(number, bool) or number <= 0:
        raise SyncError(
            f"issue {number!r}: the issue number is not a positive integer"
        )
    title = issue.get("title") or ""
    state = (issue.get("state") or "").upper()
    if state not in ("OPEN", "CLOSED"):
        raise SyncError(
            f"issue {number}: the state {state!r} is not OPEN or CLOSED"
        )
    title_match = ISSUE_TITLE_RE.match(title)
    if title_match is None:
        raise SyncError(
            f"issue {number}: the title {title!r} does not match "
            "`SLICE-NN: title`"
        )
    title_slice, title_text = title_match.group(1), title_match.group(2)
    block = extract_metadata_block(issue.get("body") or "", number)
    fields = parse_fields(block, number)
    slice_id = unquote(fields["id"])
    id_match = SLICE_ID_RE.match(slice_id)
    if id_match is None:
        raise SyncError(
            f"issue {number}: the field `id` {fields['id']!r} does not match "
            "`SLICE-NN`"
        )
    if id_match.group(1) != title_slice:
        raise SyncError(
            f"issue {number}: the field `id` {slice_id} does not match the "
            f"slice in the title {title!r}"
        )
    meta_title = unquote(fields["title"])
    if meta_title != title_text:
        raise SyncError(
            f"issue {number}: the field `title` {meta_title!r} does not match "
            f"the title in the issue title {title_text!r}"
        )
    status = unquote(fields["status"])
    if status not in STATUSES:
        raise SyncError(
            f"issue {number}: the field `status` {status!r} is not one of "
            f"{', '.join(STATUSES)}"
        )
    if (state == "CLOSED") != (status == "done"):
        raise SyncError(
            f"issue {number}: the state {state} does not match the status "
            f"{status}; close the issue when the status is done"
        )
    if not unquote(fields["depends_on"]):
        raise SyncError(f"issue {number}: the field `depends_on` is empty")
    return {
        "number": number,
        "slice_id": slice_id,
        "order": int(title_slice),
        "status": status,
        "state": state,
        "block": block,
    }


def build_index(issues: list[dict]) -> str:
    """Check all issues and return the text of the index. Raise on any error."""
    if not issues:
        raise SyncError("GitHub returned no issues with the `slice` label")
    errors: list[str] = []
    parsed: list[dict] = []
    seen_slices: dict[str, int] = {}
    seen_numbers: dict[int, str] = {}
    for issue in issues:
        try:
            record = parse_issue(issue)
        except SyncError as exc:
            errors.append(str(exc))
            continue
        number = record["number"]
        slice_id = record["slice_id"]
        if number in seen_numbers:
            errors.append(
                f"issue {number}: the issue number appears twice "
                f"(issues {seen_numbers[number]} and {number})"
            )
            continue
        seen_numbers[number] = slice_id
        if slice_id in seen_slices:
            errors.append(
                f"issue {number}: the slice id {slice_id} appears twice "
                f"(issues {seen_slices[slice_id]} and {number})"
            )
            continue
        seen_slices[slice_id] = number
        parsed.append(record)
    if errors:
        raise SyncError("\n".join(errors))
    parsed.sort(key=lambda record: record["order"])
    documents = [
        f"---\nissue: {record['number']}\n{record['block']}\n"
        for record in parsed
    ]
    return "".join(documents)


def split_documents(text: str) -> list[str]:
    """Split index text at the `---` lines. Return one string per document."""
    documents: list[list[str]] = []
    current: list[str] | None = None
    for line in text.splitlines():
        if line == "---":
            if current is not None:
                documents.append(current)
            current = []
            continue
        if current is None:
            if line.strip():
                raise SyncError(
                    "the index has content before the first `---` line"
                )
            continue
        current.append(line)
    if current is not None:
        documents.append(current)
    result: list[str] = []
    for doc in documents:
        while doc and not doc[-1].strip():
            doc.pop()
        result.append("\n".join(doc) + "\n")
    return result


def document_slice_id(document: str) -> str | None:
    """Return the slice ID of one local document, or None when it has no ID."""
    for line in document.split("\n"):
        match = LOCAL_ID_RE.match(line)
        if match:
            return match.group(1)
    return None


def compare_documents(expected_text: str, local_text: str) -> list[str]:
    """Return one message per difference between the expected and local index."""
    expected_docs = {}
    for doc in split_documents(expected_text):
        slice_id = document_slice_id(doc)
        if slice_id is not None:
            expected_docs[slice_id] = doc
    local_docs: dict[str, str] = {}
    problems: list[str] = []
    for doc in split_documents(local_text):
        slice_id = document_slice_id(doc)
        if slice_id is None:
            problems.append("a document in the local index has no `id` field")
            continue
        if slice_id in local_docs:
            problems.append(f"the local index has the slice {slice_id} twice")
            continue
        local_docs[slice_id] = doc
    for slice_id in sorted(expected_docs):
        if slice_id not in local_docs:
            problems.append(
                f"GitHub has the slice {slice_id}; the local index does not"
            )
            continue
        local_doc = local_docs[slice_id]
        expected_doc = expected_docs[slice_id]
        if local_doc == expected_doc:
            continue
        local_lines = local_doc.split("\n")
        expected_lines = expected_doc.split("\n")
        local_issue = next((l for l in local_lines if l.startswith("issue:")), "")
        expected_issue = next(
            (l for l in expected_lines if l.startswith("issue:")), ""
        )
        local_rest = [l for l in local_lines if not l.startswith("issue:")]
        expected_rest = [l for l in expected_lines if not l.startswith("issue:")]
        if local_rest == expected_rest and local_issue != expected_issue:
            problems.append(
                f"the slice {slice_id} has the issue number {local_issue} in "
                f"the local index and {expected_issue} on GitHub"
            )
        else:
            problems.append(
                f"the document of the slice {slice_id} differs from GitHub"
            )
    for slice_id in sorted(local_docs):
        if slice_id not in expected_docs:
            problems.append(
                f"the local index has the slice {slice_id}; GitHub has no "
                "issue for it"
            )
    return problems


def check_local(expected_text: str, index_path: Path) -> int:
    """Compare the local index with the expected text. Change nothing."""
    if not index_path.exists():
        raise SyncError(
            f"the index file {display_path(index_path)} does not exist; "
            "run the script without --check to write it"
        )
    local_text = index_path.read_text(encoding="utf-8")
    if local_text == expected_text:
        count = len(split_documents(expected_text))
        print(f"the index is up to date ({count} slices)")
        return 0
    problems = compare_documents(expected_text, local_text)
    for problem in problems:
        print(problem)
    print(
        "the local index is out of date; "
        "run the script without --check to update it"
    )
    return 1


def write_atomic(path: Path, text: str) -> None:
    """Write the text to the path in one step. Readers see the old or new file."""
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(
        dir=path.parent, prefix=path.name + ".", suffix=".tmp"
    )
    try:
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.chmod(tmp_name, 0o644)
        os.replace(tmp_name, path)
    except OSError:
        try:
            os.unlink(tmp_name)
        except OSError:
            pass
        raise


def write_index(text: str, index_path: Path) -> int:
    """Write the index when it differs from the local file. Return the code."""
    count = len(split_documents(text))
    if index_path.exists() and index_path.read_text(encoding="utf-8") == text:
        print(f"{display_path(index_path)} is up to date ({count} slices)")
        return 0
    write_atomic(index_path, text)
    print(f"wrote {display_path(index_path)} ({count} slices)")
    return 0


def main(argv: list[str] | None = None) -> int:
    """Run the sync. Return the exit code."""
    parser = argparse.ArgumentParser(
        prog="sync-slices.py",
        description=(
            "Write the offline slice index docs/plan/slices.yaml from "
            "GitHub issues."
        ),
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="compare the local index with GitHub and make no changes",
    )
    args = parser.parse_args(argv)
    try:
        issues = fetch_issues()
    except SyncError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    try:
        expected = build_index(issues)
    except SyncError as exc:
        print(str(exc), file=sys.stderr)
        return 1
    try:
        if args.check:
            return check_local(expected, INDEX_PATH)
        return write_index(expected, INDEX_PATH)
    except SyncError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    except OSError as exc:
        print(f"error: could not write {display_path(INDEX_PATH)}: {exc}",
              file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
