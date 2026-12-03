# Transcription endpoints for Transcribber

Checked on 2026-12-03 by the agent building Transcribber, by inspecting the locally
installed client binaries and by live probes with a synthesized English WAV file. No
token, account ID or other credential is recorded here. Condensed for
`APP.md`, section "Transkriptionsrouten".

Both routes are **undocumented private endpoints** of the owner's own Claude and
ChatGPT subscriptions. They may change or disappear without notice. Whether the terms
of use of Anthropic and OpenAI allow using them outside their own clients was **not
checked**; it is an open point for the owner.

## Installed clients (read 2026-12-03)

| Client | Version | How read |
| --- | --- | --- |
| Claude Code | 2.1.336 (`~/.local/bin/claude.exe`) | `claude --version` |
| Codex CLI | codex-cli 0.173.0 (npm package `@openai/codex`, vendor `codex.exe`, `codex-voice-host.exe`) | `codex --version` |

## Route 1: Claude Code voice stream (live)

Source: strings of the Claude Code 2.1.336 binary (voice mode client), read
2026-12-03; confirmed by a live probe the same day.

- **Endpoint:** WebSocket
  `wss://api.anthropic.com/api/ws/speech_to_text/voice_stream`
- **Query:** `encoding=linear16&sample_rate=16000&channels=1&endpointing_ms=300&utterance_end_ms=1000&language=<code>&use_conversation_engine=true&forward_interims=typed`
- **Headers:** `Authorization: Bearer <claude.ai OAuth access token>`,
  `User-Agent: claude-cli/<version> (external, cli)`, `x-app: cli`.
- **Token source:** `~/.claude/.credentials.json`, fields
  `claudeAiOauth.accessToken` and `claudeAiOauth.expiresAt`.
- **Client to server:** `{"type":"KeepAlive"}` on open and every 8 s; binary
  frames with PCM16 little-endian audio; `{"type":"CloseStream"}` to finalize.
- **Server to client:**
  - `{"type":"TranscriptInterim","data":...}`: interim text.
  - `{"type":"TranscriptText","data":...}`: transcript text.
  - `{"type":"TranscriptEndpoint"}`: the pending text becomes final.
  - `{"type":"TranscriptError", ...}` with `description` / `error_code`.
  - `{"type":"error","message":...}`.
- **Client timeouts used by Claude Code itself:** 5 s safety timeout and 1.5 s
  no-data timeout after `CloseStream`.
- **Live probe result (2026-12-03):** connection opened, word-by-word interims,
  then `TranscriptText` followed by `TranscriptEndpoint`, close code 1000.
  Conclusion: real live transcription is available on this route.

## Route 2: Codex / ChatGPT transcribe (request/response)

Source: Codex CLI 0.173.0 binaries, read 2026-12-03; confirmed by a live probe the
same day.

- **Endpoint:** `POST https://chatgpt.com/backend-api/transcribe`
- **Body:** multipart form, field `file` (file name `audio.wav`, content type
  `audio/wav`).
- **Headers:** `Authorization: Bearer <ChatGPT access token>`,
  `chatgpt-account-id: <account_id>`, `originator: codex_cli_rs`.
- **Token source:** `~/.codex/auth.json`, fields `tokens.access_token` and
  `tokens.account_id`.
- **Live probe result (2026-12-03):** HTTP 200 with
  `{"text":"Hello, this is a short transcription test. The weather is nice today.", "asset_pointer": ..., "asset_ttl":"30d", "asset_format":"wav"}`.
- **Privacy note:** the response indicates that the server stores the uploaded audio
  as an asset with a 30-day TTL (`"asset_ttl":"30d"`). How the asset is used was
  not checked.

### Codex live voice (not used)

The Codex CLI does its own live voice through a WebRTC realtime session. Strings
found in the binaries: `codex-rs/realtime-webrtc`,
`conversation.item.input_audio_transcription.delta`, `gpt-4o-mini-transcribe`.
Not used for Transcribber because it is WebRTC and session-based, too heavy for the
scope. The session setup was not probed.

**Project decision instead (proposal):** pseudo-live transcription by cutting the
audio at speech pauses (energy-based) and transcribing each segment in order, so
final sentences still appear during dictation.

## Authentication policy derived for the app (proposal)

- Tokens are read read-only from the CLI login files; the app never writes or
  refreshes them.
- An expired token yields a clear message telling the user to open Claude Code or
  Codex once to refresh the login.
- Tokens are never logged.

## Unverified

- Terms of use of Anthropic and OpenAI for using these endpoints outside their
  clients.
- Rate limits, maximum audio length per request (Codex route) and maximum stream
  duration (Claude route).
- Behaviour with German audio: the probes used English speech only.
- Stability of the message types across future client versions.
- Whether a `TranscriptEndpoint` corresponds to a sentence; it is set at speech
  pauses (`endpointing_ms=300`).
- How an expired Codex token is signalled; `~/.codex/auth.json` has no expiry field
  among the fields read here.
- No raw probe responses were stored; the probe results above are the building
  agent's account of them.
