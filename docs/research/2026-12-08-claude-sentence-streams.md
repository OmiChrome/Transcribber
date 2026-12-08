# Claude voice stream: per-sentence streams (cut at a pause, continue on the next stream)

Checked on 2026-12-08 by the agent of harness node S2 (Claude Opus 5.5, `claude-opus-5-5`), by
live probes against the Claude Code voice stream with synthesized speech. Streams ran 03:03 to 03:30
local time. The owner approved the live tests on 2026-12-08. No token, account ID or other credential
is recorded here or in the data. This note complements `2026-12-05-claude-live-transcript.md`.
Source: the S2 report and raw logs in `.harness/runs/2026-12-08-sentence-segments/` (not committed).

## Client and route as used (2026-12-08)

| Item | Value | How read |
| --- | --- | --- |
| Client identity sent | `User-Agent: claude-cli/2.1.336 (external, cli)`, `x-app: cli` | `src-tauri/src/providers/claude.rs` at the time of the probe; since N1 `src-tauri/src/providers/claude/socket.rs` (unchanged) |
| Installed Claude Code | `2.1.339 (Claude Code)` | `claude --version` on 2026-12-08 |
| Endpoint | `wss://api.anthropic.com/api/ws/speech_to_text/voice_stream` | same |
| Query | `encoding=linear16&sample_rate=16000&channels=1&endpointing_ms=300&utterance_end_ms=1000&language=de` (`en` for one clip) `&use_conversation_engine=true&forward_interims=typed` | same |
| Client messages | `{"type":"KeepAlive"}`, `{"type":"CloseStream"}` only; no Finalize message in Claude Code 2.1.339 | orchestrator's string check, 2026-12-08 (not repeated here) |

## Method

- **Clips.** Twelve synthesized clips, 421 s in total:
  - S1's ten clips (16 kHz mono PCM16; nine German via edge-tts 7.4.2, one English via SAPI).
  - Two new German clips in spoken dictation style, 50.0 s and 51.9 s. They use edge-tts 7.4.2
    (`de-DE-ChristophNeural`, `de-DE-TanjaNeural`), fillers, run-on sentences, sentence pauses
    set to 380 to 660 ms, and one mid-sentence hesitation pause each.
- **Probe.** The app's own `claude::run` (auth, KeepAlive every 8 s, CloseStream and finalize
  timers unchanged) was run once per stream, with a test-only tap per stream.
  - A driver fed each clip at real-time pace in 10 ms chunks through an energy pause detector (the
    frame logic of `codex::Segmenter`).
  - At a cut it closed the current stream's audio, so `run` sent CloseStream, and it sent the
    following audio to the next stream: a warm spare opened in advance, or a stream opened at the cut
    with the audio queued.
  - Every server frame of every stream was logged with ms since the first audio chunk.
- **Cut rules tried.**
  - (a) Silence >= T and the current stream's latest interim ends with . ? or !, for T = 400 and
    700 ms, live on all twelve clips.
  - (b) As (a), but holding the audio back while waiting for the sentence mark.
  - (c) "Tee": from silence >= 300 ms the audio also goes to the spare; cut when the mark arrives
    within 1000 ms, and trim the old segment's final after its sentence end. Otherwise the spare is
    discarded.
- **Offline.** Rule (a) was also simulated offline on S1's logs for T = 250, 400, 550 and 700 ms.
- **Edge checks:** silence only, then CloseStream; a stream idle 30 s and 60 s, then used; three
  streams at once.
- 19.8 min of audio were streamed and 203 streams were opened, with no auth or server error.

## Results (measured)

- **Each cut returns that segment's rewrite while the speaker goes on.** After CloseStream the
  server sends `TranscriptInterim` with the reworked segment, then an equal `TranscriptText`,
  `TranscriptEndpoint`, `TranscriptStreamEnd` (`outcome: ok`) and close 1000. That happened
  125.6 to 369.9 ms after CloseStream, median about 190 ms, in 144 of 144 cuts. The rewrite changed
  a median 0 words and at most 7 per segment.
- **The sentence mark comes late, and only with more audio.** The interim with a segment's closing
  . ? ! arrived about 0.7 to 1.0 s after the pause started. When audio was held back after the pause,
  no such interim came within 1.2 s (21 holds, 0 cuts); only interims for earlier words arrived.
- **What rule (a) achieved.**
  - Clips with sentence pauses of about 0.9 s and more: 43 of 43 sentence ends cut at T = 400 ms and
    42 of 43 at T = 700 ms (one 860 ms pause missed), with no cut elsewhere.
  - Dictation clips with 380 to 660 ms sentence pauses: 0 of 12 at either T.
- **What the tee rule achieved on the dictation clips.**
  - 12 of 12 sentence ends cut, with 1 cut at a hesitation pause that the server itself had punctuated
    with "." and 2 discarded spares.
  - Decision delay: median 770 ms, max 1000 ms from the pause start.
  - The old stream received 0 to 440 ms of the next sentence; the trim removed exactly that in 23 of
    23 cuts.
- **Next stream.** WebSocket handshake about 640 to 650 ms median (max 1121 ms).
  - A spare kept alive by KeepAlive was ready at 55 of 55 cuts, and audio reached it within 17 ms.
  - A stream opened at the cut started receiving the queued audio 653 ms after the cut (median, max
    1096 ms).
  - The next segment's first interim came at about the same time either way: median 1280 ms cold,
    1295 ms spare, on ~1 s pauses.
- **Backspace correction when typing every interim at once.**
  - S1 clips: 94.3 (T = 400, spare) and 90.6 (T = 700, cold) per 100 final words, against 255.2 for
    one stream. The largest single correction fell from 410 to 173; the 173 is a run-on clip without
    any pause.
  - Dictation clips: 36.0 with the tee rule against 355.3 for one stream, and 774 to 99 for the
    largest correction.
- **Sentence typed once when final (mode 2).** A cut sentence was final a median 980 to 998 ms
  after its end in the audio (p90 at most 1132 ms); with one stream, 13.1 s.
- **Quality.** Joined segment finals vs the one-stream final on the S1 clips:
  - 5 of 630 words differ with case and punctuation ignored, 13 raw.
  - The differences: one correction lost to the cut context, three rewrites that came out
    differently, the rest case.
  - Against the source text: 8.11 % vs 7.47 % word error (normalised).
- **Edge checks.**
  - Silence only, then CloseStream: `TranscriptStreamEnd` with `outcome: empty` after 141 and
    144 ms, close 1000, no error.
  - Streams idle for 30 s and 60 s with KeepAlive worked normally afterwards.
  - Three streams of one account at once each returned the full transcript.
- **Repeatable.** Three repeated runs gave the same cut points and identical segment finals. Streams
  over the same audio in different configurations differed in a few words.

## Consequence for Transcribber (decided 2026-12-08)

The owner chose two live modes for the Claude route and a switch between them (spec of
2026-12-08, `.harness/spec.md`); the cut rule, the trim and the warm spare follow the S2
recommendation. Since node N1 the app runs, with "Type while speaking" on, one stream per sentence
with the tee rule (T = 300 ms, W = 1000 ms, at least 250 ms of speech per stream, warm spare kept
alive by KeepAlive), trims a tee cut after the deciding interim's sentence ends and passes the
segment finals on in stream order (`src-tauri/src/providers/claude/`). With "Type while speaking"
off the dictation stays one stream, rewritten as a whole at the stop.

## Live check of the built code (2026-12-08, node N1)

Checked on 2026-12-08, 04:05 to 04:07 local time, by the agent of harness node N1 (Claude Opus 5.5,
`claude-opus-5-5`), with the owner's approval of live tests with synthetic speech. The app's own
code (not the S2 probe) ran through the `#[ignore]` test `session::tests::live_claude_sentence_streams`:
the real WebSocket streams, the cut rule, the spare, the trim and the ordering, and the session's
word-by-word typing into a fake keyboard (no real window). Each clip was fed once at real-time pace
in 10 ms chunks: de11 (50.0 s), de12 (51.9 s) and S1's de02 (32.9 s), 134.8 s in total. Client
string and query as in the table above. Raw logs and the analysis are in
`.harness/runs/2026-12-08-sentence-segments/data/live-check/` (not committed).

- **Cuts.** de11: 6 of 6 sentence ends, 1 cut at the hesitation pause the server had punctuated
  ("wenn das läuft."), as in S2. de12: 6 of 6, 2 discarded spares. de02: 4 of 4. Every clip also
  had a trailing cut in the silence after its last sentence. All cuts came during a tee; decision
  delay 712 to 906 ms after the pause started.
- **Words at the cuts.** The joined segment finals had no word duplicated or missing at a cut,
  compared with the source text.
- **Sentence end to final.** From the start of the pause after a sentence in the audio to the
  session receiving that sentence's final: median 1018 ms, max 1097 ms over 19 sentences.
- **Backspace.** de11 99 and de12 0 in the word-by-word mode, the same counts as S2's screen model;
  de02 164 (one stream in S1: 410).
- No auth, connection or server error; the window always held exactly what the session counted as
  typed.

## Limits and what was not verified

- Synthetic, clean TTS speech only. The dictation clips' pauses were chosen by the agent, not
  measured from the owner's speech. Microphone noise and real hesitations were not tested.
- The tee rule ran live on the two dictation clips (3 probe runs, 1 run of the built code) and on
  one S1 clip with ~1 s pauses (de02, built code). On the other S1 clips it is inferred, not
  measured.
- Not tested:
  - a maximum segment length for speech without pauses;
  - a connect failure at a cut;
  - idle without KeepAlive, or idle beyond 60 s;
  - `use_conversation_engine=false`;
  - server limits for many short streams. 203 streams in 27 min were accepted, and the tee rule sends
    up to 1 s of audio twice per pause.
- The trim of the old segment assumes its final keeps the sentence ends of the deciding interim. A
  rewrite that joins sentences (seen once in S1) would break it; the app then falls back to the
  last interim up to its sentence end (words kept, rewrite lost). The fallback is tested with
  invented texts, not seen live.
- One voice pair per language. The client string was 2.1.336 while 2.1.339 is installed.
