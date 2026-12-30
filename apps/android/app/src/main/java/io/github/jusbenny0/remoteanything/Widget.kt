package io.github.jusbenny0.remoteanything

import android.app.PendingIntent
import android.app.PendingIntent.FLAG_IMMUTABLE
import android.app.PendingIntent.FLAG_UPDATE_CURRENT
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.widget.RemoteViews

/** Media, volume and sleep on the home screen. It shows no state, because it keeps no connection. */
class Widget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = manager.updateAppWidget(ids, views(context, null))

    companion object {
        /** Shows what went wrong with the last press, or the name of the computer. */
        fun tell(context: Context, problem: Int?) = AppWidgetManager.getInstance(context)
            .updateAppWidget(ComponentName(context, Widget::class.java), views(context, problem))

        fun intent(context: Context, press: Press): PendingIntent {
            val intent = Intent(press.name, null, context, Presses::class.java).addFlags(Intent.FLAG_RECEIVER_FOREGROUND)
            return PendingIntent.getBroadcast(context, 0, intent, FLAG_IMMUTABLE or FLAG_UPDATE_CURRENT)
        }

        fun app(context: Context): PendingIntent =
            PendingIntent.getActivity(context, 0, Intent(context, MainActivity::class.java), FLAG_IMMUTABLE)

        private fun views(context: Context, problem: Int?) = RemoteViews(context.packageName, R.layout.widget).apply {
            val name = Store(context).computer?.name?.substringBeforeLast(":")
            setTextViewText(R.id.title, context.getString(problem ?: if (name == null) R.string.pair_first else R.string.app_name))
            if (problem == null && name != null) setTextViewText(R.id.title, name)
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
