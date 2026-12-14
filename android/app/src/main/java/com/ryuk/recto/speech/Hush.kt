package com.ryuk.recto.speech

import android.media.AudioFormat
import android.media.AudioTrack
import android.util.Log

/**
 * Plays silence. Android gives the buttons of headphones to the app that was
 * heard last, and a voice is heard from its own app, not from this one.
 */
class Hush {
    private var track: AudioTrack? = null

    fun start() {
        val track = track ?: create()?.also { track = it } ?: return
        if (track.playState != AudioTrack.PLAYSTATE_PLAYING) track.play()
    }

    fun pause() {
        track?.pause()
    }

    fun release() {
        track?.release()
        track = null
    }

    private fun create(): AudioTrack? {
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(RATE).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build()
        return try {
            val new = AudioTrack.Builder().setAudioAttributes(PhoneVoice.ATTRIBUTES).setAudioFormat(format)
                .setTransferMode(AudioTrack.MODE_STATIC).setBufferSizeInBytes(RATE * 2).build()
            new.write(ShortArray(RATE), 0, RATE)
            new.setLoopPoints(0, RATE, -1)
            new
        } catch (e: UnsupportedOperationException) {
            // Only the buttons are lost.
            Log.w("Recto", "no silence", e)
            null
        }
    }

    private companion object {
        const val RATE = 8_000
    }
}
