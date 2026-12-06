# Claude live transcript fixtures

Server messages of the Claude Code voice stream, copied on 2026-12-05 from the S1 probe logs
`.harness/runs/2026-12-05-live-words/data/<clip>.run1.jsonl` (not committed). Synthetic speech
(edge-tts voices) reading invented, generic texts; no token, account ID or other credential.

One JSON object per line, in arrival order:

- `{"t_ms": …, "raw": "…"}`: one server text frame exactly as received; `t_ms` counts from the
  first audio chunk sent.
- `{"t_ms": …, "close_stream": true}`: the moment the client sent CloseStream (the stop).

Expected Backspace counts when the text is typed word by word and corrected (S1 report, table
"Backspaces to apply the rewrite (P0)", run 1): de01_plain 0, de02_agent 410, de03_numbers 278,
de07_agent_mixed 401.
