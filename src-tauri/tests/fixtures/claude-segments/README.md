# Claude per-sentence stream fixtures

Server messages of the Claude Code voice stream with one stream per sentence, extracted on
2026-12-08 from the S2 probe logs
`.harness/runs/2026-12-08-sentence-segments/data/T300_tee1000_spare.<clip>.jsonl` (not committed) by
`.harness/runs/2026-12-08-sentence-segments/tools/make_segment_fixtures.py`. The probe ran the
"tee" cut rule (T = 300 ms, W = 1000 ms, warm spare). Synthetic speech (edge-tts voices) reading
invented, generic texts; no token, account ID, header or other credential.

One JSON object per line, in arrival order; `t_ms` counts from the first audio chunk sent:

- `{"t_ms": …, "spare": n}`: stream `n` was opened as the spare.
- `{"t_ms": …, "stream": n, "raw": "…"}`: one server text frame of stream `n` exactly as received.
- `{"t_ms": …, "stream": n, "closed": true}`: the server closed stream `n`.
- `{"t_ms": …, "cut": {"from": a, "to": b, "tee": true}}`: the cut; stream `a` got CloseStream, the
  spare `b` became the current stream; `tee`: the cut came during a tee (the trim applies).
- `{"t_ms": …, "discard": n}`: a tee ended without a sentence end; the spare `n` was discarded.
- `{"t_ms": …, "stop": true}`: the recording stopped; the current stream got CloseStream.

The probe closed discarded spares with CloseStream, so their texts still arrive after the discard;
the app drops them without CloseStream, and the replay ignores them.

Expected Backspace counts in the word-by-word mode, from the S2 report (table "Per run: Backspaces,
WER, segment finals", screen model of analyze.py): de11_dictation_agent 99, de12_dictation_note 0.
