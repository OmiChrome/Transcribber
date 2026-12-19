package local.transcribber

import android.Manifest
import android.app.Activity
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Bundle
import android.provider.Settings
import android.text.Editable
import android.text.TextWatcher
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView
import android.widget.Toast
import java.text.DateFormat
import java.util.Date

/** Setup screen: microphone, keyboard, logins, settings and a field to try it in. */
class MainActivity : Activity() {
    private lateinit var micStatus: TextView
    private lateinit var keyboardStatus: TextView
    private lateinit var loginStatus: TextView
    private lateinit var routeStatus: TextView
    private lateinit var claudeCode: EditText
    private lateinit var claudeFinish: android.widget.Button
    private lateinit var codexInfo: TextView
    private val main = android.os.Handler(android.os.Looper.getMainLooper())
    @Volatile private var codexWaiting = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(28), dp(20), dp(28))
        }
        fun gap(h: Int = 18) = column.addView(TextView(this), LinearLayout.LayoutParams(-1, dp(h)))
        fun heading(t: String) {
            gap(); column.addView(label(t, 17f, Palette.accent))
        }
        fun button(t: String, action: () -> Unit) =
            column.addView(pill(t) { action() }, LinearLayout.LayoutParams(-1, dp(48)).apply {
                topMargin = dp(8)
            })

        column.addView(label("Transcribber", 26f))
        column.addView(label("Voice keyboard: speak, and Claude Code or Codex types it.", 14f, Palette.muted))

        heading("1 · Microphone")
        micStatus = label("", 14f, Palette.muted).also(column::addView)
        button("Allow microphone") {
            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), 1)
        }

        heading("2 · Keyboard")
        keyboardStatus = label("", 14f, Palette.muted).also(column::addView)
        button("Turn on Transcribber keyboard") {
            startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
        }

        heading("3 · Sign in")
        column.addView(label(
            "Unofficial: this signs in the way the Claude Code and Codex CLIs do. Anthropic and " +
                "OpenAI don't support it, and your account could be restricted. Use at your own risk.",
            12f, Palette.muted
        ))
        loginStatus = label("", 14f).also(column::addView)

        button("Sign in to Claude") { startClaude() }
        claudeCode = EditText(this).apply {
            hint = "After signing in, paste the code here"
            setTextColor(Palette.text)
            setHintTextColor(Palette.muted)
            isSingleLine = true
            visibility = android.view.View.GONE
        }
        column.addView(claudeCode)
        claudeFinish = pill("Finish Claude sign-in", Palette.accent) { finishClaude() }.apply {
            visibility = android.view.View.GONE
        }
        column.addView(claudeFinish, LinearLayout.LayoutParams(-1, dp(48)).apply { topMargin = dp(8) })

        button("Sign in to Codex (ChatGPT)") { startCodex() }
        codexInfo = label("", 15f).apply { visibility = android.view.View.GONE }
        column.addView(codexInfo)

        button("Or paste a login file from your PC") { pasteLogin() }
        button("Sign out of both") { Logins.clear(this); refresh() }

        heading("4 · Settings")
        routeStatus = label("", 14f).also(column::addView)
        button("Use Claude Code (live text)") { Prefs.setRoute(this, Route.CLAUDE); refresh() }
        button("Use Codex (text at the end)") { Prefs.setRoute(this, Route.CODEX); refresh() }
        column.addView(label("Language code (en, de, hi, fr, …)", 14f, Palette.muted).apply {
            setPadding(0, dp(12), 0, 0)
        })
        column.addView(EditText(this).apply {
            setText(Prefs.language(this@MainActivity))
            setTextColor(Palette.text)
            addTextChangedListener(object : TextWatcher {
                override fun afterTextChanged(s: Editable?) {
                    val code = s.toString().trim().lowercase()
                    if (code.matches(Regex("[a-z]{2,3}(-[a-z]{2})?"))) Prefs.setLanguage(this@MainActivity, code)
                }
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
            })
        })
        column.addView(Switch(this).apply {
            text = "Press Enter after dictation"
            setTextColor(Palette.text)
            isChecked = Prefs.enterAfter(this@MainActivity)
            setOnCheckedChangeListener { _, on -> Prefs.setEnterAfter(this@MainActivity, on) }
        })

        heading("5 · Try it")
        column.addView(label("Tap the field, switch to Transcribber, tap the orange button.", 13f, Palette.muted))
        column.addView(EditText(this).apply {
            hint = "Dictate here"
            setTextColor(Palette.text)
            setHintTextColor(Palette.muted)
            minLines = 3
        })
        button("Switch keyboard") {
            (getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager).showInputMethodPicker()
        }

        setContentView(ScrollView(this).apply {
            setBackgroundColor(Palette.background)
            addView(column)
        })
    }

    override fun onResume() {
        super.onResume()
        refresh()
    }

    override fun onRequestPermissionsResult(code: Int, perms: Array<out String>, results: IntArray) {
        refresh()
    }

    private fun toast(text: String) = Toast.makeText(this, text, Toast.LENGTH_LONG).show()

    private fun startClaude() {
        val start = Logins.startClaude()
        // Kept on disk: Android may close this screen while the browser is open.
        getSharedPreferences("pending", MODE_PRIVATE).edit()
            .putString("url", start.url).putString("verifier", start.verifier).putString("state", start.state)
            .apply()
        claudeCode.visibility = android.view.View.VISIBLE
        claudeFinish.visibility = android.view.View.VISIBLE
        claudeCode.setText("")
        startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(start.url)))
    }

    private fun finishClaude() {
        val p = getSharedPreferences("pending", MODE_PRIVATE)
        val verifier = p.getString("verifier", null)
        val state = p.getString("state", null)
        if (verifier == null || state == null) return toast("Tap Sign in to Claude first.")
        var pasted = claudeCode.text.toString().trim()
        if (pasted.isEmpty()) {
            pasted = (getSystemService(CLIPBOARD_SERVICE) as ClipboardManager).primaryClip
                ?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString()?.trim().orEmpty()
        }
        if (pasted.isEmpty()) return toast("Paste the code shown after signing in.")
        claudeFinish.isEnabled = false
        Thread {
            val result = Logins.finishClaude(this, Logins.ClaudeStart(p.getString("url", "")!!, verifier, state), pasted)
            main.post {
                claudeFinish.isEnabled = true
                result.fold({
                    p.edit().clear().apply()
                    claudeCode.visibility = android.view.View.GONE
                    claudeFinish.visibility = android.view.View.GONE
                    Prefs.setRoute(this, Route.CLAUDE)
                    toast("Signed in to Claude")
                }, { toast("Claude sign-in failed: ${it.message}") })
                refresh()
            }
        }.start()
    }

    private fun startCodex() {
        if (codexWaiting) return
        codexWaiting = true
        codexInfo.visibility = android.view.View.VISIBLE
        codexInfo.text = "Getting a code…"
        Thread {
            val code = Logins.startCodex()
            main.post {
                code.fold({ device ->
                    (getSystemService(CLIPBOARD_SERVICE) as ClipboardManager)
                        .setPrimaryClip(android.content.ClipData.newPlainText("code", device.userCode))
                    codexInfo.text = "Your code:  ${device.userCode}\n(copied) Enter it on the page that opens, then come back."
                    startActivity(Intent(Intent.ACTION_VIEW, android.net.Uri.parse(Logins.CODEX_DEVICE_PAGE)))
                    Thread {
                        val result = Logins.finishCodex(this, device) { isDestroyed }
                        main.post {
                            codexWaiting = false
                            result.fold({
                                codexInfo.visibility = android.view.View.GONE
                                Prefs.setRoute(this, Route.CODEX)
                                toast("Signed in to Codex")
                            }, { codexInfo.text = "Codex sign-in failed: ${it.message}" })
                            refresh()
                        }
                    }.start()
                }, {
                    codexWaiting = false
                    codexInfo.text = "Could not get a code: ${it.message}"
                })
            }
        }.start()
    }

    private fun pasteLogin() {
        val clip = (getSystemService(CLIPBOARD_SERVICE) as ClipboardManager).primaryClip
        val raw = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this)?.toString()
        val route = raw?.let { Logins.save(this, it) }
        Toast.makeText(
            this,
            when (route) {
                Route.CLAUDE -> "Claude login saved"
                Route.CODEX -> "Codex login saved"
                null -> "Clipboard has no Claude or Codex login file"
            },
            Toast.LENGTH_SHORT
        ).show()
        if (route != null) Prefs.setRoute(this, route)
        refresh()
    }

    private fun refresh() {
        val micOk = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        micStatus.text = if (micOk) "✓ Allowed" else "Not allowed yet"

        val imm = getSystemService(INPUT_METHOD_SERVICE) as InputMethodManager
        val on = imm.enabledInputMethodList.any { it.packageName == packageName }
        keyboardStatus.text = if (on) "✓ Turned on" else "Not turned on yet"

        val pending = getSharedPreferences("pending", MODE_PRIVATE).contains("verifier")
        val show = if (pending) android.view.View.VISIBLE else android.view.View.GONE
        claudeCode.visibility = show
        claudeFinish.visibility = show

        val claude = Logins.claude(this)
        val codex = Logins.codex(this)
        val claudeText = when {
            claude == null -> "Claude: not signed in"
            claude.refreshToken != null -> "Claude: ✓ signed in"
            claude.isFresh() -> "Claude: ✓ until " +
                DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(claude.expiresAtMs))
            else -> "Claude: expired, sign in again"
        }
        loginStatus.text = "$claudeText\nCodex: ${if (codex == null) "not signed in" else "✓ signed in"}"
        routeStatus.text = "Using: " + when (Prefs.route(this)) {
            Route.CLAUDE -> "Claude Code"
            Route.CODEX -> "Codex"
        }
    }
}
