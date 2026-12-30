package io.github.jusbenny0.remoteanything

import android.app.Activity
import android.app.AlertDialog
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetManager.EXTRA_APPWIDGET_ID
import android.content.Intent
import android.os.Bundle

/** Asks which light a widget is for. Nobody is asked if there is only one. */
class LightActivity : Activity() {
    private val id by lazy { intent.getIntExtra(EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setResult(RESULT_CANCELED, Intent().putExtra(EXTRA_APPWIDGET_ID, id))
        val provider = AppWidgetManager.getInstance(this).getAppWidgetInfo(id)?.provider?.className
        if (provider != LightWidget::class.java.name) return finish()
        if (Store(this).computer == null) return say(R.string.pair_first)
        val waiting = AlertDialog.Builder(this).setMessage(R.string.connecting).setOnCancelListener { finish() }.show()
        var lamps: List<Lamp>? = null
        Outside.work(this, { lamps = Widgets.lamps(applicationContext, it) }) { problem ->
            if (isDestroyed || isFinishing) return@work
            waiting.dismiss()
            val all = lamps
            when {
                problem != null -> say(problem)
                all == null -> say(R.string.not_allowed)
                all.isEmpty() -> say(R.string.no_lights)
                all.size == 1 -> choose(all.single())
                else -> AlertDialog.Builder(this).setTitle(R.string.choose_light)
                    .setItems(all.map { it.name }.toTypedArray()) { _, which -> choose(all[which]) }
                    .setOnCancelListener { finish() }
                    .show()
            }
        }
    }

    private fun choose(lamp: Lamp) {
        Seen(this).choose(id, lamp)
        Widgets.tell(this)
        setResult(RESULT_OK, Intent().putExtra(EXTRA_APPWIDGET_ID, id))
        finish()
    }

    private fun say(text: Int) {
        AlertDialog.Builder(this).setMessage(text).setPositiveButton(android.R.string.ok, null)
            .setOnDismissListener { finish() }.show()
    }
}
