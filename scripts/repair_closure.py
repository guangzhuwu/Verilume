#!/usr/bin/env python3
"""Compute the repair engine boundary as a fixed point over `crate::` references.

The engine seeds are the five repair operations (`json_fix`, `csv_fix`, `json_fields`,
`repair_workshop`, `fix_journal`). Follow `crate::module` references in production code
(items under `#[cfg(test)]` are listed separately) to a fixed point. Every included module
names the first edge (file:line) that pulled it in; every library module outside the closure
is listed with its reason.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

SEEDS = ("json_fix", "csv_fix", "json_fields", "repair_workshop", "fix_journal")

# Top-level modules that stay in the application. The reason is part of the boundary record.
EXCLUDED_REASONS = {
    "ai": "interface assistant conversation; not called by repair",
    "bench_report": "benchmark report formatting; stays with the benchmark binary",
    "bindiff": "binary comparison feature; not called by repair",
    "brackets": "editor bracket matching; interface feature",
    "case": "investigation cases (`.verilume-case`) for findings; not part of repair",
    "chat_check": "chat dataset checks; separate feature",
    "columnar": "optional parquet/arrow stack; the engine does not use columnar formats",
    "correlate": "log correlation feature; not called by repair",
    "csv_chart": "chart data for the interface; not called by repair",
    "csv_diff": "table comparison feature; not called by repair",
    "csv_join": "table join feature; not called by repair",
    "csv_pivot": "pivot table feature; not called by repair",
    "csv_rows": "CSV table row shaping for compare/join/pivot; not called by repair",
    "diff": "streaming line diff feature; not called by repair",
    "duplicates": "duplicate file finder; not called by repair",
    "extract": "match extraction feature; not called by repair",
    "fields": "structured log field extraction; not called by repair",
    "folder_diff": "folder comparison feature; not called by repair",
    "gaps": "log time-gap detection; not called by repair",
    "headless": "command-line dispatch; stays in the application",
    "histogram": "log time histogram; not called by repair",
    "json_diff": "JSON structural comparison; not called by repair",
    "json_findings": "command-line wording for JSON findings; CLI output",
    "jsonq": "field query language for logs; not called by repair",
    "keydiff": "record comparison by key; not called by repair",
    "large_alloc": "global allocator policy installed by the application library",
    "log_compare": "log comparison feature; not called by repair",
    "logformat": "web/system log format parsers; not called by repair",
    "loglevel": "log severity level parsing; not called by repair",
    "logsources": "container/service log discovery; not called by repair",
    "markdown": "Markdown block reader; interface feature",
    "mcp": "MCP tool boundary; stays in the application",
    "merge": "merge logs by time; not called by repair",
    "near_dup": "near-duplicate dataset checks; not called by repair",
    "net_proxy": "application update/download proxy; not used by repair",
    "patch": "unified diff application; not called by repair",
    "patterns": "log message template grouping; not called by repair",
    "pdf": "PDF writing for printing; interface feature",
    "pipe": "shell pipeline helper; interface feature",
    "print": "printing and page cutting; interface feature",
    "proposal": "agent patch proposals kept beside the workspace; application workflow",
    "redact": "secret redaction feature; not called by repair",
    "remote": "remote HTTP/S3 range reading; not used by repair",
    "report": "shared report shape for repair/reconcile/audit; remains in the application",
    "robustness": "test-only fuzz harness spanning application modules; not part of the library",
    "s3": "S3 object reading; not used by repair",
    "setdiff": "line set difference feature; not called by repair",
    "settings_file": "application settings file; the engine takes configuration explicitly",
    "smart_alerts": "followed-log alerts; interface feature",
    "split": "document splitting feature; not called by repair",
    "sqldump": "SQL dump reader; not called by repair",
    "sqlite": "SQLite page reader; not called by repair",
    "startup": "launch timing instrumentation; application startup",
    "stats": "file statistics feature; not called by repair",
    "table_export": "CSV table export; not called by repair",
    "template": "message template feature; not called by repair",
    "trace": "OpenTelemetry trace reader; not called by repair",
    "unified": "unified diff writer; not called by repair",
    "update": "application updater; interface/network feature",
    "watch": "followed-log alerts; interface feature",
    "workspace": "folder audit report; application feature (one limits test exercises it)",
    "xml": "XML structure reader; interface/parser feature",
}


def strip_rust(text: str) -> str:
    """Blank comments and string/char literals while keeping byte offsets and newlines."""
    out = []
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            j = text.find("\n", i)
            if j == -1:
                out.extend(" " * (n - i))
                break
            out.extend(" " * (j - i) + "\n")
            i = j + 1
            continue
        if c == "/" and i + 1 < n and text[i + 1] == "*":
            depth = 1
            j = i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth += 1
                    j += 2
                elif text.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            for ch in text[i:j]:
                out.append("\n" if ch == "\n" else " ")
            i = j
            continue
        if c == "r" or (c in "b" and i + 1 < n and text[i + 1] == "r"):
            k = i + 1 if c == "r" else i + 2
            hashes = 0
            while k < n and text[k] == "#":
                hashes += 1
                k += 1
            if k < n and text[k] == '"':
                end_marker = '"' + "#" * hashes
                j = text.find(end_marker, k + 1)
                if j == -1:
                    j = n - 1
                else:
                    j += len(end_marker) - 1
                for ch in text[i : j + 1]:
                    out.append("\n" if ch == "\n" else " ")
                i = j + 1
                continue
        if c == '"':
            j = i + 1
            while j < n:
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == '"':
                    j += 1
                    break
                j += 1
            for ch in text[i:j]:
                out.append("\n" if ch == "\n" else " ")
            i = j
            continue
        if c == "'":
            if i + 2 < n and text[i + 1] == "\\":
                j = i + 2
                if j < n:
                    j += 1
                if j < n and text[j] == "'":
                    j += 1
                    for ch in text[i:j]:
                        out.append("\n" if ch == "\n" else " ")
                    i = j
                    continue
            elif i + 2 < n and text[i + 2] == "'":
                out.extend("   ")
                i += 3
                continue
        out.append(c)
        i += 1
    return "".join(out)


def _is_test_only_cfg(pred: str) -> bool:
    pred = pred.strip()
    if pred == "test":
        return True
    if pred.startswith("all(") and pred.endswith(")"):
        return re.search(r"\btest\b", pred) is not None
    return False


def _skip_item(code: str, start: int) -> int:
    """Skip one item or statement starting at `start`, returning the end offset."""
    n = len(code)
    i = start
    depths = {"(": 0, "[": 0, "{": 0}
    pairs = {")": "(", "]": "[", "}": "{"}
    saw_brace = False
    while i < n:
        c = code[i]
        if c in depths:
            depths[c] += 1
            if c == "{":
                saw_brace = True
        elif c in pairs:
            depths[pairs[c]] -= 1
            if c == "}" and depths["{"] == 0 and depths["("] == 0 and depths["["] == 0:
                j = i + 1
                while j < n and code[j].isspace():
                    j += 1
                if j < n and code[j] == ";":
                    return j + 1
                if code.startswith("else", j):
                    i = j + 4
                    continue
                return j
        elif c == ";" and all(v == 0 for v in depths.values()) and not saw_brace:
            return i + 1
        elif c == ";" and saw_brace and all(v == 0 for v in depths.values()):
            return i + 1
        i += 1
    return n


def cfg_test_spans(code: str) -> list[tuple[int, int]]:
    """Return spans of attributes plus items/statements gated by a test-only cfg."""
    spans: list[tuple[int, int]] = []
    i = 0
    n = len(code)
    while i < n:
        m = re.search(r"#\[\s*cfg\s*\(", code[i:])
        if not m:
            break
        attr_start = i + m.start()
        pos = i + m.end()
        depth = 1
        while pos < n and depth:
            if code[pos] == "(":
                depth += 1
            elif code[pos] == ")":
                depth -= 1
            pos += 1
        while pos < n and code[pos].isspace():
            pos += 1
        if pos < n and code[pos] == "]":
            pred = code[i + m.end() : pos - 1]
            if _is_test_only_cfg(pred):
                end = _skip_item(code, pos + 1)
                spans.append((attr_start, end))
                i = end
                continue
        i = pos
    return spans


def blank_spans(code: str, spans: list[tuple[int, int]]) -> str:
    chars = list(code)
    for start, end in spans:
        for k in range(start, end):
            if chars[k] != "\n":
                chars[k] = " "
    return "".join(chars)


def lib_modules(root: Path) -> list[str]:
    text = strip_rust((root / "src" / "lib.rs").read_text(encoding="utf-8"))
    return re.findall(r"(?m)^\s*(?:pub\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", text)


def module_files(root: Path, name: str) -> list[Path]:
    src = root / "src"
    files: list[Path] = []
    file = src / f"{name}.rs"
    if file.exists():
        files.append(file)
    directory = src / name
    if directory.is_dir():
        if (directory / "mod.rs").exists() or not file.exists():
            files.extend(sorted(directory.rglob("*.rs")))
    return files


def _refs_in(
    code: str, root: Path, path: Path, start: int = 0, end: int | None = None
) -> list[dict]:
    refs = []
    segment = code[start:end] if end is not None else code[start:]
    for match in re.finditer(
        r"crate\s*::\s*([A-Za-z_][A-Za-z0-9_]*)(?:\s*::\s*([A-Za-z_][A-Za-z0-9_]*))?",
        segment,
    ):
        module = match.group(1)
        item = match.group(2) or ""
        line = code.count("\n", 0, start + match.start()) + 1
        refs.append(
            {
                "module": module,
                "item": item,
                "file": path.relative_to(root).as_posix(),
                "line": line,
            }
        )
    return refs


def references(root: Path, name: str, tests: bool = False) -> list[dict]:
    refs = []
    for path in module_files(root, name):
        code = strip_rust(path.read_text(encoding="utf-8", errors="replace"))
        spans = cfg_test_spans(code)
        if tests:
            for start, end in spans:
                refs.extend(_refs_in(code, root, path, start, end))
        else:
            refs.extend(_refs_in(blank_spans(code, spans), root, path))
    return refs


def compute_closure(root: Path, seeds: tuple[str, ...]) -> tuple[list[dict], list[str]]:
    universe = lib_modules(root)
    known = set(universe)
    incoming: dict[str, dict] = {}
    queue = list(seeds)
    for seed in seeds:
        if seed not in known:
            raise SystemExit(f"seed module {seed!r} is not declared in src/lib.rs")
        incoming[seed] = {
            "module": seed,
            "pulled_in_by": "seed",
            "edge": None,
        }
    order = []
    while queue:
        name = queue.pop(0)
        if name not in order:
            order.append(name)
        for ref in references(root, name):
            target = ref["module"]
            if target not in known:
                continue
            if target not in incoming:
                incoming[target] = {
                    "module": target,
                    "pulled_in_by": name,
                    "edge": f"{ref['file']}:{ref['line']}",
                    "item": ref["item"],
                }
                queue.append(target)
    included = []
    for name in sorted(order):
        files = module_files(root, name)
        lines = sum(
            len(path.read_text(encoding="utf-8", errors="replace").splitlines())
            for path in files
        )
        entry = dict(incoming[name])
        entry["lines"] = lines
        entry["files"] = [path.relative_to(root).as_posix() for path in files]
        included.append(entry)
    excluded = [name for name in universe if name not in incoming]
    return included, excluded


def root_items(root: Path, included: list[dict]) -> dict[str, list[dict]]:
    """`crate::X` references naming items at the library root rather than modules."""
    known = set(lib_modules(root))
    found: dict[str, list[dict]] = {"production": [], "tests": []}
    for entry in included:
        for kind, tests in (("production", False), ("tests", True)):
            for ref in references(root, entry["module"], tests=tests):
                if ref["module"] not in known:
                    found[kind].append(
                        {
                            "item": ref["module"],
                            "from": entry["module"],
                            "edge": f"{ref['file']}:{ref['line']}",
                        }
                    )
    return found


def test_only_edges(root: Path, included: list[dict]) -> list[dict]:
    closure = {entry["module"] for entry in included}
    known = set(lib_modules(root))
    edges: dict[tuple[str, str], dict] = {}
    for entry in included:
        for ref in references(root, entry["module"], tests=True):
            target = ref["module"]
            if target in known and target not in closure:
                key = (entry["module"], target)
                if key not in edges:
                    edges[key] = {
                        "from": entry["module"],
                        "to": target,
                        "item": ref["item"],
                        "edge": f"{ref['file']}:{ref['line']}",
                    }
    return [edges[key] for key in sorted(edges)]


def excluded_reason(name: str) -> str:
    if name in EXCLUDED_REASONS:
        return EXCLUDED_REASONS[name]
    return "not reachable from the five repair seeds (no reference path)"


def render_markdown(root: Path, included: list[dict], excluded: list[str]) -> str:
    total_lines = sum(entry["lines"] for entry in included)
    root_refs = root_items(root, included)
    test_edges = test_only_edges(root, included)
    lines = [
        "# Repair engine boundary record",
        "",
        "Computed by `scripts/repair_closure.py` from the five repair seeds "
        "(`json_fix`, `csv_fix`, `json_fields`, `repair_workshop`, `fix_journal`), following "
        "`crate::` references in production code to a fixed point. Test-only references are "
        "listed separately below; they are resolved when the modules move.",
        "",
        f"Summary: **{len(included)} modules, {total_lines} lines** in the production closure; "
        f"{len(excluded)} library modules excluded.",
        "",
        "## Included modules",
        "",
        "| Module | Lines | Pulled in by | Edge |",
        "| --- | ---: | --- | --- |",
    ]
    for entry in included:
        item = f"::{entry['item']}" if entry.get("item") else ""
        pulled = entry["pulled_in_by"] + item if entry["edge"] else "seed"
        edge = entry["edge"] or "—"
        lines.append(
            f"| `{entry['module']}` | {entry['lines']} | {pulled} | `{edge}` |"
        )
    lines += [
        "",
        "## Library-root items referenced",
        "",
        "These are `crate::X` references to items declared directly in `src/lib.rs`, not to "
        "modules. They move into the engine crate as internals (or are re-exported by the "
        "application for its own modules).",
        "",
        "| Item | Used in production | Used in tests | First edge |",
        "| --- | --- | --- | --- |",
    ]
    items = sorted(
        {ref["item"] for ref in root_refs["production"] + root_refs["tests"]}
    )
    for item in items:
        prod = any(ref["item"] == item for ref in root_refs["production"])
        test = any(ref["item"] == item for ref in root_refs["tests"])
        first = next(
            (
                ref["edge"]
                for ref in root_refs["production"] + root_refs["tests"]
                if ref["item"] == item
            ),
            "—",
        )
        lines.append(
            f"| `{item}` | {'yes' if prod else 'no'} | {'yes' if test else 'no'} | `{first}` |"
        )
    lines += [
        "",
        "## Test-only edges to modules outside the closure",
        "",
        "Unit tests inside closure modules that reach a module left in the application. "
        "They do not put the target in the production boundary; the test is either given a "
        "local helper or kept as an application wiring test.",
        "",
        "| From | To | Symbol | Edge |",
        "| --- | --- | --- | --- |",
    ]
    for edge in test_edges:
        item = edge["item"] or "—"
        lines.append(
            f"| `{edge['from']}` | `{edge['to']}` | `{item}` | `{edge['edge']}` |"
        )
    if not test_edges:
        lines.append("| — | — | — | — |")
    lines += [
        "",
        "## Excluded library modules",
        "",
        "| Module | Reason |",
        "| --- | --- |",
    ]
    for name in excluded:
        lines.append(f"| `{name}` | {excluded_reason(name)} |")
    lines += [
        "",
        "## Binary-only modules (never part of the library closure)",
        "",
        "`app`, `view`, `self_test`, `menus`, `bench_ui`, `open_docs`, `startup_notify`, "
        "`instance` and the four binaries stay in the application package.",
        "",
    ]
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("--seeds", default=",".join(SEEDS))
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--write", type=Path)
    args = parser.parse_args(argv)
    seeds = tuple(item.strip() for item in args.seeds.split(",") if item.strip())
    included, excluded = compute_closure(args.root, seeds)
    if args.json:
        print(
            json.dumps(
                {
                    "seeds": list(seeds),
                    "included": included,
                    "excluded": excluded,
                    "root_items": root_items(args.root, included),
                    "test_only_edges": test_only_edges(args.root, included),
                },
                indent=2,
            )
        )
    else:
        output = render_markdown(args.root, included, excluded)
        if args.write:
            args.write.parent.mkdir(parents=True, exist_ok=True)
            args.write.write_text(output, encoding="utf-8")
        else:
            print(output)
    return 0


if __name__ == "__main__":
    sys.exit(main())
