package io.github.jusbenny0.remoteanything

import android.content.Context
import androidx.core.content.edit

/** Remembers the computer. The key of the phone is in the storage of the page. */
class Store(context: Context) {
    private val saved = context.getSharedPreferences("computer", Context.MODE_PRIVATE)

    var computer: Computer?
        get() {
            val fingerprint = Fingerprint.parse(saved.getString("fingerprint", null) ?: return null) ?: return null
            val ip = saved.getString("ip", null) ?: return null
            return Computer(ip, saved.getInt("port", 0), saved.getString("name", null) ?: ip, fingerprint)
        }
        set(value) = saved.edit(commit = true) {
            clear()
            if (value == null) return@edit
            putString("ip", value.ip)
            putInt("port", value.port)
            putString("name", value.name)
            putString("fingerprint", value.fingerprint.encoded())
        }
}
