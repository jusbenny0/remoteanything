package io.github.jusbenny0.remoteanything

import android.content.Context
import android.util.SizeF
import android.view.View.GONE
import android.view.View.VISIBLE
import android.widget.RemoteViews

/** Media. In one row there is room for the buttons only, and they always stay. Higher it tells what plays. */
class Widget : Family() {
    override val sizes = listOf(1f, 200f).flatMap { width -> listOf(1f, LOW, HIGH).map { SizeF(width, it) } }

    override fun views(context: Context, id: Int, size: SizeF, wrong: String?): RemoteViews {
        val layout = if (size.height >= HIGH) R.layout.widget_media else if (size.height >= LOW) R.layout.widget else R.layout.widget_row
        val seen = Seen(context)
        val playing = seen.playing().takeIf { !seen.isAway }
        val name = Outside.name(context)
        return RemoteViews(context.packageName, layout).apply {
            if (layout == R.layout.widget_row) {
                setViewVisibility(R.id.why, if (wrong != null) VISIBLE else GONE)
                setContentDescription(R.id.why, wrong)
                if (wrong != null) setOnClickPendingIntent(R.id.why, Widgets.why(context, wrong))
            } else {
                setTextViewText(R.id.title, wrong ?: playing?.first ?: name)
                setOnClickPendingIntent(R.id.title, Widgets.ask(context, Kind.MEDIA))
            }
            if (layout == R.layout.widget_media) {
                val art = if (playing != null && size.width > 1) Widgets.art(context) else null
                setImageViewBitmap(R.id.art, art)
                setViewVisibility(R.id.art, if (art != null) VISIBLE else GONE)
                setTextViewText(R.id.title, playing?.first ?: name)
                setTextViewText(R.id.more, wrong ?: when {
                    seen.isAway -> context.getString(R.string.lost)
                    playing == null -> context.getString(R.string.nothing_known)
                    else -> playing.second ?: name
                })
                setOnClickPendingIntent(R.id.top, Widgets.ask(context, Kind.MEDIA))
            }
            setOnClickPendingIntent(R.id.play, Widgets.press(context, Press.PLAY_PAUSE))
            setOnClickPendingIntent(R.id.next, Widgets.press(context, Press.NEXT))
            setOnClickPendingIntent(R.id.quieter, Widgets.press(context, Press.QUIETER))
            setOnClickPendingIntent(R.id.louder, Widgets.press(context, Press.LOUDER))
            // Four buttons need two more fingers of room.
            for (button in listOf(R.id.quieter, R.id.louder)) setViewVisibility(button, if (size.width > 1) VISIBLE else GONE)
        }
    }

    private companion object {
        /** From these heights on, in dp, one line and then two fit above the buttons. */
        const val LOW = 104f
        const val HIGH = 136f
    }
}
