package io.github.jusbenny0.remoteanything

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.AudioPlaybackConfiguration
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.content.edit
import java.io.IOException
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONObject

/** What plays at the computer. */
data class Playing(val title: String?, val artist: String?, val isPlaying: Boolean, val position: Long, val length: Long, val art: String? = null) {
    companion object {
        private const val LONGEST = 100

        /** The one that a command without a player goes to: the one that plays, else a paused one. */
        fun of(players: JSONArray): Playing? {
            val all = List(players.length()) { players.getJSONObject(it) }
            val one = all.find { it.optString("status") == "playing" } ?: all.find { it.optString("status") == "paused" } ?: return null
            val artists = one.optJSONArray("artists")
            return Playing(
                title = Wake.tidy(one.optString("title"), LONGEST).ifEmpty { Wake.tidy(one.optString("name"), LONGEST) },
                artist = artists?.let { list -> List(list.length()) { list.getString(it) }.joinToString(", ") }?.let { Wake.tidy(it, LONGEST) }?.ifEmpty { null },
                isPlaying = one.optString("status") == "playing",
                position = one.optLong("position_ms", PlaybackState.PLAYBACK_POSITION_UNKNOWN),
                length = one.optLong("length_ms", -1),
                art = one.optString("art_url").ifEmpty { null },
            )
        }
    }
}

/**
 * The notification that controls media, also on the locked screen. Turned on in
 * [OutsideActivity]. It is connected only while the screen is on: nobody sees it
 * otherwise, and the phone can sleep. If the computer stays away it stops trying
 * until the screen goes on again or the network changes.
 */
class MediaService : Service() {
    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private lateinit var session: MediaSession
    private var computer: Computer? = null
    /** Counts connections, so that late news of an old one is dropped. For the main thread only, as all here. */
    private var turn = 0
    private var link: Link? = null
    private var failures = 0
    private var playing: Playing? = null
    private var readAt = 0L
    private var hasVolume = false
    private var problem: Int? = null
    private var isEnded = false
    /** At the start it tells about the networks there are, which is no news. */
    private val networks by lazy { Networks(this) { if (link != null) link?.refresh() else if (failures > 0) connect() } }

    /** Hears about the sound of the phone, not of the computer. */
    private val sound = object : AudioManager.AudioPlaybackCallback() {
        override fun onPlaybackConfigChanged(configs: List<AudioPlaybackConfiguration>) {
            Outside.buttons.phone(configs.any { it.audioAttributes.usage in MUSIC })
            offer()
        }
    }

    private val screen = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            failures = 0
            if (intent.action == Intent.ACTION_SCREEN_ON) connect() else disconnect()
        }
    }

    override fun onBind(intent: Intent?) = null

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(CHANNEL, getString(R.string.channel), NotificationManager.IMPORTANCE_LOW)
        channel.setShowBadge(false)
        channel.lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        session = MediaSession(this, "media")
        session.setSessionActivity(Widgets.app(this))
        session.setCallback(object : MediaSession.Callback() {
            /** Only from headphones and the like. The notification calls the others itself. */
            override fun onMediaButtonEvent(intent: Intent) = isOffered() && super.onMediaButtonEvent(intent)
            override fun onPlay() = press(Press.PLAY)
            override fun onPause() = press(Press.PAUSE)
            override fun onSkipToNext() = press(Press.NEXT)
            override fun onSkipToPrevious() = press(Press.PREVIOUS)
            override fun onCustomAction(action: String, extras: Bundle?) {
                Presses.ALLOWED.find { it.name == action }?.let(::press)
            }
        }, main)
        getSystemService(AudioManager::class.java).run {
            registerAudioPlaybackCallback(sound, main)
            sound.onPlaybackConfigChanged(activePlaybackConfigurations)
        }
        networks.start()
        registerReceiver(screen, IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(Intent.ACTION_SCREEN_OFF) })
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val known = Store(this).computer
        val isAllowed = try {
            startForeground(1, notification(), FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
            true
        } catch (_: IllegalStateException) {
            // Android has started it again by itself and does not let it show anything.
            false
        }
        if (!isAllowed || known == null || !isWanted(this)) {
            stopSelf()
            return START_NOT_STICKY
        }
        // More addresses of the same one are for the next connection.
        if (known.origin != computer?.origin) disconnect()
        computer = known
        if (link == null) connect()
        return START_STICKY
    }

    override fun onDestroy() {
        isEnded = true
        unregisterReceiver(screen)
        getSystemService(AudioManager::class.java).unregisterAudioPlaybackCallback(sound)
        networks.stop()
        disconnect()
        worker.shutdown()
        session.release()
        super.onDestroy()
    }

    private fun press(press: Press) = Outside.press(this, press) { wrong ->
        // A lost connection is told by the connection itself.
        if (!isEnded && wrong != null && wrong != R.string.lost) show(wrong)
    }

    private fun disconnect() {
        turn++
        main.removeCallbacksAndMessages(RETRY)
        val old = link ?: return
        link = null
        Outside.live = null
        offer()
        worker.execute(old::close)
    }

    /** Without a connection nobody knows whether the computer still plays. */
    private fun isOffered() = link != null && Outside.buttons.areForComputer

    /** An active session may get the buttons of headphones, so music of the phone could not be controlled. */
    private fun offer() {
        session.isActive = isOffered()
    }

    private fun connect() {
        val computer = computer ?: return
        if (isEnded || !getSystemService(PowerManager::class.java).isInteractive) return
        disconnect()
        val now = turn
        /** Runs on the main thread, unless there is another connection by then. */
        fun later(what: () -> Unit) = main.post { if (now == turn && !isEnded) what() }
        val events = object : Link.Events {
            override fun event(data: JSONObject) {
                val players = data.optJSONArray("players") ?: return
                val new = Playing.of(players)
                later {
                    playing = new
                    readAt = SystemClock.elapsedRealtime()
                    Outside.buttons.seen(new, readAt)
                    Widgets.plays(this@MediaService, new)
                    Widgets.tell(this@MediaService)
                    show(null)
                }
            }

            override fun ended() { later { link = null; Outside.live = null; retry(null) } }
        }
        worker.execute {
            try {
                val opened = Link.open(this, computer, events)
                if ("media" !in opened.permissions) {
                    opened.close()
                    throw Refused("forbidden")
                }
                later { link = opened; Outside.live = opened; failures = 0; hasVolume = "audio" in opened.permissions; show(null) }
                if ("watch" in opened.features && "player" in opened.features) {
                    opened.ask("watch", "topics" to JSONArray(listOf("players")))
                }
                // The screen may have gone off meanwhile, and nobody else knows about this connection.
                main.post { if (link !== opened) worker.execute(opened::close) }
            } catch (error: IOException) {
                val why = Outside.explain(error)
                later { if (why == R.string.lost || why == R.string.refused) retry(why) else give(why) }
            }
        }
    }

    /** Trying again would not help, a person has to do something first. The next start of the app tries again. */
    private fun give(why: Int) {
        disconnect()
        playing = null
        show(why)
    }

    private fun retry(why: Int?) {
        val pause = PAUSES.getOrNull(failures++)
        if (why != null || pause == null) {
            playing = null
            show(why ?: R.string.lost)
        }
        if (pause != null) main.postDelayed(::connect, RETRY, pause)
    }

    /** No permission is asked for: a notification of a media session does not need it, and any other can stay away. */
    @SuppressLint("NotificationPermission")
    private fun show(problem: Int?) {
        this.problem = problem
        getSystemService(NotificationManager::class.java).notify(1, notification())
    }

    private fun notification(): Notification {
        val name = Outside.name(this) ?: getString(R.string.app_name)
        val now = playing
        val title = now?.title ?: name
        val text = when {
            problem != null -> getString(problem!!)
            now != null -> now.artist ?: name
            link == null -> getString(R.string.connecting)
            else -> getString(R.string.nothing_plays)
        }
        session.setMetadata(
            MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, text)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, now?.length ?: -1).build(),
        )
        val state = PlaybackState.Builder().setActions(
            PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS,
        )
        val kind = if (now?.isPlaying == true) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED
        val position = now?.position ?: PlaybackState.PLAYBACK_POSITION_UNKNOWN
        state.setState(kind, position, if (kind == PlaybackState.STATE_PLAYING) 1f else 0f, readAt)
        if (hasVolume) {
            state.addCustomAction(Press.QUIETER.name, getString(R.string.quieter), R.drawable.quieter)
            state.addCustomAction(Press.LOUDER.name, getString(R.string.louder), R.drawable.louder)
        }
        session.setPlaybackState(state.build())
        // While the computer is away, this is an ordinary notification that can be put aside.
        val isThere = link != null || now != null
        offer()
        val style = Notification.MediaStyle().setMediaSession(session.sessionToken)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.play_pause)
            .setColor(getColor(R.color.accent))
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(Widgets.app(this))
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .apply {
                if (!isThere) return@apply
                val isPlaying = kind == PlaybackState.STATE_PLAYING
                addAction(action(R.drawable.previous, R.string.previous, Press.PREVIOUS))
                if (isPlaying) addAction(action(R.drawable.pause, R.string.pause, Press.PAUSE))
                else addAction(action(R.drawable.play, R.string.play, Press.PLAY))
                addAction(action(R.drawable.next, R.string.next, Press.NEXT))
                setStyle(style.setShowActionsInCompactView(0, 1, 2))
            }
            .build()
    }

    private fun action(icon: Int, label: Int, press: Press) =
        Notification.Action.Builder(Icon.createWithResource(this, icon), getString(label), Widgets.press(this, press)).build()

    companion object {
        private const val CHANNEL = "media"
        private val RETRY = Any()
        /** Not the sounds of keys, calls and messages. */
        private val MUSIC = setOf(AudioAttributes.USAGE_MEDIA, AudioAttributes.USAGE_GAME, AudioAttributes.USAGE_UNKNOWN)
        private val PAUSES = longArrayOf(1_000, 3_000, 10_000, 30_000)

        private fun settings(context: Context) = context.getSharedPreferences("outside", MODE_PRIVATE)

        /** Off until a person turns it on. */
        fun isWanted(context: Context) = settings(context).getBoolean("notification", false)

        fun want(context: Context, wanted: Boolean) {
            settings(context).edit { putBoolean("notification", wanted) }
            if (wanted) start(context) else stop(context)
        }

        /** Only while the app is in front, Android does not allow it otherwise. */
        fun start(context: Context) {
            if (isWanted(context) && Store(context).computer != null) {
                context.startForegroundService(Intent(context, MediaService::class.java))
            }
        }

        fun stop(context: Context) = context.stopService(Intent(context, MediaService::class.java))
    }
}
