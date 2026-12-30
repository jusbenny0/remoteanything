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

/**
 * Media, volume and sleep on the home screen. It shows no state, because it keeps
 * no connection. In one row there is room for the buttons only.
 */
class Widget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        for (id in ids) manager.updateAppWidget(id, views(context, manager, id, null))
        val computer = Store(context).computer ?: return
        if (Wake(context).name(computer) == null) Outside.meet(context, goOn())
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) =
        manager.updateAppWidget(id, views(context, manager, id, null))

    companion object {
        /** From this height on, in dp, the name fits above the buttons. */
        private const val HIGH = 104
        /** To read what went wrong, before the buttons come back. */
        private const val READING = 5_000L
        private val main by lazy { Handler(Looper.getMainLooper()) }
        private val again = Any()

        /** Shows what went wrong with the last press for a moment, or that all is well. */
        fun tell(context: Context, problem: Int?) {
            val app = context.applicationContext
            val manager = AppWidgetManager.getInstance(app)
            for (id in manager.getAppWidgetIds(ComponentName(app, Widget::class.java))) {
                manager.updateAppWidget(id, views(app, manager, id, problem))
            }
            main.removeCallbacksAndMessages(again)
            // A person has to do something about these first.
            if (problem == null || problem == R.string.pair_first || problem == R.string.old_webview) return
            main.postDelayed({ tell(app, null) }, again, READING)
        }

        fun intent(context: Context, press: Press): PendingIntent {
            val intent = Intent(press.name, null, context, Presses::class.java).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
            return PendingIntent.getBroadcast(context, 0, intent, FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT)
        }

        fun app(context: Context): PendingIntent =
            PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), FLAG_IMMUTABLE)

        private fun views(context: Context, manager: AppWidgetManager, id: Int, problem: Int?): RemoteViews {
            val name = Outside.name(context)
            val wrong = (problem ?: R.string.pair_first.takeIf { name == null })?.let(context::getString)
            val row = buttons(context, R.layout.widget_row).apply {
                setTextViewText(R.id.title, wrong)
                setViewVisibility(R.id.title, if (wrong != null) View.VISIBLE else View.GONE)
                setViewVisibility(R.id.buttons, if (wrong != null) View.GONE else View.VISIBLE)
            }
            val high = buttons(context, R.layout.widget).apply { setTextViewText(R.id.title, wrong ?: name) }
            if (Build.VERSION.SDK_INT >= 31) return RemoteViews(mapOf(SizeF(1f, 1f) to row, SizeF(1f, HIGH.toFloat()) to high))
            return if (manager.getAppWidgetOptions(id).getInt(OPTION_APPWIDGET_MIN_HEIGHT) >= HIGH) high else row
        }

        private fun buttons(context: Context, layout: Int) = RemoteViews(context.packageName, layout).apply {
            setOnClickPendingIntent(R.id.title, app(context))
            setOnClickPendingIntent(R.id.play, intent(context, Press.PLAY_PAUSE))
            setOnClickPendingIntent(R.id.next, intent(context, Press.NEXT))
            setOnClickPendingIntent(R.id.quieter, intent(context, Press.QUIETER))
            setOnClickPendingIntent(R.id.louder, intent(context, Press.LOUDER))
            val rest = Intent(context, RestActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            setOnClickPendingIntent(R.id.rest, PendingIntent.getActivity(context, 0, rest, FLAG_IMMUTABLE))
        }
    }
}
