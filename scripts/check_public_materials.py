#!/usr/bin/env python3
"""Scan the public materials for wording that belongs to private plans or another edition.

The list is deliberately small and phrase-shaped so source code, competitor names and operating
system names in the public docs are not mistaken for a leak. Run it from anywhere:

    python3 scripts/check_public_materials.py

Pass --self-test to plant one line for every rule and check the scanner still catches it, alongside
clean text that mentions such names and ordinary words.
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

PUBLIC_FILES = (
    "README.md",
    "README.zh.md",
    "FEATURES.md",
    "USAGE.md",
    "CHANGELOG.md",
    "FORMATS.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "DISTRIBUTION.md",
    "BENCHMARKS.md",
    "PLAN.md",
    "prompt.md",
)
DOC_SUFFIXES = {".html", ".css", ".xml", ".json", ".webmanifest", ".txt", ".svg", ".md"}


@dataclass(frozen=True)
class Rule:
    name: str
    pattern: re.Pattern[str]
    sample: str


def rule(name: str, expression: str, sample: str, ignore_case: bool = True) -> Rule:
    flags = re.IGNORECASE if ignore_case else 0
    return Rule(name, re.compile(expression, flags), sample)


RULES = [
    rule(
        "commercial",
        r"\bcommercial(?:ly|\s+(?:edition|editions|version|versions|plan|plans|"
        r"license|licenses|licence|licences))?\b",
        "A commercial edition will follow later.",
    ),
    rule(
        "private-edition",
        r"\b(?:pro|paid|premium|business|enterprise|team)\s+"
        r"(?:edition|editions|version|versions|plan|plans|license|licenses|licence|licences|"
        r"tier|tiers|build|builds|subscription|subscriptions|feature|features|account|accounts|"
        r"users?)\b",
        "The Pro edition adds team dashboards.",
    ),
    rule("named-pro", r"\bverilume\s+pro\b", "Verilume Pro is planned."),
    rule(
        "pricing",
        r"\b(?:pricing|price\s+list|paywall|upsell|freemium|lifetime\s+licen[cs]e)\b",
        "See the pricing page for the new tiers.",
    ),
    rule(
        "monetization",
        r"\b(?:monetiz(?:e|es|ed|ing|ation|ations)|subscriptions?)\b",
        "A monthly subscription unlocks it.",
    ),
    rule(
        "planning",
        r"\b(?:roadmap|internal\s+(?:plan|planning|roadmap|use\s+only)|"
        r"phase\s+[0-3]|do\s+not\s+distribute)\b",
        "See the internal planning notes before release.",
    ),
    rule(
        "chinese-boundary",
        (
            r"商业版|商业版本|专业版|专业版本|收费|付费版|付费墙|订阅|买断|定价|变现|"
            r"盈利模式|盈利|内部规划|内部计划|内部文档|路线图|商业计划|商业模式|"
            r"收费墙|Pro\s*版"
        ),
        "商业版将在后续推出。",
    ),
    rule(
        "task-code",
        (
            r"(?<![A-Za-z0-9])(?:P[0-3]-\d+[a-z]?|T-\d+[a-z]?|REL-\d+|ED-\d+|WS-\d+|"
            r"AR-\d+|MC-\d+|DS-\d+|OC-\d+)(?![A-Za-z0-9])"
        ),
        "See T-7 for the ledger browser.",
        False,
    ),
]


@dataclass(frozen=True)
class Finding:
    path: str
    line: int
    column: int
    rule: str
    snippet: str


def public_files(root: Path) -> list[Path]:
    files: list[Path] = []
    for name in PUBLIC_FILES:
        path = root / name
        if path.is_file():
            files.append(path)
    scripts = root / "scripts"
    if scripts.is_dir():
        for name in ("build-site.py",):
            path = scripts / name
            if path.is_file():
                files.append(path)
        files.extend(path for path in sorted(scripts.glob("site_*.py")) if path.is_file())
    docs = root / "docs"
    if docs.is_dir():
        for path in sorted(docs.rglob("*")):
            if path.is_file() and path.suffix.lower() in DOC_SUFFIXES:
                files.append(path)
    github = root / ".github"
    templates = github / "ISSUE_TEMPLATE"
    if templates.is_dir():
        files.extend(path for path in sorted(templates.glob("*.yml")) if path.is_file())
    pull_request = github / "pull_request_template.md"
    if pull_request.is_file():
        files.append(pull_request)
    unique = {path.relative_to(root).as_posix(): path for path in files}
    return [unique[name] for name in sorted(unique)]


def snippet(line: str, start: int, end: int, width: int = 160) -> str:
    left = max(0, start - width // 2)
    right = min(len(line), end + width // 2)
    text = line[left:right].strip()
    if left > 0:
        text = "…" + text
    if right < len(line):
        text = text + "…"
    return text


def scan_text(text: str, relative: str) -> list[Finding]:
    findings: list[Finding] = []
    for number, line in enumerate(text.splitlines(), 1):
        for entry in RULES:
            match = entry.pattern.search(line)
            if match:
                findings.append(
                    Finding(
                        relative,
                        number,
                        match.start() + 1,
                        entry.name,
                        snippet(line, match.start(), match.end()),
                    )
                )
    return findings


def scan_root(root: Path) -> tuple[int, list[Finding]]:
    files = public_files(root)
    findings: list[Finding] = []
    for path in files:
        text = path.read_text(encoding="utf-8", errors="replace")
        findings.extend(scan_text(text, path.relative_to(root).as_posix()))
    return len(files), findings


def write_tree(root: Path, files: dict[str, str]) -> None:
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def self_test() -> int:
    clean = {
        "README.md": (
            "Verilume is a free, open-source editor. EditPad Pro's keys and Windows 11 Pro are\n"
            "mentioned by name, a frame is paid to line up, and every plan is shown first.\n"
        ),
        "README.zh.md": "Verilume 是免费开源编辑器，计划先显示再执行。\n",
        "docs/index.html": "<html><body>kostenlos und quelloffen, freiwillig</body></html>\n",
        "docs/img/logo.svg": "<svg><text>Verilume</text></svg>\n",
        "scripts/build-site.py": "VERSION = '0.27.0'\n",
        "scripts/site_zh.py": "TEXT = '免费开源'\n",
        ".github/ISSUE_TEMPLATE/bug_report.yml": "name: Bug report\n",
        ".github/pull_request_template.md": "## Checklist\n",
    }
    with tempfile.TemporaryDirectory() as scratch:
        root = Path(scratch)
        write_tree(root, clean)
        count, findings = scan_root(root)
        if findings:
            print(f"self-test: clean tree was flagged: {findings[0]}", file=sys.stderr)
            return 1
        if count != len(clean):
            print(f"self-test: scanned {count} files, expected {len(clean)}", file=sys.stderr)
            return 1
        planted = root / "README.md"
        original = planted.read_text(encoding="utf-8")
        for entry in RULES:
            planted.write_text(f"{original}\n{entry.sample}\n", encoding="utf-8")
            _, findings = scan_root(root)
            if not any(finding.rule == entry.name for finding in findings):
                print(f"self-test: rule {entry.name!r} missed its planted line", file=sys.stderr)
                return 1
        # The task-code rule is case-sensitive: a lower-case word in a URL or a normal sentence must
        # stay clean.
        planted.write_text(
            f"{original}\nissue t-7 and oc-5 are words, not task codes.\n", encoding="utf-8"
        )
        _, findings = scan_root(root)
        if findings:
            print(f"self-test: lower-case codes were flagged: {findings[0]}", file=sys.stderr)
            return 1
    print(f"self-test: {len(RULES)} rules catch planted lines; clean text passes")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Scan public materials for private-plan wording.")
    parser.add_argument("--root", type=Path, default=ROOT, help="repository root to scan")
    parser.add_argument(
        "--self-test", action="store_true", help="prove every rule catches planted text"
    )
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    root = args.root.resolve()
    count, findings = scan_root(root)
    if not count:
        print("no public materials found", file=sys.stderr)
        return 2
    for finding in findings:
        print(
            f"{finding.path}:{finding.line}:{finding.column}: "
            f"[{finding.rule}] {finding.snippet}"
        )
    if findings:
        print(f"{len(findings)} violation(s) across {count} public files", file=sys.stderr)
        return 1
    print(f"public materials clean: {count} files scanned")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
