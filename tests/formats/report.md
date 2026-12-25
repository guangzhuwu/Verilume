# Verilume report

- tool: verilume 0.27.0
- generated: 2025-12-24T22:20:00Z
- summary: 1 ok, 1 findings, 1 refused, 1 cancelled

| status | path | changed | already | not taken | verified | reason | inputs |
| --- | --- | ---: | ---: | ---: | --- | --- | --- |
| ok | done.log | 2 | 1 | 0 | yes | repaired 2 records; 1 already agreed | patch.jsonl |
| findings | drift.log | 0 | 0 | 1 | no | the file does not hold 1 corrections: id=7 answer | patch.jsonl |
| refused | held.log | — | — | — | — | protected field answer | protected.jsonl |
| cancelled | cut.log | — | — | — | — | stopped before this file | — |

## Notices

- run: repair
- key fields: id
