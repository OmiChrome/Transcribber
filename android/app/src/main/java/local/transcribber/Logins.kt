package local.transcribber

import android.content.Context
import java.util.Base64
import okhttp3.FormBody
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.security.MessageDigest
import java.security.SecureRandom

/** A Claude Code login. */
class ClaudeLogin(val accessToken: String, val refreshToken: String?, val expiresAtMs: Long) {
    fun isFresh(nowMs: Long = System.currentTimeMillis()) = expiresAtMs > nowMs + 60_000
}

/** A Codex (ChatGPT) login. */
class CodexLogin(
    val accessToken: String,
    val accountId: String?,
    val refreshToken: String? = null,
    val expiresAtMs: Long = Long.MAX_VALUE,
) {
    fun isFresh(nowMs: Long = System.currentTimeMillis()) = expiresAtMs > nowMs + 60_000
}

/**
 * Sign-in for both routes, the same way the official CLIs do it:
 * Claude Code 2.x (OAuth with PKCE and a code you paste back) and Codex (device code).
 * Tokens stay in the app's private storage and are never logged.
 */
object Logins {
    // Claude Code (read from @anthropic-ai/claude-code 2.0.30 cli.js and 2.1.353).
    private const val CLAUDE_CLIENT_ID = "9d1c250a-e61b-44d9-88ed-5944d1962f5e"
    private const val CLAUDE_AUTHORIZE = "https://claude.com/cai/oauth/authorize"
    private const val CLAUDE_TOKEN = "https://platform.claude.com/v1/oauth/token"
    private const val CLAUDE_REDIRECT = "https://platform.claude.com/oauth/code/callback"
    private const val CLAUDE_SCOPES =
        "org:create_api_key user:profile user:inference user:sessions:claude_code user:mcp_servers user:file_upload"

    // Codex (read from openai/codex codex-rs/login: device_code_auth.rs, server.rs, auth/manager.rs).
    private const val CODEX_CLIENT_ID = "app_EMoamEEZ73f0CkXaXp7hrann"
    private const val CODEX_ISSUER = "https://auth.openai.com"
    const val CODEX_DEVICE_PAGE = "$CODEX_ISSUER/codex/device"

    private const val PREFS = "logins"
    private val json = "application/json".toMediaType()
    private val random = SecureRandom()

    private fun prefs(c: Context) = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    // ---------- Pasted sign-in files ----------

    fun parseClaude(raw: String): ClaudeLogin? = runCatching {
        val oauth = JSONObject(raw.trim()).getJSONObject("claudeAiOauth")
        val token = oauth.getString("accessToken")
        if (token.isEmpty()) null
        else ClaudeLogin(token, oauth.optString("refreshToken").ifEmpty { null }, oauth.optLong("expiresAt", 0))
    }.getOrNull()

    fun parseCodex(raw: String): CodexLogin? = runCatching {
        val tokens = JSONObject(raw.trim()).getJSONObject("tokens")
        val token = tokens.getString("access_token")
        if (token.isEmpty()) null
        else CodexLogin(
            token,
            tokens.optString("account_id").ifEmpty { null } ?: accountIdOf(token),
            tokens.optString("refresh_token").ifEmpty { null },
            jwtExpiryMs(token),
        )
    }.getOrNull()

    /** Stores a pasted sign-in file if it is either login; returns which one, or null. */
    fun save(context: Context, raw: String): Route? {
        parseClaude(raw)?.let { store(context, it); return Route.CLAUDE }
        parseCodex(raw)?.let { store(context, it); return Route.CODEX }
        return null
    }

    // ---------- Storage ----------

    fun store(c: Context, l: ClaudeLogin) = prefs(c).edit()
        .putString("claude_access", l.accessToken)
        .putString("claude_refresh", l.refreshToken)
        .putLong("claude_expires", l.expiresAtMs)
        .apply()

    fun store(c: Context, l: CodexLogin) = prefs(c).edit()
        .putString("codex_access", l.accessToken)
        .putString("codex_account", l.accountId)
        .putString("codex_refresh", l.refreshToken)
        .putLong("codex_expires", l.expiresAtMs)
        .apply()

    fun claude(c: Context): ClaudeLogin? {
        val p = prefs(c)
        val token = p.getString("claude_access", null) ?: return null
        return ClaudeLogin(token, p.getString("claude_refresh", null), p.getLong("claude_expires", 0))
    }

    fun codex(c: Context): CodexLogin? {
        val p = prefs(c)
        val token = p.getString("codex_access", null) ?: return null
        return CodexLogin(
            token, p.getString("codex_account", null), p.getString("codex_refresh", null),
            p.getLong("codex_expires", Long.MAX_VALUE),
        )
    }

    fun clear(context: Context) = prefs(context).edit().clear().apply()

    // ---------- Fresh tokens (blocking: call off the main thread) ----------

    /** A usable Claude login, refreshed if needed; the error is a message for the user. */
    fun freshClaude(c: Context): Result<ClaudeLogin> {
        val login = claude(c) ?: return Result.failure(Exception("Not signed in to Claude. Open the Transcribber app and sign in."))
        if (login.isFresh()) return Result.success(login)
        val refresh = login.refreshToken
            ?: return Result.failure(Exception("Claude login expired. Open the Transcribber app and sign in again."))
        return runCatching {
            val body = JSONObject()
                .put("grant_type", "refresh_token")
                .put("refresh_token", refresh)
                .put("client_id", CLAUDE_CLIENT_ID)
            val answer = postJson(CLAUDE_TOKEN, body)
            claudeFromTokenResponse(answer, refresh).also { store(c, it) }
        }.recoverCatching {
            throw Exception("Claude login expired and could not be renewed (${it.message}). Sign in again in the app.")
        }
    }

    /** A usable Codex login, refreshed if needed. */
    fun freshCodex(c: Context): Result<CodexLogin> {
        val login = codex(c) ?: return Result.failure(Exception("Not signed in to Codex. Open the Transcribber app and sign in."))
        if (login.isFresh()) return Result.success(login)
        val refresh = login.refreshToken
            ?: return Result.failure(Exception("Codex login expired. Open the Transcribber app and sign in again."))
        return runCatching {
            val body = JSONObject()
                .put("client_id", CODEX_CLIENT_ID)
                .put("grant_type", "refresh_token")
                .put("refresh_token", refresh)
            codexFromTokenResponse(postJson("$CODEX_ISSUER/oauth/token", body), refresh, login.accountId)
                .also { store(c, it) }
        }.recoverCatching {
            throw Exception("Codex login expired and could not be renewed (${it.message}). Sign in again in the app.")
        }
    }

    // ---------- Claude sign-in: browser, then paste the code ----------

    class ClaudeStart(val url: String, val verifier: String, val state: String)

    fun startClaude(): ClaudeStart {
        val verifier = randomUrlSafe(32)
        val challenge = base64Url(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray()))
        val state = randomUrlSafe(32)
        val url = okhttp3.HttpUrl.Builder().scheme("https").host("claude.com")
            .addPathSegments("cai/oauth/authorize")
            .addQueryParameter("code", "true")
            .addQueryParameter("client_id", CLAUDE_CLIENT_ID)
            .addQueryParameter("response_type", "code")
            .addQueryParameter("redirect_uri", CLAUDE_REDIRECT)
            .addQueryParameter("scope", CLAUDE_SCOPES)
            .addQueryParameter("code_challenge", challenge)
            .addQueryParameter("code_challenge_method", "S256")
            .addQueryParameter("state", state)
            .build().toString()
        check(url.startsWith(CLAUDE_AUTHORIZE))
        return ClaudeStart(url, verifier, state)
    }

    /** Exchanges the pasted "code#state" for tokens and stores them. Blocking. */
    fun finishClaude(c: Context, start: ClaudeStart, pasted: String): Result<ClaudeLogin> = runCatching {
        val parts = pasted.trim().split("#")
        require(parts.size == 2 && parts[0].isNotEmpty()) { "That isn't the full code. Copy the whole code shown after sign-in." }
        require(parts[1] == start.state) { "That code belongs to another sign-in. Start again." }
        val body = JSONObject()
            .put("grant_type", "authorization_code")
            .put("code", parts[0])
            .put("redirect_uri", CLAUDE_REDIRECT)
            .put("client_id", CLAUDE_CLIENT_ID)
            .put("code_verifier", start.verifier)
            .put("state", parts[1])
        claudeFromTokenResponse(postJson(CLAUDE_TOKEN, body), null).also { store(c, it) }
    }

    // ---------- Codex sign-in: device code ----------

    class DeviceCode(val userCode: String, val deviceAuthId: String, val intervalSec: Long)

    fun startCodex(): Result<DeviceCode> = runCatching {
        val answer = postJson(
            "$CODEX_ISSUER/api/accounts/deviceauth/usercode",
            JSONObject().put("client_id", CODEX_CLIENT_ID),
        )
        DeviceCode(
            answer.optString("user_code").ifEmpty { answer.getString("usercode") },
            answer.getString("device_auth_id"),
            answer.optString("interval", "5").trim().toLongOrNull() ?: 5,
        )
    }

    /** Waits (up to 15 min) for the user to approve the code, then stores the tokens. Blocking. */
    fun finishCodex(c: Context, code: DeviceCode, cancelled: () -> Boolean): Result<CodexLogin> = runCatching {
        val deadline = System.currentTimeMillis() + 15 * 60_000
        var approved: JSONObject? = null
        while (approved == null) {
            if (cancelled()) throw Exception("Cancelled.")
            if (System.currentTimeMillis() > deadline) throw Exception("The code expired. Start again.")
            val request = Request.Builder().url("$CODEX_ISSUER/api/accounts/deviceauth/token")
                .post(
                    JSONObject().put("device_auth_id", code.deviceAuthId).put("user_code", code.userCode)
                        .toString().toRequestBody(json)
                ).build()
            http.newCall(request).execute().use { response ->
                when {
                    response.isSuccessful -> approved = JSONObject(response.body!!.string())
                    response.code == 403 || response.code == 404 -> Thread.sleep(code.intervalSec * 1000)
                    else -> throw Exception("OpenAI answered HTTP ${response.code}.")
                }
            }
        }
        val grant = approved!!
        val form = FormBody.Builder()
            .add("grant_type", "authorization_code")
            .add("code", grant.getString("authorization_code"))
            .add("redirect_uri", "$CODEX_ISSUER/deviceauth/callback")
            .add("client_id", CODEX_CLIENT_ID)
            .add("code_verifier", grant.getString("code_verifier"))
            .build()
        val tokens = http.newCall(Request.Builder().url("$CODEX_ISSUER/oauth/token").post(form).build())
            .execute().use { response ->
                if (!response.isSuccessful) throw Exception("OpenAI answered HTTP ${response.code}.")
                JSONObject(response.body!!.string())
            }
        codexFromTokenResponse(tokens, null, null).also { store(c, it) }
    }

    // ---------- Helpers ----------

    private fun claudeFromTokenResponse(answer: JSONObject, oldRefresh: String?) = ClaudeLogin(
        answer.getString("access_token"),
        answer.optString("refresh_token").ifEmpty { oldRefresh },
        System.currentTimeMillis() + answer.optLong("expires_in", 3600) * 1000,
    )

    private fun codexFromTokenResponse(answer: JSONObject, oldRefresh: String?, oldAccount: String?): CodexLogin {
        val access = answer.getString("access_token")
        val idToken = answer.optString("id_token")
        return CodexLogin(
            access,
            accountIdOf(idToken) ?: accountIdOf(access) ?: oldAccount,
            answer.optString("refresh_token").ifEmpty { oldRefresh },
            jwtExpiryMs(access),
        )
    }

    private fun postJson(url: String, body: JSONObject): JSONObject {
        val request = Request.Builder().url(url).post(body.toString().toRequestBody(json)).build()
        http.newCall(request).execute().use { response ->
            val text = response.body?.string().orEmpty()
            if (!response.isSuccessful) {
                val detail = runCatching {
                    val j = JSONObject(text)
                    j.optJSONObject("error")?.optString("message")
                        ?: j.optString("error_description").ifEmpty { j.optString("error") }
                }.getOrNull().orEmpty()
                throw Exception("HTTP ${response.code}${if (detail.isNotEmpty()) ": $detail" else ""}")
            }
            return JSONObject(text)
        }
    }

    /** The payload of a JWT, or null. */
    fun jwtPayload(token: String): JSONObject? = runCatching {
        val part = token.split(".")[1]
        JSONObject(String(Base64.getUrlDecoder().decode(part.trimEnd('='))))
    }.getOrNull()

    fun accountIdOf(token: String): String? =
        jwtPayload(token)?.optJSONObject("https://api.openai.com/auth")
            ?.optString("chatgpt_account_id")?.ifEmpty { null }

    fun jwtExpiryMs(token: String): Long =
        jwtPayload(token)?.optLong("exp", 0)?.takeIf { it > 0 }?.times(1000) ?: Long.MAX_VALUE

    private fun randomUrlSafe(bytes: Int) = base64Url(ByteArray(bytes).also(random::nextBytes))

    private fun base64Url(data: ByteArray) =
        Base64.getUrlEncoder().withoutPadding().encodeToString(data)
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
