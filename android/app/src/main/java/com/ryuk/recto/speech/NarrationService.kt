package com.ryuk.recto.speech

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.IBinder
import android.util.Log
import androidx.compose.runtime.snapshotFlow
import com.ryuk.recto.MainActivity
import com.ryuk.recto.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/** Keeps reading aloud while the screen is off, with controls on the lock screen and on headphones. */
class NarrationService : Service() {
    private val scope = CoroutineScope(Dispatchers.Main.immediate)
    private var session: MediaSession? = null
    private var watching: Job? = null
    private val hush = Hush()

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, "Reading aloud", NotificationManager.IMPORTANCE_LOW).apply { setShowBadge(false) },
        )
        session = MediaSession(this, "Recto").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = aloud?.resume() ?: Unit
                override fun onPause() = aloud?.pause() ?: Unit
                override fun onStop() = aloud?.stop() ?: Unit
            })
            isActive = true
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            TOGGLE -> aloud?.toggle()
            STOP -> aloud?.stop()
        }
        // Android insists on this after every start, even just before stopping.
        show(aloud?.narrator?.isPlaying == true)
        if (aloud?.narrator?.isActive != true) {
            end()
        } else if (intent?.action == null) {
            watching?.cancel()
            watching = scope.launch {
                snapshotFlow { aloud?.narrator?.let { it.isActive to it.isPlaying } }.collect { state ->
                    if (state?.first == true) show(state.second) else end()
                }
            }
        }
        return START_NOT_STICKY
    }

    private fun show(isPlaying: Boolean) {
        val session = session ?: return
        if (isPlaying) hush.start() else hush.pause()
        session.setMetadata(
            MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, aloud?.title.orEmpty())
                .putString(MediaMetadata.METADATA_KEY_ARTIST, aloud?.author.orEmpty())
                .build(),
        )
        session.setPlaybackState(
            PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP)
                .setState(
                    if (isPlaying) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                    PlaybackState.PLAYBACK_POSITION_UNKNOWN, if (isPlaying) 1f else 0f,
                )
                .build(),
        )
        fun action(icon: Int, label: String, what: String) = Notification.Action.Builder(
            Icon.createWithResource(this, icon), label,
            PendingIntent.getService(this, what.hashCode(), Intent(this, NarrationService::class.java).setAction(what), PendingIntent.FLAG_IMMUTABLE),
        ).build()
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_read_aloud)
            .setContentTitle(aloud?.title.orEmpty())
            .setContentText(aloud?.author.orEmpty())
            .setContentIntent(open)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOngoing(isPlaying)
            .addAction(if (isPlaying) action(R.drawable.ic_pause, "Pause", TOGGLE) else action(R.drawable.ic_play, "Go on", TOGGLE))
            .addAction(action(R.drawable.ic_stop, "Stop", STOP))
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0, 1))
            .build()
        startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
    }

    private fun end() {
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /** Swiped away from the recent apps. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        aloud?.stop()
        end()
    }

    override fun onDestroy() {
        scope.cancel()
        hush.release()
        session?.release()
        session = null
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "aloud"
        private const val TOGGLE = "toggle"
        private const val STOP = "stop"

        /** In the same process. Gone if the app was ended, and then there is nothing to go on with. */
        private var aloud: ReadAloud? = null

        fun start(context: Context, aloud: ReadAloud): Boolean {
            this.aloud = aloud
            return try {
                context.startForegroundService(Intent(context, NarrationService::class.java)) != null
            } catch (e: IllegalStateException) {
                Log.w("Recto", "cannot read aloud in the background", e)
                false
            }
        }
    }
}
