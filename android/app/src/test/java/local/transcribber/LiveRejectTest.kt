package local.transcribber

import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** Calls the real endpoints with a fake login; runs only with TRANSCRIBBER_LIVE=1. */
class LiveRejectTest {
    private class Collect : Listener {
        val errors = mutableListOf<String>()
        val done = CountDownLatch(1)
        override fun interim(text: String) {}
        override fun final(text: String) {}
        override fun error(message: String) { errors += message }
        override fun done() = done.countDown()
    }

    @Test
    fun fakeLoginsAreRejectedCleanly() {
        assumeTrue(System.getenv("TRANSCRIBBER_LIVE") == "1")
        val claude = Collect()
        val stream = ClaudeTranscription(ClaudeLogin("fake", null, Long.MAX_VALUE), "en", claude)
        stream.audio(ShortArray(1600))
        assertTrue(claude.done.await(15, TimeUnit.SECONDS))
        assertTrue(claude.errors.toString(), claude.errors.single().contains("rejected"))

        val codex = Collect()
        val upload = CodexTranscription(CodexLogin("fake", null), codex)
        upload.audio(ShortArray(16_000))
        upload.finish()
        assertTrue(codex.done.await(30, TimeUnit.SECONDS))
        assertTrue(codex.errors.toString(), codex.errors.single().contains("rejected"))
    }

    @Test
    fun codexDeviceCodeIsIssued() {
        assumeTrue(System.getenv("TRANSCRIBBER_LIVE") == "1")
        val code = Logins.startCodex().getOrThrow()
        assertTrue(code.userCode.length >= 6)
        assertTrue(code.intervalSec in 1..60)
    }
}
