package io.github.jusbenny0.remoteanything

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.os.Bundle

/** Says what went wrong, for the widget that has no room for it. */
class WhyActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        AlertDialog.Builder(this).setMessage(intent.getStringExtra(TEXT))
            .setPositiveButton(R.string.open_app) { _, _ -> startActivity(Intent(this, MainActivity::class.java)) }
            .setNegativeButton(R.string.cancel, null)
            .setOnDismissListener { finish() }
            .show()
    }

    companion object {
        const val TEXT = "text"
    }
}
