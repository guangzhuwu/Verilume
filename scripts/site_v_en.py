"""Verilume homepage texts in English (see build-site.py)."""

T = {
    "title": "Verilume — an easy-to-use editor for huge files and massive small-file collections, with auditable data repair",
    "description": "Verilume is a local-first desktop editor and scriptable CLI built on BigText: an easy-to-use editor for 1–50 GB files, everyday text, and workspaces of many small files, with auditable record-keyed data repair, an audit ledger, log forensics, and a read-only MCP gateway for AI agents.",
    "og_title": "Verilume — an easy-to-use huge-file and small-file-corpus editor with auditable data repair",
    "skip": "Skip to content",
    "nav": ["Workflows", "Engine", "Get started", "FAQ"],
    "h1": "An easy-to-use editor for huge files and massive small-file collections, with auditable data repair.",
    "sub": "Verilume builds on BigText's large-file engine for 1–50 GB files, everyday text, Markdown, JSON, CSV and code, and adds Workspace / Corpus mode for folders of many small files: a persistent manifest, parallel corpus search, stats and multi-file operations. It includes record-keyed repair, audit ledgers, log forensics and a bounded MCP gateway for AI agents. Free and open source, for Windows, Linux and macOS.",
    "lead": "Verilume is a complete editor and auditable data workbench for local files: 10–50 GB files stay responsive, small files open instantly, and Workspace / Corpus tools index large folders of small files, search them in parallel, compare folders, find duplicates and rename in batches. Built in are record-keyed auditable repair, an append-only audit ledger, schema drift checks, log investigation cases, and a redacted read-only MCP gateway for agents. Your files stay on your machine unless you ask otherwise.",
    "cta": "Get started",
    "cta2": "Source on GitHub",
    "note": "Community Edition · MIT · Windows · Linux · macOS · Rust · Built on BigText with thanks",
    "demo_alt": "Verilume opens a 50 GB log file at once, jumps to its end and middle, searches it with a "
    "regular expression and follows a growing log.",
    "stats": [
        ("50 GB", "files opened without loading them into RAM"),
        ("~4 GB/s", "literal and regex search on cached files"),
        ("~110 MB", "RAM with a 50 GB file open"),
        ("100% local", "no telemetry; redacted, read-only agent access"),
    ],
    "audience_h2": "Where Verilume fits",
    "audience": [
        [
            "AI data and evaluation teams",
            "Validate and repair JSONL training or evaluation sets, catch schema drift, and prove every correction with a replayable ledger."
        ],
        [
            "Data services and annotation teams",
            "Audit deliverables before handoff, keep batch provenance, and export reviewable Markdown evidence."
        ],
        [
            "SRE, support and incident response",
            "Investigate multi-GB logs locally, compare time ranges, collect case files and share only redacted findings."
        ],
        [
            "Data engineers, huge-file and corpus users",
            "Open, search and edit 10–50 GB files without waiting, or index and search folders of many small files; replace UltraEdit or EmEditor workflows with a free, open-source editor."
        ],
        [
            "Everyday editor users and small-file teams",
            "Get a fast, capable desktop editor for ordinary text, Markdown, JSON, CSV and code files too: multi-cursor, regex replace, syntax highlighting, Markdown preview, diff, hex view, macros and a workspace — plus batch compare, duplicate finding, rename and replace across many small files."
        ]
    ],
    "features_h2": "What Verilume brings to the workbench",
    "features_intro": "A full desktop editor and local workbench for 1–50 GB files, massive small-file workspaces and auditable data repair — not just a renamed text editor.",
    "features": [
        [
            "Auditable repair by record key",
            "validate, schema, shapediff and keydiff find malformed records, field drift and corpus changes. repair patches only the targeted records and leaves unrelated bytes, spacing, escapes and key order untouched."
        ],
        [
            "Ledger-backed verify, revert and replay",
            "Every write records previous values in an append-only ledger. Verify that fixes landed, revert or replay them, merge campaign rounds and detect drift or missing files with ledger --files."
        ],
        [
            "AI-era dataset inspection",
            "Work directly on JSONL, CSV/TSV, Parquet, Arrow, SQLite, SQL dumps and logs: validate shape, query fields, pivot, join, filter and inspect metadata without uploading files."
        ],
        [
            "Log forensics and investigation cases",
            "Follow growing logs, jump by time, compare two ranges, cluster message patterns, parse traces and collect evidence in a .bigtext-case with a Markdown incident report."
        ],
        [
            "A bounded gateway for AI agents",
            "verilume-cli mcp serves read-only tools over local stdio with root-directory confinement, redaction, result caps and no write tools unless a new file is explicitly allowed."
        ],
        [
            "A full editor for huge files and massive small-file collections",
            "Small files open instantly, and 10–50 GB files stay responsive: piece-table editing, 4 GB/s search, regex Replace All, multi-cursor, column mode, sorting, syntax highlighting, diff, hex view and macros. workspace index / search / stats add a persistent manifest, bounded parallel corpus search and summary stats for folders of many small files, alongside batch replace, folder compare, duplicate detection and rename."
        ],
        [
            "Safe saves and crash recovery",
            "Saves stream to a temporary file, fsync and atomically replace the original. Optional .bak backups and a recovery journal protect unsaved edits after a crash or power loss."
        ],
        [
            "Structured tables and SQL dumps",
            "Open CSV/TSV as tables with in-place editing, statistics, pivot and join. Extract tables from mysqldump, pg_dump or SQLite dumps without restoring a database."
        ],
        [
            "Markdown review and reports",
            "Preview Markdown beside the source, highlight it, and turn search results, log comparisons, tables and investigation cases into Markdown for review and handoff."
        ],
        [
            "Optional AI, off by default",
            "Ctrl+K turns a request into local Verilume steps. The model gets a compact file profile and short step results, never the whole file. Use a cloud API or local Ollama, LM Studio or llama.cpp."
        ],
        [
            "Redact before you share",
            "Share safely and verilume-cli redact hide tokens, passwords, cookies, API keys and e-mail addresses, with a preview of exactly what leaves the machine."
        ],
        [
            "Community and Pro editions",
            "The Community Edition in this repository is free and MIT licensed. Pro is a private Quality & Repair Studio for dashboards, campaign reconciliation, CI verification and MCP approvals."
        ]
    ],
    "gallery_h2": "A look at the workbench",
    "gallery": {
        "search": "Regex Find All over a 10 GB log: 166 matches in 4 s (2.5 GB/s).",
        "compare": "Comparing two 48 MB logs: differences found in 0.04 s.",
        "hex": "Hex view in the middle of a 10 GB file, at offset 0x140000000.",
        "json": "Light theme with JSON highlighting, split view and bookmarks.",
    },
    "how_h2": "How Verilume is put together",
    "how_intro": "Four rules shape the product: local-first processing, provable edits, streaming scale "
    "and human control over AI.",
    "how": [
        ("Local-first, no telemetry", "Files are processed in place. Network access happens only for "
         "update checks you request, remote files you open or an AI provider you explicitly configure."),
        ("Provable changes, not blind replacements", "Repair targets records by key, preserves "
         "untouched bytes, records previous values in a ledger and supports verify, revert, replay and "
         "drift checks."),
        ("Streaming engine underneath", "A sparse line index, memory-mapped or chunked reads and atomic "
         "saves let Verilume open, search, edit and repair huge files with flat memory use."),
        ("Agents with boundaries", "MCP is a local stdio process with root confinement, redaction and "
         "result caps. Writes are hidden unless explicitly allowed and limited to new files."),
    ],
    "perf_h2": "Performance baseline",
    "perf_intro": "Verilume inherits the streaming engine measured on the BigText 0.14.0 base with "
    "1–50 GB files in the OS cache on Windows 11; Verilume-specific benchmarks are being prepared. "
    "Method and raw reports:",
    "perf_cols": ("Task", "Result"),
    "perf": [
        ("Open a 1–50 GB file → first screen", "22–26 ms to draw; on screen in about 0.1 s"),
        ("Jump to a line in a 50 GB file", "under 2 ms"),
        ("Build the line index", "4.4–5.3 GB/s"),
        ("Plain-text and simple regex search", "4.0–5.0 GB/s"),
        ("Replace All in a 10 GB file", "47–63 MB peak memory"),
        ("Memory with a 50 GB file open", "108 MB"),
    ],
    "dl_h2": "Get Verilume",
    "dl_intro": "The Community Edition is free and open source under MIT. No account, no telemetry. There "
    "is no Verilume binary release yet; build from source below.",
    "dl_pending": "Planned release files are listed below. Upstream BigText releases remain available at "
    "the Erkinbek/bigtext project; Verilume installers and package-manager links will unlock with the "
    "first Verilume release.",
    "dl": [
        ("Windows 10 / 11", "Planned installer with Explorer integration and a portable ZIP. Future "
         "Verilume builds will be unsigned; SmartScreen may ask for More info → Run anyway.",
         [("Installer (.exe)", "verilume-setup-windows-x64.exe"), ("Portable (.zip)", "verilume-windows-x64.zip")]),
        ("Linux x64", "Planned AppImage and Debian/Ubuntu .deb packages, with more formats and package "
         "channels to follow.",
         [("AppImage", "verilume-linux-x64.AppImage"), (".deb", "verilume-linux-x64.deb")]),
        ("macOS", "Planned Apple Silicon and Intel app bundles. Not notarized yet; future builds need "
         "the usual Privacy & Security confirmation.",
         [("Apple Silicon", "verilume-macos-arm64.app.zip"), ("Intel", "verilume-macos-x64.app.zip")]),
    ],
    "dl_all": "All releases and release notes",
    "dl_pm": "Package managers (planned)",
    "dl_pm_scoop": "Windows, with Scoop (planned):",
    "dl_pm_brew": "macOS and Linux, with Homebrew (planned):",
    "dl_pm_aur": "Arch Linux, from the AUR (planned):",
    "dl_source": "Build from source",
    "dl_source_text": "Install Rust from rustup.rs, then run:",
    "dl_source_text2": "Build from source:",
    "faq_h2": "Frequently asked questions",
    "faq": [
        ("Is Verilume a fork of BigText?",
         "Yes, with gratitude. BigText, created by Erkin Pardayev and contributors, provides the "
         "large-file engine, GUI shell, command framework and much of the editor foundation. Verilume is "
         "an independent fork with its own product direction; BigText remains a separate project at "
         "github.com/Erkinbek/bigtext."),
        ("How is Verilume different from BigText?",
         "Verilume keeps the large-file editor and log viewer as its base and adds Workspace / Corpus mode for "
         "many small files (persistent manifest, parallel search and stats), record-keyed repair, an append-only "
         "ledger with verify/revert/replay, schema and shape checks, a read-only MCP gateway, investigation cases, "
         "Markdown reporting and a roadmap aimed at AI-era data quality. It is not a renamed copy of BigText."),
        ("Who is Verilume for?",
         "AI data and evaluation teams, data services and annotation teams, SRE and incident responders, data "
         "engineers, teams managing large collections of small files, and anyone who needs a full, fast editor for "
         "10–50 GB files."),
        ("How does auditable repair work?",
         "validate, schema, shapediff and keydiff find problems and produce patches. repair applies them "
         "to targeted records without rewriting unrelated bytes. The ledger records old values so you can "
         "verify, revert or replay changes and detect later drift."),
        ("Is Verilume an alternative to UltraEdit or EmEditor?",
         "For huge-file editing, yes: 4 GB/s search, regex Replace All, multi-cursor, column mode, "
         "sorting, syntax highlighting, diff, hex view, macros and safe saves, free and open source. "
         "There is no plug-in marketplace; the focus is big files, data repair and local investigation."),
        ("Does Verilume send my data to AI services?",
         "No by default. AI is off until you choose a provider. A request then becomes local Verilume "
         "steps; only a compact file profile and short step results go to that provider after Share "
         "safely redaction. Local models keep everything on your machine. The MCP server is local stdio, "
         "read-only by default and confined to the chosen root directory."),
        ("What is free, and what is Pro?",
         "The Community Edition in this repository is MIT open source. Pro is a separate private product "
         "for dashboards, campaign reconciliation, CI verification and MCP approval workflows; it does "
         "not close or remove Community code."),
        ("Are binaries available yet?",
         "Not yet. Build from source with cargo for now. Installers, package-manager channels and the "
         "first Verilume release will be published as the next packaging step; official BigText binaries "
         "remain available from the upstream project."),
    ],
    "privacy": "Privacy and local boundaries",
    "privacy_items": [
        "No telemetry or accounts: Verilume does not collect usage statistics or crash reports.",
        "Update checks happen only when you ask, or once a day if you enabled automatic checks; they "
        "send only the version to GitHub.",
        "Remote files and AI providers are used only when you configure or open them. Cloud-bound AI "
        "text is redacted, capped at 16 KB per question by default and previewed before first use; local "
        "models stay on your machine and API keys stay in the system keychain.",
        "The MCP gateway uses local stdio, confines paths to the chosen root, redacts results and "
        "exposes no write tools by default.",
    ],
    "made_by": "Made by",
    "license": "MIT license",
    "lang_label": "Language",
    "nf_title": "Page not found",
    "nf_text": "This page does not exist.",
    "nf_home": "Go to the Verilume home page",
    "credit": "Verilume Community Edition is an independent fork of BigText by Erkin Pardayev; thank "
    "you to the BigText contributors. MIT licensed.",
}
