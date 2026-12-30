package io.github.jusbenny0.remoteanything

import android.app.AlertDialog
import android.app.StatusBarManager
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED
import android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED
import android.content.pm.PackageManager.DONT_KILL_APP
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.view.View
import android.widget.Switch
import androidx.activity.ComponentActivity
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsCompat.Type

/** Turns on what works outside of the app. Everything is off at first. */
class OutsideActivity : ComponentActivity() {
    private val tile by lazy { ComponentName(this, PlayTile::class.java) }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        window.isNavigationBarContrastEnforced = false
        setContentView(R.layout.outside)
        ViewCompat.setOnApplyWindowInsetsListener(findViewById(R.id.outside)) { view, insets ->
            val taken = insets.getInsets(Type.systemBars() or Type.displayCutout())
            view.setPadding(taken.left, taken.top, taken.right, taken.bottom)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.setAccessibilityHeading(findViewById(R.id.heading), true)
        findViewById<Switch>(R.id.notification).apply {
            isChecked = MediaService.isWanted(context)
            setOnCheckedChangeListener { _, isOn -> MediaService.want(context, isOn) }
        }
        findViewById<Switch>(R.id.tile).apply {
            isChecked = packageManager.getComponentEnabledSetting(tile) == COMPONENT_ENABLED_STATE_ENABLED
            setOnCheckedChangeListener { _, isOn -> allow(isOn) }
        }
        val manager = getSystemService(AppWidgetManager::class.java)
        findViewById<View>(R.id.widget).apply {
            visibility = if (manager?.isRequestPinAppWidgetSupported == true) View.VISIBLE else View.GONE
            setOnClickListener {
                val names = listOf(R.string.media, R.string.light, R.string.computer).map(::getString).toTypedArray()
                AlertDialog.Builder(context).setItems(names) { _, which ->
                    manager.requestPinAppWidget(ComponentName(context, Kind.entries[which].provider), null, null)
                }.show()
            }
        }
    }

    private fun allow(isOn: Boolean) {
        val state = if (isOn) COMPONENT_ENABLED_STATE_ENABLED else COMPONENT_ENABLED_STATE_DISABLED
        packageManager.setComponentEnabledSetting(tile, state, DONT_KILL_APP)
        // Older versions leave it to the person to drag it there, as the text says.
        if (isOn && Build.VERSION.SDK_INT >= 33) {
            getSystemService(StatusBarManager::class.java)
                .requestAddTileService(tile, getString(R.string.play_pause), Icon.createWithResource(this, R.drawable.play_pause), mainExecutor) {}
        }
    }
}
