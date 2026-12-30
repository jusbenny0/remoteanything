package io.github.jusbenny0.remoteanything

import android.content.Context
import android.text.format.DateUtils
import android.util.SizeF
import android.view.View.GONE
import android.view.View.VISIBLE
import android.widget.RemoteViews
import java.text.DateFormat

/** Whether the computer is on, to lock it, put it to sleep and wake it. */
class ComputerWidget : Family() {
    override val sizes = listOf(1f, 220f).flatMap { width -> listOf(SizeF(width, 1f), SizeF(width, 136f)) }

    override fun views(context: Context, id: Int, size: SizeF, wrong: String?): RemoteViews {
        val seen = Seen(context)
        val isKnown = seen.at != 0L
        val isAway = seen.isAway
        val isWide = size.width > 1
        val isHigh = size.height > 1
        val computer = Store(context).computer
        val canWake = isAway && computer != null && Wake(context).sleeper(computer) != null
        return RemoteViews(context.packageName, if (isHigh) R.layout.computer_high else R.layout.computer_row).apply {
            setTextViewText(R.id.title, Outside.name(context) ?: context.getString(R.string.computer))
            val state = when {
                !isKnown -> context.getString(R.string.nothing_known)
                !isWide && !isHigh -> context.getString(if (isAway) R.string.no_reply else R.string.is_on)
                else -> context.getString(if (isAway) R.string.away_since else R.string.on_since, time(seen.at))
            }
            // Its place is needed for the name.
            setViewVisibility(R.id.dot, if (isWide || isHigh) VISIBLE else GONE)
            setTextViewText(R.id.more, wrong ?: state)
            paint(context, R.id.dot, "setColorFilter", if (isKnown && !isAway) R.color.accent else R.color.track)
            setOnClickPendingIntent(R.id.top, Widgets.ask(context, Kind.COMPUTER))
            // Where there is room for one button, it asks which of the two.
            setViewVisibility(R.id.lock, if (!isAway && (isWide || isHigh)) VISIBLE else GONE)
            setViewVisibility(R.id.sleep, if (!isAway && (isWide || isHigh)) VISIBLE else GONE)
            if (!isHigh) setViewVisibility(R.id.rest, if (!isAway && !isWide) VISIBLE else GONE)
            setViewVisibility(R.id.wake, if (canWake) VISIBLE else GONE)
            setOnClickPendingIntent(R.id.lock, Widgets.rest(context, Press.LOCK))
            setOnClickPendingIntent(R.id.sleep, Widgets.rest(context, Press.SLEEP))
            if (!isHigh) setOnClickPendingIntent(R.id.rest, Widgets.rest(context))
            setOnClickPendingIntent(R.id.wake, Widgets.touch(context, Touches.WAKE, Kind.COMPUTER))
        }
    }

    /** The time, or the day if that was another one. */
    private fun time(at: Long) = DateUtils.formatSameDayTime(at, System.currentTimeMillis(), DateFormat.SHORT, DateFormat.SHORT)
}
