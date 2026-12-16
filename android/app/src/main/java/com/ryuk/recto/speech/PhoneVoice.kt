package com.ryuk.recto.speech

import android.content.Context
import android.media.AudioAttributes
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import java.util.Locale
import java.util.MissingResourceException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull

/** The voice that came with the phone, or that its owner installed. */
class PhoneVoice(private val context: Context) : Voice {
    enum class Readiness { Ready, NoEngine, NoVoice }

    override var listener: Voice.Listener? = null
    private val main = Handler(Looper.getMainLooper())
    private var engine: TextToSpeech? = null

    /** Finds a voice for the language that works without a network. */
    suspend fun prepare(locale: Locale, speed: Float): Readiness {
        val engine = engine ?: connect() ?: return Readiness.NoEngine
        engine.setSpeechRate(speed)
        // Some engines answer with exceptions of all kinds while they start.
        val voices = runCatching { engine.voices }.getOrNull().orEmpty()
        val usable = voices.filter {
            it.locale.sharesLanguage(locale) && !it.isNetworkConnectionRequired && TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features.orEmpty()
        }
        val usual = runCatching { engine.defaultVoice }.getOrNull()
        val best = usable.firstOrNull { it.name == usual?.name }
            ?: usable.maxWithOrNull(compareBy({ it.locale.country == locale.country }, { it.quality }))
        if (best != null) return if (engine.setVoice(best) == TextToSpeech.SUCCESS) Readiness.Ready else Readiness.NoVoice
        // An engine that does not list its voices may still have one.
        if (voices.isEmpty() && engine.setLanguage(locale) >= TextToSpeech.LANG_AVAILABLE) return Readiness.Ready
        return Readiness.NoVoice
    }

    private suspend fun connect(): TextToSpeech? {
        val isReady = CompletableDeferred<Boolean>()
        val new = TextToSpeech(context) { status -> isReady.complete(status == TextToSpeech.SUCCESS) }
        if (withTimeoutOrNull(8_000) { isReady.await() } != true) {
            new.shutdown()
            return null
        }
        new.setAudioAttributes(ATTRIBUTES)
        new.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(id: String) = tell { onStart(id) }
            override fun onDone(id: String) = tell { onDone(id) }
            override fun onRangeStart(id: String, start: Int, end: Int, frame: Int) = tell { onProgress(id, start) }
            override fun onError(id: String, code: Int) = tell { onFailed(id) }

            @Deprecated("Deprecated in Java")
            override fun onError(id: String) = tell { onFailed(id) }
        })
        engine = new
        return new
    }

    private fun tell(what: Voice.Listener.() -> Unit) {
        main.post { listener?.what() }
    }

    fun setSpeed(speed: Float) {
        engine?.setSpeechRate(speed)
    }

    /** From 0 to 1, for sentences given from now on. */
    var volume = 1f

    override fun say(text: String, id: String) {
        val loudness = if (volume >= 1f) Bundle.EMPTY else Bundle().apply { putFloat(TextToSpeech.Engine.KEY_PARAM_VOLUME, volume) }
        val result = engine?.speak(text, TextToSpeech.QUEUE_ADD, loudness, id)
        if (result != TextToSpeech.SUCCESS) tell { onFailed(id) }
    }

    override fun hush() {
        engine?.stop()
    }

    /** Lets go of the engine, which is another app that would be kept running. */
    fun release() {
        engine?.shutdown()
        engine = null
    }

    companion object {
        val ATTRIBUTES: AudioAttributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build()
    }
}

/** Engines write languages with two letters or with three. */
private fun Locale.sharesLanguage(other: Locale): Boolean {
    if (language == other.language) return true
    return try {
        isO3Language == other.isO3Language
    } catch (_: MissingResourceException) {
        false
    }
}
