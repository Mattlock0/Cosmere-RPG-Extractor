#!/usr/bin/env python3
"""Clean selected text and convert numeric strings in statblock YAML files.

Only values under ``attributes``, ``defenses``, ``physical_skills``,
``cognitive_skills``, and ``spiritual_skills`` are converted. Numeric
conversion and each character replacement are attempted independently.

Requires PyYAML (``python -m pip install pyyaml``).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path
from typing import Any

try:
    import yaml
except ImportError:
    print("PyYAML is required. Install it with: python -m pip install pyyaml", file=sys.stderr)
    raise SystemExit(1)


STATBLOCKS_DIR = Path(__file__).resolve().parent.parent / "statblocks"
TARGET_SECTIONS = {
    "attributes",
    "defenses",
    "physical_skills",
    "cognitive_skills",
    "spiritual_skills",
}
INTEGER_PATTERN = re.compile(r"[+-]?\d+\Z")


def _convert_mapping_values(value: Any, location: str) -> tuple[Any, bool, str | None]:
    """Convert string values in a section mapping or list of skill mappings."""
    changed = False
    def convert_scalar(scalar: Any, path: str) -> tuple[Any, str | None]:
        if not isinstance(scalar, str):
            return scalar, None
        stripped = scalar.strip()
        stripped = stripped.replace("*", "")
        if not INTEGER_PATTERN.fullmatch(stripped):
            return scalar, f"{path} has non-integer value {scalar!r}"
        return int(stripped), None

    if value is None:
        return value, changed, None

    if isinstance(value, dict):
        converted = {}
        for key, scalar in value.items():
            new_scalar, error = convert_scalar(scalar, f"{location}.{key}")
            if error:
                return value, False, error
            changed |= new_scalar != scalar or type(new_scalar) is not type(scalar)
            converted[key] = new_scalar
        return converted, changed, None

    if isinstance(value, list):
        converted_items = []
        for index, item in enumerate(value):
            if not isinstance(item, dict):
                return value, False, f"{location}[{index}] is not a skill mapping"
            converted_item = {}
            for key, scalar in item.items():
                new_scalar, error = convert_scalar(scalar, f"{location}[{index}].{key}")
                if error:
                    return value, False, error
                changed |= new_scalar != scalar or type(new_scalar) is not type(scalar)
                converted_item[key] = new_scalar
            converted_items.append(converted_item)
        return converted_items, changed, None

    return value, False, f"{location} is neither a mapping nor a skill list"


def convert_statblock(data: Any) -> tuple[bool, str | None]:
    """Convert target values in parsed data; return change status and error."""
    if not isinstance(data, dict):
        return False, "document root is not a mapping"

    changed = False
    for section in TARGET_SECTIONS:
        if section not in data:
            continue
        converted, section_changed, error = _convert_mapping_values(data[section], section)
        if error:
            return False, error
        data[section] = converted
        changed |= section_changed
    return changed, None


def process_file(path: Path) -> list[str]:
    """Attempt each applicable cleanup and return failures for attempted edits."""
    try:
        original = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as exc:
        return [f"could not read file: {exc}"]

    updated = original
    successes = 0
    failures: list[str] = []
    attempted: set[str] = set()

    try:
        data = yaml.safe_load(original)
        _, error = convert_statblock(data)
    except yaml.YAMLError as exc:
        error = f"could not parse YAML ({exc})"

    if error:
        # Conversion applies only to the requested sections. Malformed YAML
        # prevents determining their values, so report it when sections exist.
        if any(re.search(rf"(?m)^{re.escape(section)}:", original) for section in TARGET_SECTIONS):
            attempted.add("integer conversion")
            failures.append(f"integer conversion: {error}")
    else:
        converted_text = convert_target_scalars_in_text(updated)
        if converted_text != updated:
            attempted.add("integer conversion")
            updated = converted_text
            successes += 1

    skill_entries = normalize_split_skill_entries(updated)
    if skill_entries != updated:
        attempted.add("split skill entry normalization")
        updated = skill_entries
        successes += 1

    for edit_name, old, new in (
        (r"literal \n sequences", "\\n", ""),
        ("nonbreaking spaces", "\u00a0", " "),
        ("curly apostrophes", "\u2019", "'"),
    ):
        if old in updated:
            attempted.add(edit_name)
            updated = updated.replace(old, new)
            successes += 1

    if updated == original:
        return failures if attempted else []

    try:
        path.write_text(updated, encoding="utf-8", newline="")
    except OSError as exc:
        failures.append(f"could not save file: {exc}")
        return failures
    print(f"Updated {path.name} ({successes} edit types)")
    return failures


def convert_target_scalars_in_text(text: str) -> str:
    """Remove quotes from integer scalars in target YAML sections only."""
    lines = text.splitlines(keepends=True)
    section: str | None = None
    output: list[str] = []

    for line in lines:
        top_level = re.match(r"^([A-Za-z_][A-Za-z0-9_]*):(?:\s|$)", line)
        if top_level:
            section = top_level.group(1) if top_level.group(1) in TARGET_SECTIONS else None

        if section is not None:
            # Handle quoted and unquoted integer scalars in target sections.
            # Preserve indentation, trailing comments, and line endings.
            line = re.sub(
                r"(?P<prefix>:\s*)(?P<quote>['\"]?)(?P<number>[+-]?\**\d+\**)(?P=quote)(?P<suffix>\s*(?:#.*)?(?:\r?\n)?)$",
                lambda match: f"{match.group('prefix')}{match.group('number').replace('*', '')}{match.group('suffix')}",
                line,
            )
        output.append(line)
    return "".join(output)


def normalize_split_skill_entries(text: str) -> str:
    """Normalize `- ? "Skill"` plus an indented `: value` into one entry."""
    pattern = re.compile(
        r'(?m)^(?P<indent>\s*)-\s*\?\s*["\'](?P<name>[^"\'\r\n]+)["\']\s*\r?\n'
        r'(?P=indent)\s+:\s*(?P<value>[^\r\n]+)$'
    )
    return pattern.sub(lambda m: f"{m.group('indent')}- {m.group('name')}: {m.group('value')}", text)


def main() -> int:
    if not STATBLOCKS_DIR.is_dir():
        print(f"Statblocks directory not found: {STATBLOCKS_DIR}", file=sys.stderr)
        return 1

    files = sorted(STATBLOCKS_DIR.glob("*.yaml"))
    failures_by_file: dict[str, list[str]] = {}
    for path in files:
        failures = process_file(path)
        if failures:
            failures_by_file[str(path.resolve())] = failures
    if not files:
        print(f"No YAML statblocks found in {STATBLOCKS_DIR}")

    if failures_by_file:
        print("\nCleanup summary: edits that failed")
        for filepath, failures in failures_by_file.items():
            print(f"- {filepath}")
            for failure in failures:
                print(f"  - {failure}")
    else:
        print("\nCleanup summary: all requested edits were applied where applicable.")
    has_io_failure = any(
        "could not read file" in item or "could not save file" in item
        for failures in failures_by_file.values()
        for item in failures
    )
    return 1 if has_io_failure else 0


if __name__ == "__main__":
    raise SystemExit(main())
