package local.transcribber

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test
import okhttp3.HttpUrl.Companion.toHttpUrl

class LogicTest {
    @Test
    fun readsClaudeLogin() {
        val login = Logins.parseClaude("""{"claudeAiOauth":{"accessToken":"t","expiresAt":2000000}}""")
        assertNotNull(login)
        assertEquals("t", login!!.accessToken)
        assertEquals(true, login.isFresh(nowMs = 1_000))
        assertEquals(false, login.isFresh(nowMs = 2_000_000))
        assertNull(Logins.parseClaude("""{"tokens":{"access_token":"x"}}"""))
    }

    @Test
    fun readsCodexLogin() {
        val login = Logins.parseCodex("""{"tokens":{"access_token":"x","account_id":"a"}}""")
        assertEquals("x", login!!.accessToken)
        assertEquals("a", login.accountId)
        assertNull(Logins.parseCodex("not json"))
    }

    @Test
    fun parsesClaudeMessages() {
        assertEquals(
            ClaudeMessage.Text("hello", false),
            ClaudeMessage.parse("""{"type":"TranscriptInterim","data":"hello"}""")
        )
        assertEquals(
            ClaudeMessage.Text("hello.", true),
            ClaudeMessage.parse("""{"type":"TranscriptText","data":"hello."}""")
        )
        assertEquals(
            ClaudeMessage.Error("bad"),
            ClaudeMessage.parse("""{"type":"TranscriptError","description":"bad"}""")
        )
        assertEquals(ClaudeMessage.Other, ClaudeMessage.parse("""{"type":"TranscriptEndpoint"}"""))
    }

    @Test
    fun buildsWav() {
        val wav = wavBytes(shortArrayOf(1, -1))
        assertEquals(48, wav.size)
        assertEquals("RIFF", String(wav, 0, 4))
        assertEquals("data", String(wav, 36, 4))
    }
}

class SignInTest {
    private fun jwt(payload: String) = "x." +
        java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(payload.toByteArray()) + ".y"

    @Test
    fun readsCodexAccountAndExpiryFromJwt() {
        val token = jwt("""{"exp":2000,"https://api.openai.com/auth":{"chatgpt_account_id":"acc"}}""")
        assertEquals("acc", Logins.accountIdOf(token))
        assertEquals(2_000_000L, Logins.jwtExpiryMs(token))
        assertEquals(Long.MAX_VALUE, Logins.jwtExpiryMs("not-a-jwt"))
    }

    @Test
    fun claudeSignInUrlHasPkceAndState() {
        val start = Logins.startClaude()
        val url = start.url.toHttpUrl()
        assertEquals("claude.com", url.host)
        assertEquals("/cai/oauth/authorize", url.encodedPath)
        assertEquals("S256", url.queryParameter("code_challenge_method"))
        assertEquals(start.state, url.queryParameter("state"))
        val expected = java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(
            java.security.MessageDigest.getInstance("SHA-256").digest(start.verifier.toByteArray())
        )
        assertEquals(expected, url.queryParameter("code_challenge"))
        assertEquals("https://platform.claude.com/oauth/code/callback", url.queryParameter("redirect_uri"))
    }


    @Test
    fun pastedFilesKeepRefreshTokens() {
        val claude = Logins.parseClaude("""{"claudeAiOauth":{"accessToken":"a","refreshToken":"r","expiresAt":1}}""")
        assertEquals("r", claude!!.refreshToken)
        val codex = Logins.parseCodex("""{"tokens":{"access_token":"a","refresh_token":"r","account_id":"id"}}""")
        assertEquals("r", codex!!.refreshToken)
    }
}
