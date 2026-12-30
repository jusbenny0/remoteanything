package io.github.jusbenny0.remoteanything

import android.appwidget.AppWidgetHost
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.util.SizeF
import android.view.Gravity
import android.widget.LinearLayout
import android.widget.ScrollView
import androidx.activity.ComponentActivity
import androidx.activity.enableEdgeToEdge

/**
 * A home screen that gives widgets exactly the sizes that a test asks for:
 * `--es widgets Widget --es sizes 353x72,353x160`, and `--es light` chooses one,
 * or with `|` one for each. `--es ask 1` lets a person choose. Needs `appwidget grantbind`.
 */
class Board : ComponentActivity() {
    private val host by lazy { AppWidgetHost(applicationContext, 1) }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        host.deleteHost()
        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(0, dp(48), 0, dp(48))
            setBackgroundColor(Color.rgb(0x6f, 0x68, 0x60))
        }
        val sizes = intent.getStringExtra("sizes").orEmpty().split(",").map { size -> size.split("x").map(String::toInt) }
        for (name in intent.getStringExtra("widgets").orEmpty().split(",")) for ((width, height) in sizes) add(column, name, width, height)
        setContentView(ScrollView(this).apply { isFillViewport = true; addView(column) })
    }

    private fun add(column: LinearLayout, name: String, width: Int, height: Int) {
        val manager = AppWidgetManager.getInstance(this)
        val id = host.allocateAppWidgetId()
        val size = Bundle().apply {
            putInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, width)
            putInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH, width)
            putInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, height)
            putInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, height)
            if (Build.VERSION.SDK_INT >= 31) {
                putParcelableArrayList(AppWidgetManager.OPTION_APPWIDGET_SIZES, arrayListOf(SizeF(width.toFloat(), height.toFloat())))
            }
        }
        check(manager.bindAppWidgetIdIfAllowed(id, ComponentName(packageName, "$packageName.$name"), size)) { "not allowed to bind" }
        // As if a person had chosen it, which takes long for many of them.
        val names = intent.getStringExtra("light")?.split("|").orEmpty()
        val lamp = Seen(this).lamps.orEmpty().find { it.name == names.getOrNull(column.childCount) ?: names.lastOrNull() }
        if (lamp != null) {
            Seen(this).choose(id, lamp)
            Widgets.tell(this)
        }
        // As a home screen does when a person adds one.
        if (intent.hasExtra("ask")) host.startAppWidgetConfigureActivityForResult(this, id, 0, 1, null)
        val view = host.createView(applicationContext, id, manager.getAppWidgetInfo(id))
        view.setPadding(0, 0, 0, 0)
        column.addView(view, LinearLayout.LayoutParams(dp(width), dp(height)).apply { bottomMargin = dp(16) })
    }

    private fun dp(value: Int) = (value * resources.displayMetrics.density).toInt()

    /** It never stops: that would also end it for the next one, which starts before this one is gone. */
    override fun onStart() {
        super.onStart()
        host.startListening()
    }
}
