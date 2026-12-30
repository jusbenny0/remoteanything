package io.github.jusbenny0.remoteanything

import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

/** Plays or pauses. Turned on in [OutsideActivity], also for a locked phone. */
class PlayTile : TileService() {
    override fun onStartListening() = show(null)

    override fun onClick() {
        show(null, isBusy = true)
        Outside.press(this, Press.PLAY_PAUSE, ::show)
    }

    private fun show(problem: Int?) = show(problem, isBusy = false)

    private fun show(problem: Int?, isBusy: Boolean) {
        val tile = qsTile ?: return
        tile.state = if (isBusy) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.subtitle = if (problem == null) Store(this).computer?.name?.substringBeforeLast(":") else getString(problem)
        tile.updateTile()
    }
}
