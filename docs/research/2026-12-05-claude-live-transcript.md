# Claude voice stream: interim revisions and endpoints

Checked on 2026-12-05 by the agent of harness node S1 (Claude Opus 5.5, `claude-opus-5-5`), by
live probes against the Claude Code voice stream with synthesized speech; streams ran 19:44 to
19:55 local time. Requested by the owner on 2026-12-05. No token, account ID or other credential
is recorded here or in the data. Complements `2026-12-03-transcription-endpoints.md`. Source:
the S1 report and raw logs in `.harness/runs/2026-12-05-live-words/` (not committed).

## Client and route as used (2026-12-05)

| Item | Value | How read |
| --- | --- | --- |
| Client identity sent | `User-Agent: claude-cli/2.1.336 (external, cli)`, `x-app: cli` | `src-tauri/src/providers/claude.rs` |
| Installed Claude Code | `2.1.337 (Claude Code)` | `claude --version` on 2026-12-05 |
| Endpoint | `wss://api.anthropic.com/api/ws/speech_to_text/voice_stream` | `claude.rs` |
| Query | `encoding=linear16&sample_rate=16000&channels=1&endpointing_ms=300&utterance_end_ms=1000&language=de` (`en` for one clip) `&use_conversation_engine=true&forward_interims=typed` | `claude.rs` |

## Method

- Ten synthesized clips, 319.0 s in total (26.9 to 43.1 s each): nine German via edge-tts 7.4.2
  (`de-DE-TanjaNeural`, `de-DE-ChristophNeural`), one English via SAPI `Microsoft Zira
  Desktop`; 16 kHz mono PCM16. Invented, generic texts covering plain dictation, a coding-agent
  instruction with technical terms, numbers and dates, run-on speech, 0.7 s and 1.8 s pauses
  between sentences, spoken self-corrections and an English message. Each clip streamed twice
  (20 runs).
- The app's own `claude::run` (auth, KeepAlive, CloseStream and finalize timers unchanged) with
  a test-only tap that logged every server frame raw, with ms since the first audio chunk. Audio
  started after the socket opened and was fed at real-time pace in 10 ms chunks (160 samples);
  after the last chunk the audio channel closed and the app sent CloseStream.
- Analysis against the TTS word timings (edge-tts WordBoundary, SAPI SpeakProgress), shifted to
  the measured energy onset of each clip.

## Results (measured)

- **Interims are append-only during speech.** In 1192 interim updates before CloseStream
  (20 runs), no update changed a word already shown. About one `TranscriptInterim` arrives per
  new word; trailing punctuation comes with the word.
- **No endpoint during speech.** Every run was one utterance. The only `TranscriptEndpoint` came
  216 to 347 ms after CloseStream (median 262 ms), also with 1.8 s pauses between sentences. The
  note of 2026-12-03 ("set at speech pauses") is not confirmed for pauses up to 1.8 s with these
  parameters.
- **Rewrite at the stop.** After CloseStream the server sends one `TranscriptInterim` with the
  reworked whole utterance (240 to 347 ms after CloseStream), then a `TranscriptText` identical to
  it, `TranscriptEndpoint`, `TranscriptStreamEnd` (field `outcome`, value `ok`) and close code
  1000. In 5 of 10 clips the rework changed earlier words, identically in both runs: reach 30 to
  60 words from the end (median 52), words 10.5 to 39.3 s old. Kinds: hyphenations split
  (`npm-install` to `npm install`), misrecognitions fixed (`Für` to `Führ`, `um fast` to
  `umfasst`), spoken self-corrections removed (`nein, Entschuldigung,`), number formats changed
  (`4711` to `4.711`, `3.` to `dritten`), one sentence join (`Samstagnachmittag. Und` to
  `Samstagnachmittag, und`) and once a capital lowered (`Kannst` to `kannst`). Plain dictation
  (four German clips and the English clip) was not changed.
- **The final equals the last interim** in 20 of 20 runs.
- **Latency.** A word first appears in an interim a median 716 ms (p90 2.2 s) after its end in
  the audio; the final arrives with the endpoint, a median 16.0 s (p90 28.6 s) after the word.
- **Correction cost.** Typing every interim at once and correcting with Backspace back to the
  first differing character needs 0 Backspaces before CloseStream in all 20 runs, and after it
  410 (de02_agent), 278 (de03_numbers), 173 (de04_runon), 346 (de06_corrections) and 401
  (de07_agent_mixed) Backspaces per run, 0 in the other five clips; 255 Backspaces per 100 final
  words over all runs. Waiting for newer words or a minimum age before typing (1 to 3 words,
  300 to 1500 ms) avoided no correction during speech and only added delay.
- **Repeatable.** Both runs of every clip gave identical interim sequences and finals; update
  times differed by a median of 10 to 36 ms per clip.

## Consequence for Transcribber (decision, not a measurement)

The owner chose on 2026-12-05 that live typing on the Claude route goes word by word and that a
changed word is corrected with Backspace. The implementation of 2026-12-05 types each interim as it
arrives and, when the final differs, deletes back to the first differing character and types the
rest, so the window ends on the final text before Enter and the clipboard copy. The replay tests
in `src-tauri/src/session.rs` use four of these streams as fixtures
(`src-tauri/tests/fixtures/claude-live/`) and check the Backspace counts above.

## Limits and what was not verified

- Synthetic, clean TTS speech only: no hesitations, noise, accents or microphone artefacts. Real
  speech may produce revisions during speech that this test cannot show.
- Pauses longer than 1.8 s, streams longer than 43 s and `use_conversation_engine=false` were not
  tested; whether the rewrite at the stop depends on that parameter is an assumption.
- Whether a mid-stream endpoint, if the server ever sends one, comes with a rewrite is unknown.
- The real microphone chunk size of the app on this PC was not measured (10 ms assumed).
- One voice pair per language.
