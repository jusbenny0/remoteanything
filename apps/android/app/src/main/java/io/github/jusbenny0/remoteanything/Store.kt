package io.github.jusbenny0.remoteanything

import android.content.Context
import androidx.core.content.edit

/** Remembers the computer. The key of the phone is in the storage of the page. */
class Store(context: Context) {
    private val saved = context.getSharedPreferences("computer", Context.MODE_PRIVATE)

    var computer: Computer? = read()
        set(value) {
            field = value
            saved.edit {
                clear()
                if (value == null) return@edit
                putString("fingerprint", value.fingerprint.encoded())
                putString("authority", value.authority)
                putString("places", value.written().joinToString("\n"))
            }
        }

    private fun read(): Computer? {
        val fingerprint = Fingerprint.parse(saved.getString("fingerprint", null) ?: return null) ?: return null
        val authority = saved.getString("authority", null)
        if (authority != null) return Computer.read(fingerprint, authority, saved.getString("places", "")!!.lines())
        // Paired before 0.2, when there was one address.
        val address = Address(saved.getString("ip", null) ?: return null, saved.getInt("port", 0))
        return Computer(fingerprint, address.toString(), listOf(Place(address)))
    }
}
