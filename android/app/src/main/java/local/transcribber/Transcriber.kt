package local.transcribber

import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString.Companion.toByteString
import org.json.JSONObject
import java.util.concurrent.TimeUnit

private const val USER_AGENT = "transcribber/0.5.2-android"

val http: OkHttpClient = OkHttpClient.Builder()
    .connectTimeout(10, TimeUnit.SECONDS)
    .readTimeout(60, TimeUnit.SECONDS)
    .pingInterval(0, TimeUnit.SECONDS)
    .build()

/** What a transcription reports back. Called on a background thread. */
interface Listener {
    /** The whole text of the current utterance so far; may still change. */
    fun interim(text: String)
    /** Finished text; it will not change. */
    fun final(text: String)
    fun error(message: String)
    /** Nothing more will come. */
    fun done()
}

/** One dictation: feed audio, then finish. */
interface Transcription {
    fun audio(samples: ShortArray)
    fun finish()
    fun cancel()
}

/** One parsed server message of the Claude voice stream. */
sealed class ClaudeMessage {
    data class Text(val text: String, val isFinal: Boolean) : ClaudeMessage()
    data class Error(val detail: String) : ClaudeMessage()
    object Other : ClaudeMessage()

    companion object {
        fun parse(raw: String): ClaudeMessage = runCatching {
            val json = JSONObject(raw)
            when (json.optString("type")) {
                "TranscriptInterim" -> Text(json.optString("data"), false)
                "TranscriptText" -> Text(json.optString("data"), true)
                "TranscriptError" -> Error(
                    json.optString("description").ifEmpty { json.optString("error_code") }
                )
                "error" -> Error(json.optString("message"))
                else -> Other
            }
        }.getOrDefault(Other)
    }
}

/** Claude Code voice stream: live text over one WebSocket for the whole dictation. */
class ClaudeTranscription(login: ClaudeLogin, language: String, private val listener: Listener) :
    Transcription, WebSocketListener() {

    private val socket: WebSocket
    @Volatile private var finished = false
    @Volatile private var ended = false
    private var lastInterim = ""
    private val keepAlive = Thread {
        try {
            while (!finished) {
                Thread.sleep(8_000)
                if (!finished) socket.send("""{"type":"KeepAlive"}""")
            }
        } catch (_: InterruptedException) {
        }
    }

    init {
        val url = "wss://api.anthropic.com/api/ws/speech_to_text/voice_stream" +
            "?encoding=linear16&sample_rate=16000&channels=1&endpointing_ms=300" +
            "&utterance_end_ms=1000&language=$language&use_conversation_engine=true" +
            "&forward_interims=typed"
        val request = Request.Builder().url(url)
            .header("Authorization", "Bearer ${login.accessToken}")
            .header("User-Agent", USER_AGENT)
            .build()
        socket = http.newWebSocket(request, this)
        socket.send("""{"type":"KeepAlive"}""")
        keepAlive.isDaemon = true
        keepAlive.start()
    }

    override fun audio(samples: ShortArray) {
        if (!finished) socket.send(pcmBytes(samples).toByteString())
    }

    override fun finish() {
        if (finished) return
        finished = true
        keepAlive.interrupt()
        socket.send("""{"type":"CloseStream"}""")
        // If the server never closes, end after 6 s with what we have.
        Thread {
            Thread.sleep(6_000)
            end(null)
        }.apply { isDaemon = true; start() }
    }

    override fun cancel() {
        finished = true
        keepAlive.interrupt()
        ended = true
        socket.cancel()
    }

    override fun onMessage(webSocket: WebSocket, text: String) {
        when (val message = ClaudeMessage.parse(text)) {
            is ClaudeMessage.Text -> if (message.isFinal) {
                lastInterim = ""
                if (message.text.isNotBlank()) listener.final(message.text)
            } else {
                lastInterim = message.text
                listener.interim(message.text)
            }
            is ClaudeMessage.Error -> end(
                "Claude error: ${message.detail.ifEmpty { "unknown" }}"
            )
            ClaudeMessage.Other -> {}
        }
    }

    override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
        webSocket.close(1000, null)
        end(if (finished) null else "Claude closed the connection.")
    }

    override fun onClosed(webSocket: WebSocket, code: Int, reason: String) = end(null)

    override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
        val code = response?.code
        end(
            when (code) {
                401, 403 -> "Claude rejected the login. Run claude on your PC, then paste the login again."
                null -> if (finished) null else "Claude not reachable: ${t.message}"
                else -> "Claude answered HTTP $code."
            }
        )
    }

    @Synchronized
    private fun end(error: String?) {
        if (ended) return
        ended = true
        finished = true
        keepAlive.interrupt()
        // A stream that ends without a final keeps its last live text.
        if (lastInterim.isNotBlank()) listener.final(lastInterim)
        lastInterim = ""
        if (error != null) listener.error(error)
        socket.cancel()
        listener.done()
    }
}

/** Codex route: the whole recording goes to ChatGPT's transcription endpoint at the end. */
class CodexTranscription(private val login: CodexLogin, private val listener: Listener) :
    Transcription {
    private val samples = ArrayList<ShortArray>()
    @Volatile private var cancelled = false

    override fun audio(samples: ShortArray) {
        synchronized(this.samples) { this.samples.add(samples) }
    }

    override fun finish() {
        Thread {
            val all = synchronized(samples) {
                val total = samples.sumOf { it.size }
                ShortArray(total).also { out ->
                    var at = 0
                    samples.forEach { it.copyInto(out, at); at += it.size }
                }
            }
            if (all.size < SAMPLE_RATE / 3) {
                listener.done(); return@Thread
            }
            try {
                val body = MultipartBody.Builder().setType(MultipartBody.FORM)
                    .addFormDataPart(
                        "file", "audio.wav",
                        wavBytes(all).toRequestBody("audio/wav".toMediaType())
                    ).build()
                val request = Request.Builder()
                    .url("https://chatgpt.com/backend-api/transcribe")
                    .header("Authorization", "Bearer ${login.accessToken}")
                    .header("User-Agent", USER_AGENT)
                    .header("originator", "transcribber")
                    .apply { login.accountId?.let { header("chatgpt-account-id", it) } }
                    .post(body).build()
                http.newCall(request).execute().use { response ->
                    if (cancelled) return@use
                    when {
                        response.isSuccessful -> {
                            val text = JSONObject(response.body!!.string()).optString("text")
                            if (text.isNotBlank()) listener.final(text)
                        }
                        response.code == 401 || response.code == 403 ->
                            listener.error("Codex rejected the login. Run codex on your PC, then paste the login again.")
                        else -> listener.error("Codex answered HTTP ${response.code}.")
                    }
                }
            } catch (e: Exception) {
                if (!cancelled) listener.error("Codex not reachable: ${e.message}")
            }
            listener.done()
        }.start()
    }

    override fun cancel() {
        cancelled = true
    }
}
