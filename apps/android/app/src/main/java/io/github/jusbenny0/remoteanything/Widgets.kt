package io.github.jusbenny0.remoteanything

import android.app.AlarmManager
import android.app.PendingIntent
import android.app.PendingIntent.FLAG_IMMUTABLE
import android.app.PendingIntent.FLAG_UPDATE_CURRENT
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT
import android.appwidget.AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.SizeF
import android.util.TypedValue
import android.widget.RemoteViews
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

enum class Kind(val provider: Class<out Family>) {
    MEDIA(Widget::class.java),
    LIGHT(LightWidget::class.java),
    COMPUTER(ComputerWidget::class.java),
}

/** What all widgets have in common: they show what the computer told last, and connect when they are touched. */
abstract class Family : AppWidgetProvider() {
    /** The smallest sizes in dp from which on it looks different. The first one fits everywhere. */
    abstract val sizes: List<SizeF>

    /** [wrong] is to be shown in place of the state. */
    abstract fun views(context: Context, id: Int, size: SizeF, wrong: String?): RemoteViews

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) show(context, manager, id, null)
        Widgets.look(context, goOn())
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) =
        show(context, manager, id, null)

    fun show(context: Context, manager: AppWidgetManager, id: Int, problem: Int?) {
        val lasting = if (Store(context).computer == null) R.string.pair_first else Seen(context).problem
        val wrong = (lasting ?: problem)?.let(context::getString)
        val views = if (Build.VERSION.SDK_INT >= 31) {
            RemoteViews(sizes.associateWith { views(context, id, it, wrong) })
        } else {
            val options = manager.getAppWidgetOptions(id)
            val (width, height) = options.getInt(OPTION_APPWIDGET_MIN_WIDTH) to options.getInt(OPTION_APPWIDGET_MIN_HEIGHT)
            views(context, id, sizes.last { it.width <= width && it.height <= height || it == sizes.first() }, wrong)
        }
        manager.updateAppWidget(id, views)
    }
}

object Widgets {
    /** To read what went wrong, before the state comes back. If Android stops the app first, it stays there. */
    private const val READING = 8_000L
    private val main by lazy { Handler(Looper.getMainLooper()) }
    private val again = Any()
    private val isReading = AtomicBoolean()

    fun ids(context: Context, kind: Kind): IntArray =
        AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, kind.provider))

    /** Shows what is known. What went wrong with the last touch of this [kind] is there for a moment. */
    fun tell(context: Context, kind: Kind? = null, problem: Int? = null) {
        val app = context.applicationContext
        val manager = AppWidgetManager.getInstance(app)
        for (each in Kind.entries) {
            val family = each.provider.getDeclaredConstructor().newInstance()
            for (id in ids(app, each)) family.show(app, manager, id, problem.takeIf { each == kind })
        }
        main.removeCallbacksAndMessages(again)
        if (problem != null) main.postDelayed({ tell(app) }, again, READING)
    }

    /** Asks the computer for what the widgets show. */
    fun look(context: Context, done: () -> Unit = {}) {
        val app = context.applicationContext
        if (Store(app).computer == null || Kind.entries.all { ids(app, it).isEmpty() }) return done()
        Outside.work(app, { look(app, it) }) {
            tell(app)
            done()
        }
    }

    /** Not for the main thread. */
    fun look(context: Context, link: Link) {
        val seen = Seen(context)
        if (ids(context, Kind.MEDIA).isNotEmpty() && "media" in link.permissions) {
            val playing = link.ask("media.players").optJSONArray("players")?.let(Playing::of)
            plays(context, playing)
            if (playing?.art != null && !seen.hasArt) seen.keep(link.fetch(playing.art)?.let(Art::read))
        }
        if (ids(context, Kind.LIGHT).isNotEmpty()) lamps(context, link)
    }

    /** `null` without the permission, and empty if the computer has none. */
    fun lamps(context: Context, link: Link): List<Lamp>? {
        val all = when {
            "lights" !in link.features -> emptyList()
            "lights" !in link.permissions -> null
            else -> link.ask("lights.list").optJSONArray("lights")?.let(Lamp::all).orEmpty()
        }
        Seen(context).lamps = all
        return all
    }

    /** The cover, or `null` until it is read from the file. Then the widgets are drawn again. */
    fun art(context: Context): Bitmap? {
        val seen = Seen(context)
        seen.art()?.let { return it }
        if (seen.hasArt && isReading.compareAndSet(false, true)) thread {
            seen.read()
            main.post {
                isReading.set(false)
                tell(context)
            }
        }
        return null
    }

    /** Remembers it, and takes it away again when it is surely over. The phone is not woken for that. */
    fun plays(context: Context, playing: Playing?) {
        val until = Seen(context).plays(playing)
        if (playing == null) return
        context.getSystemService(AlarmManager::class.java).set(AlarmManager.RTC, until, touch(context, Touches.SHOW))
    }

    /** A touch that [Touches] gets. */
    fun touch(context: Context, what: String, kind: Kind? = null, id: Int = 0, value: Int = 0): PendingIntent {
        // The address tells one touch from another, nobody opens it.
        val intent = Intent(what, Uri.parse("touch:$kind/$id/$value"), context, Touches::class.java)
            .addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
        return PendingIntent.getBroadcast(context, 0, intent, FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT)
    }

    fun press(context: Context, press: Press): PendingIntent {
        val intent = Intent(press.name, null, context, Presses::class.java).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
        return PendingIntent.getBroadcast(context, 0, intent, FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT)
    }

    /** Asks before it locks the computer or puts it to sleep. */
    fun rest(context: Context, press: Press? = null): PendingIntent {
        val intent = Intent(press?.name, null, context, RestActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return PendingIntent.getActivity(context, 0, intent, FLAG_IMMUTABLE)
    }

    /** Says in a window what there is no room for. */
    fun why(context: Context, text: String): PendingIntent {
        val intent = Intent(context, WhyActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra(WhyActivity.TEXT, text)
        return PendingIntent.getActivity(context, 0, intent, FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT)
    }

    fun app(context: Context): PendingIntent =
        PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), FLAG_IMMUTABLE)

    /** The state is a button too: it asks again, or opens the app if a person has to do something there. */
    fun ask(context: Context, kind: Kind): PendingIntent {
        val isStuck = Store(context).computer == null || Seen(context).problem != null
        return if (isStuck) app(context) else touch(context, Touches.LOOK, kind)
    }
}

/** A colour of the app that changes with the theme of the phone. */
fun RemoteViews.paint(context: Context, id: Int, method: String, colour: Int) {
    if (Build.VERSION.SDK_INT >= 31) setColor(id, method, colour) else setInt(id, method, context.getColor(colour))
}

/** As large as a person set it, up to [most] dp, so that it fits and stays in proportion. */
fun RemoteViews.write(context: Context, id: Int, size: Float, most: Float) {
    val metrics = context.resources.displayMetrics
    val wanted = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, size, metrics) / metrics.density
    setTextViewTextSize(id, TypedValue.COMPLEX_UNIT_DIP, minOf(wanted, most))
}

/** Touches of the widgets that are no [Press]. */
class Touches : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val (kind, id, value) = intent.data?.schemeSpecificPart?.split("/")?.takeIf { it.size == 3 } ?: return
        when (intent.action) {
            SHOW -> Widgets.tell(context)
            LOOK -> {
                val end = goOn()
                Outside.work(context, { Widgets.look(context, it) }) { problem ->
                    Widgets.tell(context, Kind.entries.find { it.name == kind }, problem)
                    end()
                }
            }
            WAKE -> {
                val end = goOn()
                Outside.wake(context) { said ->
                    Widgets.tell(context, Kind.COMPUTER, said)
                    end()
                }
            }
            else -> shine(context, intent.action ?: return, id.toIntOrNull() ?: return, value.toIntOrNull() ?: return)
        }
    }

    private fun shine(context: Context, what: String, widget: Int, value: Int) {
        val seen = Seen(context)
        val lamp = seen.lamp(widget) ?: return
        val end = goOn()
        // Only what the computer confirmed is kept and shown.
        Outside.work(context, { link ->
            // Somebody may have changed it elsewhere, and a step goes from what it is now.
            val now = if (what == LEVEL) Widgets.lamps(context, link)?.find { it.id == lamp.id } else lamp
            val change = when (what) {
                TURN -> "on" to (value == 1)
                LEVEL -> now?.let { "level" to it.step(value / 100.0) }
                SHADE -> lamp.ready.getOrNull(value)?.fields()
                else -> null
            } ?: return@work
            val told = try {
                link.ask("lights.set", "light" to lamp.id, change).optJSONObject("light")?.let(Lamp::of)
            } catch (error: Refused) {
                if (error.code != "not_found") throw error
                null
            }
            // Without an answer about it, it may be gone.
            if (told != null) seen.put(told) else Widgets.lamps(context, link)
        }) { problem ->
            Widgets.tell(context, Kind.LIGHT, problem)
            end()
        }
    }

    companion object {
        const val SHOW = "show"
        const val LOOK = "look"
        const val WAKE = "wake"
        const val TURN = "turn"
        const val LEVEL = "level"
        const val SHADE = "shade"
    }
}
