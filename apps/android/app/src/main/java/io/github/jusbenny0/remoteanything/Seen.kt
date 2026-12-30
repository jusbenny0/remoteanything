package io.github.jusbenny0.remoteanything

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.core.content.edit
import java.io.File
import java.io.IOException
import org.json.JSONArray

/**
 * What the computer told last, for the widgets. They keep no connection, so
 * everything here may have changed since.
 */
class Seen(context: Context) {
    private val saved = context.getSharedPreferences("seen", Context.MODE_PRIVATE)
    private val picture = File(context.cacheDir, "playing.png")

    /** When it answered or did not answer, or 0 if nobody asked yet. */
    val at get() = saved.getLong("at", 0)
    val isThere get() = saved.getBoolean("there", false)

    /** It was asked, and did not answer. */
    val isAway get() = at != 0L && !isThere

    fun answered(isThere: Boolean, now: Long = System.currentTimeMillis()) = saved.edit {
        putBoolean("there", isThere)
        putLong("at", now)
    }

    /** What a person has to do something about, before the computer lets the phone in. */
    var problem: Int?
        get() = LASTING[saved.getString("problem", null)]
        set(value) = saved.edit { putString("problem", LASTING.entries.find { it.value == value }?.key) }

    /** The title and who plays it, until the time when that is surely over. */
    fun playing(now: Long = System.currentTimeMillis()): Pair<String, String?>? =
        saved.getString("title", null)?.takeIf { now < saved.getLong("until", 0) }?.let { it to saved.getString("artist", null) }

    /** Tells until when it may be shown. */
    fun plays(playing: Playing?, now: Long = System.currentTimeMillis()): Long {
        val until = now + lasts(playing)
        saved.edit {
            putString("title", playing?.title)
            putString("artist", playing?.artist)
            putLong("until", until)
        }
        return until
    }

    /** Whether there is a picture that belongs to this, and not to what played before. */
    val hasArt get() = key().let { it != null && it == saved.getString("art", null) }

    /** That picture, once it was read. */
    fun art(): Bitmap? = ready?.takeIf { (of, _) -> hasArt && of == key() }?.second

    /** Not for the main thread. */
    fun read() {
        val key = key()?.takeIf { hasArt } ?: return
        val art = BitmapFactory.decodeFile(picture.path)
        if (art != null) ready = key to art else saved.edit { remove("art") }
    }

    /** Not for the main thread. */
    fun keep(art: Bitmap?) {
        val isKept = art != null && try {
            picture.outputStream().use { art.compress(Bitmap.CompressFormat.PNG, 100, it) }
        } catch (_: IOException) {
            false
        }
        val key = key().takeIf { isKept }
        ready = if (key != null && art != null) key to art else null
        saved.edit { putString("art", key) }
    }

    private fun key() = saved.getString("title", null)?.let { "$it\n${saved.getString("artist", null)}" }

    /** `null` until the computer told them. */
    var lamps: List<Lamp>?
        get() = saved.getString("lamps", null)?.let { Lamp.all(JSONArray(it)) }
        set(value) = saved.edit { putString("lamps", value?.let { all -> JSONArray(all.map { it.json() }).toString() }) }

    fun put(lamp: Lamp) {
        lamps = lamps.orEmpty().map { if (it.id == lamp.id) lamp else it }
    }

    /** The light of this widget. One that is alone needs no choice. */
    fun lamp(widget: Int): Lamp? {
        val chosen = saved.getString("lamp $widget", null)
        val all = lamps.orEmpty()
        return if (chosen == null) all.singleOrNull() else all.find { it.id == chosen }
    }

    fun choose(widget: Int, lamp: Lamp?) = saved.edit { putString("lamp $widget", lamp?.id) }

    /** Another computer has other lights. */
    fun forget() {
        saved.edit { clear() }
        ready = null
        picture.delete()
    }

    companion object {
        /** What the picture belongs to, and the picture. */
        @Volatile private var ready: Pair<String, Bitmap>? = null
        private const val MINUTE = 60_000L
        private val LASTING = mapOf("pair" to R.string.pair_first, "again" to R.string.pair_again, "webview" to R.string.old_webview)

        fun isLasting(problem: Int?) = problem in LASTING.values

        /** Milliseconds. To the end of the song, or a while if nobody knows it. */
        fun lasts(playing: Playing?): Long = when {
            playing == null -> 0
            !playing.isPlaying -> 10 * MINUTE
            playing.length > 0 && playing.position in 0..playing.length -> (playing.length - playing.position + 2_000).coerceAtMost(120 * MINUTE)
            else -> 5 * MINUTE
        }
    }
}
