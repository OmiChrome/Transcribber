package local.transcribber

import android.Manifest
import android.content.pm.PackageManager
import android.inputmethodservice.InputMethodService
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.LinearLayout
import android.widget.TextView

/**
 * The voice keyboard: tap the mic, speak, tap again. Live text shows as underlined "composing"
 * text in the app you type into (Android replaces it as Claude revises it), and is committed when
 * it is final.
 */
class VoiceKeyboard : InputMethodService() {
    private val main = Handler(Looper.getMainLooper())
    private lateinit var status: TextView
    private lateinit var mic: TextView
    private var recorder: Recorder? = null
    private var transcription: Transcription? = null
    private var busy = false

    override fun onCreateInputView(): View {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Palette.background)
            setPadding(dp(12), dp(10), dp(12), dp(14))
        }
        status = label("", 14f, Palette.muted).apply {
            gravity = Gravity.CENTER
            maxLines = 3
            setPadding(0, 0, 0, dp(10))
        }
        root.addView(status, LinearLayout.LayoutParams(-1, -2))

        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        val side = { text: String, action: () -> Unit ->
            pill(text) { action() }.also {
                row.addView(it, LinearLayout.LayoutParams(0, dp(48), 1f).apply {
                    marginStart = dp(4); marginEnd = dp(4)
                })
            }
        }
        side("⌨") { switchKeyboard() }
        side("⌫") { sendKey(KeyEvent.KEYCODE_DEL) }
        mic = label("●", 30f).apply {
            gravity = Gravity.CENTER
            setOnClickListener { toggle() }
        }
        row.addView(mic, LinearLayout.LayoutParams(dp(76), dp(76)).apply {
            marginStart = dp(10); marginEnd = dp(10)
        })
        side("␣") { currentInputConnection?.commitText(" ", 1) }
        side("⏎") { sendKey(KeyEvent.KEYCODE_ENTER) }
        root.addView(row, LinearLayout.LayoutParams(-1, -2))
        showIdle()
        return root
    }

    override fun onStartInputView(info: EditorInfo?, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        if (!busy) showIdle()
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        // Keyboard hidden: stop listening, keep what was said.
        if (recorder != null) stopRecording()
        super.onFinishInputView(finishingInput)
    }

    private fun showIdle(message: String? = null) {
        mic.background = rounded(Palette.accent, dp(38).toFloat())
        mic.text = "●"
        status.text = message ?: when (Prefs.route(this)) {
            Route.CLAUDE -> "Tap to dictate · Claude Code"
            Route.CODEX -> "Tap to dictate · Codex"
        }
    }

    private fun toggle() {
        when {
            recorder != null -> stopRecording()
            busy -> {}
            else -> startRecording()
        }
    }

    private fun startRecording() {
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            showIdle("Microphone not allowed. Open the Transcribber app and allow it.")
            return
        }
        val route = Prefs.route(this)
        val listener = object : Listener {
            override fun interim(text: String) = main.post { onInterim(text) }.let {}
            override fun final(text: String) = main.post { onFinal(text) }.let {}
            override fun error(message: String) = main.post { lastError = message }.let {}
            override fun done() = main.post { onDone() }.let {}
        }
        busy = true
        status.text = "Connecting…"
        // Getting a login may renew it over the network, so it runs off the main thread.
        Thread {
            val started: Result<Transcription> = when (route) {
                Route.CLAUDE -> Logins.freshClaude(this).map {
                    ClaudeTranscription(it, Prefs.language(this), listener)
                }
                Route.CODEX -> Logins.freshCodex(this).map { CodexTranscription(it, listener) }
            }
            main.post {
                busy = false
                started.fold({ begin(it) }, { showIdle(it.message) })
            }
        }.start()
    }

    private fun begin(started: Transcription) {
        lastError = null
        val rec = Recorder(
            onChunk = { started.audio(it) },
            onLevel = { level -> main.post { mic.scaleX = 1f + level; mic.scaleY = 1f + level } }
        )
        if (!rec.start()) {
            started.cancel()
            return showIdle("Microphone could not be opened.")
        }
        transcription = started
        recorder = rec
        busy = true
        mic.background = rounded(Palette.recording, dp(38).toFloat())
        mic.text = "■"
        status.text = "Listening… tap to stop"
    }

    private fun stopRecording() {
        recorder?.stop()
        recorder = null
        mic.scaleX = 1f; mic.scaleY = 1f
        mic.background = rounded(Palette.surface, dp(38).toFloat())
        mic.text = "…"
        status.text = "Finishing…"
        transcription?.finish()
    }

    private var lastError: String? = null
    private var typedAny = false

    private fun onInterim(text: String) {
        currentInputConnection?.setComposingText(if (typedAny) " $text" else text, 1)
        status.text = text.takeLast(120)
    }

    private fun onFinal(text: String) {
        val ic = currentInputConnection ?: return
        ic.commitText(if (typedAny) " $text" else text, 1)
        typedAny = true
    }

    private fun onDone() {
        currentInputConnection?.finishComposingText()
        transcription = null
        busy = false
        val enter = typedAny && lastError == null && Prefs.enterAfter(this)
        typedAny = false
        if (enter) sendKey(KeyEvent.KEYCODE_ENTER)
        showIdle(lastError)
    }

    private fun sendKey(code: Int) {
        val ic = currentInputConnection ?: return
        ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, code))
        ic.sendKeyEvent(KeyEvent(KeyEvent.ACTION_UP, code))
    }

    private fun switchKeyboard() {
        if (!switchToPreviousInputMethod()) {
            (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).showInputMethodPicker()
        }
    }

    override fun onDestroy() {
        recorder?.stop()
        transcription?.cancel()
        super.onDestroy()
    }
}
