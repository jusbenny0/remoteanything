package io.github.jusbenny0.remoteanything

import android.app.PendingIntent
import android.app.PendingIntent.FLAG_IMMUTABLE
import android.appwidget.AppWidgetManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.SizeF
import android.view.View.GONE
import android.view.View.VISIBLE
import android.widget.RemoteViews
import kotlin.math.roundToInt

/** One light, as a tile in its colour that is filled as far as it is bright. */
class LightWidget : Family() {
    override val sizes = listOf(SizeF(1f, 1f), SizeF(WIDE, 1f), SizeF(1f, HIGH), SizeF(WIDE, HIGH), SizeF(WIDE, BIG))

    override fun onDeleted(context: Context, ids: IntArray) = ids.forEach { Seen(context).choose(it, null) }

    override fun views(context: Context, id: Int, size: SizeF, wrong: String?): RemoteViews {
        val isBig = size.height >= BIG
        val layout = if (isBig) R.layout.light_big else if (size.height >= HIGH) R.layout.light_high else R.layout.light_row
        val seen = Seen(context)
        val lamp = seen.lamp(id)
        // Without the computer nobody knows what the light does.
        val problem = wrong ?: if (seen.isAway) context.getString(if (size.width > 1) R.string.lost else R.string.no_reply) else null
        val isLit = !seen.isAway && lamp != null && lamp.isAvailable && lamp.isOn
        val share = if (!isLit) 0.0 else lamp.level ?: 1.0
        return RemoteViews(context.packageName, layout).apply {
            setTextViewText(R.id.title, lamp?.name ?: context.getString(R.string.light))
            setTextViewText(R.id.more, problem ?: context.stateOf(seen, lamp))
            write(context, R.id.title, 16f, 19f)
            write(context, R.id.more, 13f, 16f)
            // The big one writes beside the light, the others on it.
            val isOnLight = isLit && !isBig
            for (text in listOf(R.id.title, R.id.more)) {
                paint(context, text, "setTextColor", if (isOnLight) R.color.on_light else if (text == R.id.title) R.color.ink else R.color.ink_2)
            }
            for (button in listOf(R.id.darker, R.id.brighter)) paint(context, button, "setColorFilter", if (isOnLight) R.color.on_light else R.color.ink)
            val isDark = isLit && if (isBig) Lamp.isPale(lamp.shade) && share > 0.2 else true
            paint(context, R.id.bulb, "setColorFilter", if (isDark) R.color.on_light else R.color.ink)

            if (isLit) {
                val full = if (isBig) lamp.shade else Lamp.blend(lamp.shade, WHITE, 0.75)
                setInt(R.id.fill, "setColorFilter", full)
                if (isBig) paint(context, R.id.base, "setColorFilter", R.color.track)
                else setInt(R.id.base, "setColorFilter", Lamp.blend(lamp.shade, WHITE, 0.3))
            } else {
                paint(context, R.id.base, "setColorFilter", if (layout == R.layout.light_row) R.color.widget else R.color.key)
            }
            setInt(R.id.fill, "setImageLevel", (share * 10_000).roundToInt())

            val canTurn = problem == null && lamp != null && lamp.isAvailable
            val touch = when {
                canTurn -> Widgets.touch(context, Touches.TURN, Kind.LIGHT, id, if (lamp.isOn) 0 else 1)
                problem == null && lamp == null && seen.lamps.orEmpty().isNotEmpty() -> choice(context, id)
                else -> Widgets.ask(context, Kind.LIGHT)
            }
            for (place in listOf(R.id.tile, R.id.title, R.id.more)) setOnClickPendingIntent(place, touch)
            val hasLevel = canTurn && lamp.hasLevel && size.width > 1
            for ((button, by) in listOf(R.id.darker to -20, R.id.brighter to 20)) {
                setViewVisibility(button, if (hasLevel) VISIBLE else GONE)
                setOnClickPendingIntent(button, Widgets.touch(context, Touches.LEVEL, Kind.LIGHT, id, by))
            }
            if (layout != R.layout.light_row) shades(context, id, lamp?.takeIf { it.isAvailable && !seen.isAway }, if (size.width > 1) 6 else 3)
        }
    }

    private fun RemoteViews.shades(context: Context, id: Int, lamp: Lamp?, count: Int) {
        val ready = lamp?.ready.orEmpty()
        val shown = if (count < ready.size) ready.indices.step(2).toList() else ready.indices.toList()
        setViewVisibility(R.id.shades, if (shown.isEmpty()) GONE else VISIBLE)
        for ((place, cell) in CELLS.withIndex()) {
            val which = shown.getOrNull(place)
            setViewVisibility(cell, if (which == null) GONE else VISIBLE)
            if (which == null) continue
            setInt(cell, "setColorFilter", ready[which].shade)
            setContentDescription(cell, context.getString(R.string.shade, which + 1))
            setOnClickPendingIntent(cell, Widgets.touch(context, Touches.SHADE, Kind.LIGHT, id, which))
        }
    }

    companion object {
        private const val WIDE = 220f
        private const val HIGH = 136f
        private const val BIG = 210f
        private const val WHITE = 0xffffff
        private val CELLS = listOf(R.id.shade_1, R.id.shade_2, R.id.shade_3, R.id.shade_4, R.id.shade_5, R.id.shade_6)

        private fun Context.stateOf(seen: Seen, lamp: Lamp?): String = when {
            lamp == null && seen.lamps == null -> getString(if (seen.at == 0L) R.string.nothing_known else R.string.not_allowed)
            lamp == null -> getString(if (seen.lamps.orEmpty().isEmpty()) R.string.no_lights else R.string.choose_light)
            !lamp.isAvailable -> getString(R.string.light_away)
            !lamp.isOn -> getString(R.string.light_off)
            lamp.level == null -> getString(R.string.light_on)
            else -> getString(R.string.percent, (lamp.level * 100).roundToInt())
        }

        private fun choice(context: Context, id: Int): PendingIntent {
            val intent = Intent(null, Uri.parse("widget:$id"), context, LightActivity::class.java)
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            return PendingIntent.getActivity(context, 0, intent, FLAG_IMMUTABLE)
        }
    }
}
