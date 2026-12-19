package local.transcribber

import android.content.Context
import org.json.JSONObject

/** A Claude Code login: the access token from ~/.claude/.credentials.json. */
class ClaudeLogin(val accessToken: String, val expiresAtMs: Long) {
    fun isFresh(nowMs: Long = System.currentTimeMillis()) = expiresAtMs > nowMs + 60_000
}

/** A Codex (ChatGPT) login: the tokens from ~/.codex/auth.json. */
class CodexLogin(val accessToken: String, val accountId: String?)

/** Reads and stores the pasted sign-in files. Tokens are never logged. */
object Logins {
    private const val PREFS = "logins"

    fun parseClaude(raw: String): ClaudeLogin? = runCatching {
        val oauth = JSONObject(raw.trim()).getJSONObject("claudeAiOauth")
        val token = oauth.getString("accessToken")
        if (token.isEmpty()) null else ClaudeLogin(token, oauth.optLong("expiresAt", 0))
    }.getOrNull()

    fun parseCodex(raw: String): CodexLogin? = runCatching {
        val tokens = JSONObject(raw.trim()).getJSONObject("tokens")
        val token = tokens.getString("access_token")
        val account = tokens.optString("account_id").ifEmpty { null }
        if (token.isEmpty()) null else CodexLogin(token, account)
    }.getOrNull()

    /** Stores a pasted file if it is either login; returns which one, or null. */
    fun save(context: Context, raw: String): Route? {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return when {
            parseClaude(raw) != null -> {
                prefs.edit().putString("claude", raw.trim()).apply(); Route.CLAUDE
            }
            parseCodex(raw) != null -> {
                prefs.edit().putString("codex", raw.trim()).apply(); Route.CODEX
            }
            else -> null
        }
    }

    fun claude(context: Context): ClaudeLogin? =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("claude", null)
            ?.let(::parseClaude)

    fun codex(context: Context): CodexLogin? =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("codex", null)
            ?.let(::parseCodex)

    fun clear(context: Context) =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().clear().apply()
}

enum class Route { CLAUDE, CODEX }

/** User settings. */
object Prefs {
    private fun p(c: Context) = c.getSharedPreferences("settings", Context.MODE_PRIVATE)
    fun route(c: Context): Route = runCatching { Route.valueOf(p(c).getString("route", "CLAUDE")!!) }
        .getOrDefault(Route.CLAUDE)
    fun setRoute(c: Context, r: Route) = p(c).edit().putString("route", r.name).apply()
    fun language(c: Context): String = p(c).getString("language", "en")!!
    fun setLanguage(c: Context, l: String) = p(c).edit().putString("language", l).apply()
    fun enterAfter(c: Context): Boolean = p(c).getBoolean("enter", false)
    fun setEnterAfter(c: Context, v: Boolean) = p(c).edit().putBoolean("enter", v).apply()
}
