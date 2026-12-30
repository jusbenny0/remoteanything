package io.github.jusbenny0.remoteanything

import android.app.PendingIntent
import android.app.PendingIntent.FLAG_IMMUTABLE
import android.app.PendingIntent.FLAG_UPDATE_CURRENT
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import androidx.core.content.edit

/**
 * Media, volume and sleep on the home screen. It shows no state, because it keeps
 * no connection. In one row there is room for the buttons only, and they always stay.
 */
class Widget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) manager.updateAppWidget(id, views(context, manager, id))
        val computer = Store(context).computer ?: return
        if (Wake(context).name(computer) == null) Outside.meet(context, goOn())
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) =
        manager.updateAppWidget(id, views(context, manager, id))

    companion object {
        /** From this height on, in dp, the name fits above the buttons. */
        private const val HIGH = 104
        /** How long it tells what may be over by itself. If Android stops the app first, it stays there. */
        private const val READING = 8_000L
        private val main by lazy { Handler(Looper.getMainLooper()) }
        private val again = Any()

        /** A person has to do something about these, so they stay until the computer lets the phone in. */
        private val LASTING = mapOf("pair" to R.string.pair_first, "again" to R.string.pair_again, "webview" to R.string.old_webview)

        private fun saved(context: Context) = context.getSharedPreferences("widget", Context.MODE_PRIVATE)

        /** Why the computer does not let the phone in, as far as is known. */
        fun lasting(context: Context): Int? = LASTING[saved(context).getString("problem", null)]

        fun isLasting(problem: Int) = problem in LASTING.values

        /** Shows what went wrong, or that all is well. */
        fun tell(context: Context, problem: Int?) {
            val lasting = LASTING.entries.find { it.value == problem }?.key
            if (problem == null || lasting != null) saved(context).edit { putString("problem", lasting) }
            main.removeCallbacksAndMessages(again)
            show(context, problem)
            if (problem != null && lasting == null) main.postDelayed({ show(context, null) }, again, READING)
        }

        /** Draws it anew, with what went wrong just now. */
        fun show(context: Context, problem: Int?) {
            val app = context.applicationContext
            val manager = AppWidgetManager.getInstance(app)
            for (id in manager.getAppWidgetIds(ComponentName(app, Widget::class.java))) {
                manager.updateAppWidget(id, views(app, manager, id, problem))
            }
        }

        fun intent(context: Context, press: Press): PendingIntent {
            val intent = Intent(press.name, null, context, Presses::class.java).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
            return PendingIntent.getBroadcast(context, 0, intent, FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT)
        }

        fun app(context: Context): PendingIntent =
            PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), FLAG_IMMUTABLE)

        private fun views(context: Context, manager: AppWidgetManager, id: Int, problem: Int? = null): RemoteViews {
            val name = Outside.name(context)
            val wrong = (problem ?: lasting(context) ?: R.string.pair_first.takeIf { name == null })?.let(context::getString)
            val row = buttons(context, R.layout.widget_row).apply {
                setViewVisibility(R.id.why, if (wrong != null) View.VISIBLE else View.GONE)
                setContentDescription(R.id.why, wrong)
                val why = Intent(context, WhyActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra(WhyActivity.TEXT, wrong)
                setOnClickPendingIntent(R.id.why, PendingIntent.getActivity(context, 0, why, FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT))
            }
            val high = buttons(context, R.layout.widget).apply {
                setTextViewText(R.id.title, wrong ?: name)
                setOnClickPendingIntent(R.id.title, app(context))
            }
            if (Build.VERSION.SDK_INT >= 31) return RemoteViews(mapOf(SizeF(1f, 1f) to row, SizeF(1f, HIGH.toFloat()) to high))
            return if (manager.getAppWidgetOptions(id).getInt(OPTION_APPWIDGET_MIN_HEIGHT) >= HIGH) high else row
        }

        private fun buttons(context: Context, layout: Int) = RemoteViews(context.packageName, layout).apply {
            setOnClickPendingIntent(R.id.play, intent(context, Press.PLAY_PAUSE))
            setOnClickPendingIntent(R.id.next, intent(context, Press.NEXT))
            setOnClickPendingIntent(R.id.quieter, intent(context, Press.QUIETER))
            setOnClickPendingIntent(R.id.louder, intent(context, Press.LOUDER))
            val rest = Intent(context, RestActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            setOnClickPendingIntent(R.id.rest, PendingIntent.getActivity(context, 0, rest, FLAG_IMMUTABLE))
        }
    }
}
