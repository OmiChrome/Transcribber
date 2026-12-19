package local.transcribber

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs

const val SAMPLE_RATE = 16_000

/** Records 16 kHz mono PCM16 on its own thread and hands out 100 ms chunks. */
class Recorder(private val onChunk: (ShortArray) -> Unit, private val onLevel: (Float) -> Unit) {
    @Volatile private var running = false
    private var thread: Thread? = null

    /** False when the microphone could not be opened. */
    @SuppressLint("MissingPermission")
    fun start(): Boolean {
        val min = AudioRecord.getMinBufferSize(
            SAMPLE_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT
        )
        val record = runCatching {
            AudioRecord(
                MediaRecorder.AudioSource.VOICE_RECOGNITION, SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT,
                maxOf(min, SAMPLE_RATE)
            )
        }.getOrNull() ?: return false
        if (record.state != AudioRecord.STATE_INITIALIZED) {
            record.release(); return false
        }
        record.startRecording()
        running = true
        thread = Thread {
            val chunk = ShortArray(SAMPLE_RATE / 10)
            while (running) {
                val n = record.read(chunk, 0, chunk.size)
                if (n > 0) {
                    val part = chunk.copyOf(n)
                    onLevel(part.maxOf { abs(it.toInt()) } / 32768f)
                    onChunk(part)
                }
            }
            record.stop()
            record.release()
        }.apply { name = "recorder"; start() }
        return true
    }

    fun stop() {
        running = false
        thread?.join(1_000)
        thread = null
    }
}

fun pcmBytes(samples: ShortArray): ByteArray {
    val buf = ByteBuffer.allocate(samples.size * 2).order(ByteOrder.LITTLE_ENDIAN)
    samples.forEach { buf.putShort(it) }
    return buf.array()
}

/** A 16-bit mono PCM WAV file. */
fun wavBytes(samples: ShortArray, rate: Int = SAMPLE_RATE): ByteArray {
    val data = pcmBytes(samples)
    val header = ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN).apply {
        put("RIFF".toByteArray()); putInt(36 + data.size); put("WAVE".toByteArray())
        put("fmt ".toByteArray()); putInt(16); putShort(1); putShort(1)
        putInt(rate); putInt(rate * 2); putShort(2); putShort(16)
        put("data".toByteArray()); putInt(data.size)
    }
    return ByteArrayOutputStream().apply { write(header.array()); write(data) }.toByteArray()
}
