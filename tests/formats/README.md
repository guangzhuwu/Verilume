# Format fixtures

Small, readable examples of the public formats documented in [FORMATS.md](../../FORMATS.md).
They are contract fixtures rather than snapshots of older releases: the tests in
`tests/format_spec.rs` read them through the same public APIs and command entry points users call,
and check the documentation alongside them.

| Fixture | Format |
|---|---|
| `manifest-v1.workspace.jsonl` | Workspace manifest version 1 (no `mtime_ns`) |
| `manifest-v2.workspace.jsonl` | Workspace manifest version 2 (with `mtime_ns`) |
| `manifest-v3.workspace.jsonl` | Workspace manifest version 3 with `follow_links` |
| `patch.jsonl` | Ordinary patch with duplicate keys merged field-wise |
| `patch-conflict.jsonl` | Two patch lines disagreeing about one field |
| `patch-composite.jsonl` | Patch keyed by two fields (`src`, `id`) |
| `merge-patch.jsonl` | Merge patch using `null` to remove a field |
| `ledger.jsonl`, `ledger-round2.jsonl` | Two append-only repair rounds of one records file |
| `line-fix-journal.jsonl` | Line-fix fixes with quarantine and undo records |
| `report.json`, `report.md` | The shared report in JSON and Markdown |
| `case-report.json`, `case-report.md` | An investigation case report in JSON and Markdown |
| `mcp-handshake.jsonl` | Modern MCP requests: discover, tools/list, help and a hidden-tool refusal |
| `proposal.json` | Patch proposal metadata with a relative target and composite key |
| `proposal-application.json` | Proposal application sidecar with a relative ledger path |

The files are stored byte for byte (LF line endings); `tests/formats/.gitattributes` keeps line
ending conversion away from them. Run the guard with:

    cargo test --test format_spec
