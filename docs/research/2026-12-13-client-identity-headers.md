# Do the voice endpoints need the official client headers?

Date: 2026-12-13. Until then Transcribber sent the headers of the official clients
(Claude route: `User-Agent: claude-cli/2.1.336 (external, cli)` and `x-app: cli`;
Codex route: `User-Agent: codex_cli_rs/0.1 (Windows)` and `originator: codex_cli_rs`),
on the assumption from [the endpoint research](2026-12-03-transcription-endpoints.md)
that both routes expect them. That assumption had not been tested.

## Method

The two live tests in `src-tauri/src/providers/mod.rs`
(`live_claude_transcribes_the_sample` and `live_codex_transcribes_the_sample`), run
once each with the Claude Code and Codex logins of the test machine. Sample: synthetic
English speech from the Windows voice "Microsoft Zira Desktop", 16 kHz mono PCM16,
5.4 s: "The weather is nice today. Let us go for a walk in the park."

Headers sent:

- Claude route: `Authorization: Bearer <token>`, `User-Agent: transcribber/0.5.0`, no `x-app`.
- Codex route: `Authorization: Bearer <token>`, `chatgpt-account-id`,
  `User-Agent: transcribber/0.5.0`, `originator: transcribber`.

## Result

Both routes returned the sentence word for word, with no error. The Claude test took
1.95 s, the Codex test 2.95 s.

## Conclusion

On 2026-12-13 neither endpoint required the official client headers. Transcribber now
sends its own name on both routes. Either service can start checking the client at any
time, and then the route fails with an HTTP error. Not known: whether the services log
the different client name or act on it.
