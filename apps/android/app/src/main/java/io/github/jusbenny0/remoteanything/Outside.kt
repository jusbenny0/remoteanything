package io.github.jusbenny0.remoteanything

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.io.IOException
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/** What can be done without the page. */
enum class Press(val type: String, val field: Pair<String, Any>) {
    PLAY_PAUSE("media.control", "command" to "play_pause"),
    PLAY("media.control", "command" to "play"),
    PAUSE("media.control", "command" to "pause"),
    NEXT("media.control", "command" to "next"),
    PREVIOUS("media.control", "command" to "previous"),
    QUIETER("volume.set", "delta" to -0.05),
    LOUDER("volume.set", "delta" to 0.05),
    LOCK("power", "action" to "lock"),
    SLEEP("power", "action" to "suspend"),
}

/** Presses from the widget, the tile and the notification, one after another. */
object Outside {
    /** Several presses in a row share a connection. After a longer pause Android may have stopped the app. */
    private const val PAUSE = 8_000L
    /** For a player to do what it was told. */
    private const val SETTLING = 700L
    private val worker = Executors.newSingleThreadExecutor()
    /** How much of [work] is not done yet. */
    private val works = AtomicInteger()
    private val main by lazy { Handler(Looper.getMainLooper()) }
    private var link: Link? = null
    private var owner: String? = null
    private var usedAt = 0L

    /** The connection of the notification, while it has one. */
    @Volatile var live: Link? = null

    /** For the main thread only, where presses come from too. */
    val buttons = Buttons()

    /** Tells on the main thread what went wrong, or `null`. */
    fun press(context: Context, press: Press, done: (problem: Int?) -> Unit) {
        val app = context.applicationContext
        buttons.pressed(press, SystemClock.elapsedRealtime())
        work(app, { link ->
            try {
                link.ask(press.type, press.field)
            } catch (error: IOException) {
                // A computer that falls asleep may not manage to answer.
                if (error is Refused || press != Press.SLEEP) throw error
            }
            if (press == Press.SLEEP) Seen(app).answered(false)
            // A player needs a moment. The last of several presses is enough.
            if (press.type == "media.control" && works.get() == 1) {
                Thread.sleep(SETTLING)
                Widgets.look(app, link)
            }
        }, done)
    }

    /** Does something with a connection, after all that was wanted before. [done] gets what went wrong, on the main thread. */
    fun work(context: Context, what: (Link) -> Unit, done: (problem: Int?) -> Unit) {
        val app = context.applicationContext
        works.incrementAndGet()
        worker.execute {
            val seen = Seen(app)
            if (seen.art() == null) seen.read()
            val problem = try {
                val link = connected(app)
                seen.answered(true)
                seen.problem = null
                what(link)
                null
            } catch (error: IOException) {
                explain(error).also {
                    if (it == R.string.lost) seen.answered(false)
                    if (Seen.isLasting(it)) seen.problem = it
                }
            }
            works.decrementAndGet()
            main.post { done(problem) }
        }
    }

    /** Sends the signal that wakes the computer. [done] gets what came of it, on the main thread. */
    fun wake(context: Context, done: (said: Int) -> Unit) {
        val app = context.applicationContext
        worker.execute {
            val said = try {
                val wake = Wake(app)
                Store(app).computer?.let(wake::sleeper)?.let(wake::send)
                R.string.signal_sent
            } catch (_: NotAtHome) {
                R.string.only_home
            } catch (_: IOException) {
                R.string.not_sent
            }
            main.post { done(said) }
        }
    }

    private fun connected(app: Context): Link {
        live?.takeIf { !it.isOver }?.let { return it }
        val computer = Store(app).computer ?: throw Unpaired()
        val now = SystemClock.elapsedRealtime()
        val old = link
        if (old == null || old.isOver || owner != computer.origin || now - usedAt > PAUSE) {
            old?.close()
            link = null
            link = Link.open(app, computer)
            owner = computer.origin
        }
        usedAt = SystemClock.elapsedRealtime()
        main.postDelayed({ worker.execute(::rest) }, PAUSE + 100)
        return link!!
    }

    private fun rest() {
        if (SystemClock.elapsedRealtime() - usedAt < PAUSE) return
        link?.close()
        link = null
    }

    /** The name of the computer, or `null` without one. */
    fun name(context: Context): String? =
        Store(context).computer?.let { Wake(context).name(it) ?: context.getString(R.string.computer) }

    fun explain(error: IOException): Int = when {
        error is Unguarded -> R.string.old_webview
        error is Unpaired -> R.string.pair_first
        error is Refused && error.code == "unauthorized" -> R.string.pair_again
        error is Refused && error.code == "forbidden" -> R.string.not_allowed
        error is Refused && error.code == "not_found" -> R.string.nothing_plays
        error is Refused -> R.string.refused
        else -> R.string.lost
    }
}

/** Lets a receiver work until the returned function is called. */
fun BroadcastReceiver.goOn(): () -> Unit {
    val result = goAsync()
    val isDone = AtomicBoolean()
    val end = { if (isDone.compareAndSet(false, true)) result.finish() }
    // The system does not wait for longer. The work itself goes on.
    Handler(Looper.getMainLooper()).postDelayed({ end() }, 8_500)
    return end
}

/** Buttons of the widget and of the notification. Nothing that ends the work at the computer goes through here. */
class Presses : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val press = ALLOWED.find { it.name == intent.action } ?: return
        val end = goOn()
        Outside.press(context, press) { problem ->
            Widgets.tell(context, Kind.MEDIA, problem)
            end()
        }
    }

    companion object {
        val ALLOWED = Press.entries - Press.LOCK - Press.SLEEP
    }
}
