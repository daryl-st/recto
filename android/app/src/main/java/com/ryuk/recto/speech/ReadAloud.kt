package com.ryuk.recto.speech

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.ryuk.recto.data.Settings
import com.ryuk.recto.ui.OpenBook
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Why there is nothing to hear. */
enum class Silence { NoEngine, NoVoice, NothingToRead }

/** Reading aloud as a whole: the voice, the sound of other apps, and the controls outside the app. */
class ReadAloud(
    private val context: Context,
    private val scope: CoroutineScope,
    private val settings: Settings,
    slide: () -> Boolean,
    private val onSilence: (Silence, Locale) -> Unit,
) {
    private val voice = PhoneVoice(context)
    val narrator = Narrator(scope, voice, slide) { hasFailed ->
        val locale = locale
        stop()
        if (hasFailed) onSilence(Silence.NothingToRead, locale)
    }
    var title = ""
        private set
    var author = ""
        private set
    var isPreparing by mutableStateOf(false)
        private set
    private var locale = Locale.getDefault()
    private var preparing: Job? = null

    /** When reading stops by itself, in [SystemClock.elapsedRealtime]; null for never. */
    var sleepAt by mutableStateOf<Long?>(null)
        private set
    private var sleeping: Job? = null
    private var leaving: Job? = null

    private val audio = context.getSystemService(AudioManager::class.java)
    private var resumesLater = false
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(PhoneVoice.ATTRIBUTES)
        // Speech under other speech cannot be followed, so it stops instead of getting quieter.
        .setWillPauseWhenDucked(true)
        .setOnAudioFocusChangeListener(::onFocus)
        .build()

    /** Headphones were pulled out. */
    private val noisy = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = pause()
    }
    private var listensToNoise = false

    fun start(reader: OpenBook) {
        stop()
        title = reader.info.title
        author = reader.info.authors.joinToString(", ")
        locale = reader.info.language?.takeIf { it.isNotBlank() && it != "und" }?.let(Locale::forLanguageTag)?.takeIf { it.language.isNotEmpty() }
            ?: Locale.getDefault()
        isPreparing = true
        preparing = scope.launch {
            val started = System.nanoTime()
            val readiness = voice.prepare(locale, settings.speed)
            isPreparing = false
            Log.i("RectoPerf", "voice $readiness after ${(System.nanoTime() - started) / 1_000_000} ms")
            if (readiness != PhoneVoice.Readiness.Ready) {
                voice.release()
                return@launch onSilence(if (readiness == PhoneVoice.Readiness.NoEngine) Silence.NoEngine else Silence.NoVoice, locale)
            }
            if (!listen()) return@launch
            narrator.start(reader, locale)
            // Android refuses if the app was left while the voice was getting ready.
            if (!NarrationService.start(context, this@ReadAloud)) stop()
        }
    }

    /** Asks other apps to be quiet. Refused during a call. */
    private fun listen(): Boolean {
        if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) return false
        if (!listensToNoise) context.registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
        listensToNoise = true
        leaving?.cancel()
        resumesLater = false
        return true
    }

    private fun quiet() {
        audio.abandonAudioFocusRequest(focus)
        if (listensToNoise) context.unregisterReceiver(noisy)
        listensToNoise = false
    }

    fun toggle() = if (narrator.isPlaying) pause() else resume()

    fun pause() {
        if (!narrator.isActive) return
        resumesLater = false
        hold()
        quiet()
    }

    private fun hold() {
        narrator.pause()
        leaving?.cancel()
        // Forgotten in the background, it should not stay around for ever.
        leaving = scope.launch {
            delay(PATIENCE)
            stop()
        }
    }

    fun resume() {
        if (narrator.isActive && !narrator.isPlaying && listen()) narrator.resume()
    }

    fun stop() {
        preparing?.cancel()
        leaving?.cancel()
        sleeping?.cancel()
        sleepAt = null
        isPreparing = false
        narrator.stop()
        quiet()
        voice.release()
    }

    /** Off, then 15, 30 and 60 minutes, then off again. */
    fun nextTimer() {
        val left = sleepAt?.let { it - SystemClock.elapsedRealtime() }
        val next = TIMERS.firstOrNull { left == null || it > left + 60_000 }
        sleeping?.cancel()
        sleepAt = next?.let { SystemClock.elapsedRealtime() + it }
        if (next != null) sleeping = scope.launch {
            delay(next)
            sleepAt = null
            pause()
        }
    }

    fun nextSpeed() {
        settings.chooseSpeed(SPEEDS.firstOrNull { it > settings.speed + 0.01f } ?: SPEEDS.first())
        voice.setSpeed(settings.speed)
        narrator.refresh()
    }

    private fun onFocus(change: Int) {
        when (change) {
            AudioManager.AUDIOFOCUS_GAIN -> if (resumesLater) resume()
            AudioManager.AUDIOFOCUS_LOSS -> pause()
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> if (narrator.isPlaying) {
                hold()
                resumesLater = true
            }
        }
    }

    private companion object {
        val SPEEDS = listOf(0.8f, 1f, 1.2f, 1.4f, 1.6f, 2f)
        const val PATIENCE = 10 * 60_000L
        val TIMERS = listOf(15, 30, 60).map { it * 60_000L }
    }
}
