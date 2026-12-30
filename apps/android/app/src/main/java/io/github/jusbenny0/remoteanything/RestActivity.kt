package io.github.jusbenny0.remoteanything

import android.app.Activity
import android.app.AlertDialog
import android.os.Bundle
import android.widget.Toast

/** Asks before the computer is locked or put to sleep, so that a touch in the pocket does neither. */
class RestActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val name = Store(this).computer?.name?.substringBeforeLast(":")
        if (name == null) {
            Toast.makeText(applicationContext, R.string.pair_first, Toast.LENGTH_LONG).show()
            return finish()
        }
        val choices = listOf(R.string.lock to Press.LOCK, R.string.sleep to Press.SLEEP)
        AlertDialog.Builder(this).setTitle(name)
            .setItems(choices.map { getString(it.first) }.toTypedArray()) { _, which -> rest(choices[which].second) }
            .setNegativeButton(R.string.cancel, null)
            .setOnDismissListener { finish() }
            .show()
    }

    private fun rest(press: Press) = Outside.press(this, press) { problem ->
        Widget.tell(applicationContext, problem)
        if (problem != null) Toast.makeText(applicationContext, problem, Toast.LENGTH_LONG).show()
    }
}
