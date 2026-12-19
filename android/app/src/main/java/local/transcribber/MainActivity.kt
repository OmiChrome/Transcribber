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

        heading("3 · Login")
        column.addView(label(
            "On your PC, copy the login file, then paste it here:\n" +
                "Claude:  wl-copy < ~/.claude/.credentials.json\n" +
                "Codex:  wl-copy < ~/.codex/auth.json\n" +
                "KDE Connect can send the clipboard to your phone.",
            13f, Palette.muted
        ))
        loginStatus = label("", 14f).also(column::addView)
        button("Paste login from clipboard") { pasteLogin() }
        button("Forget logins") { Logins.clear(this); refresh() }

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

        val claude = Logins.claude(this)
        val codex = Logins.codex(this)
        val claudeText = when {
            claude == null -> "Claude: none"
            claude.isFresh() -> "Claude: ✓ until " +
                DateFormat.getTimeInstance(DateFormat.SHORT).format(Date(claude.expiresAtMs))
            else -> "Claude: expired, paste a new one"
        }
        loginStatus.text = "$claudeText\nCodex: ${if (codex == null) "none" else "✓ saved"}"
        routeStatus.text = "Using: " + when (Prefs.route(this)) {
            Route.CLAUDE -> "Claude Code"
            Route.CODEX -> "Codex"
        }
    }
}
