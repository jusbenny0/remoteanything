package io.github.jusbenny0.remoteanything

import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

/** One light, as the computer tells it. See `Light` in docs/PROTOCOL.md. */
data class Lamp(
    val id: String,
    val name: String,
    val isAvailable: Boolean,
    val isOn: Boolean,
    val level: Double?,
    val temperature: Double?,
    val colour: Colour?,
    val hasLevel: Boolean,
    val hasTemperature: Boolean,
    val hasColour: Boolean,
) {
    data class Colour(val hue: Double, val saturation: Double)

    /** A shade that a person can choose at once: a white, or for a light without whites a colour. */
    data class Ready(val temperature: Double?, val colour: Colour?) {
        fun fields(): Pair<String, Any> =
            if (colour != null) "color" to JSONObject().put("hue", colour.hue).put("saturation", colour.saturation)
            else "temperature" to temperature!!

        val shade get() = shadeOf(temperature, colour)
    }

    val shade get() = shadeOf(temperature, colour)

    val ready: List<Ready>
        get() = when {
            hasTemperature -> WHITES.indices.map { Ready(it / (WHITES.size - 1.0), null) }
            hasColour -> HUES.map { Ready(null, Colour(it, 1.0)) }
            else -> emptyList()
        }

    /** A step darker or brighter. It never goes out this way. */
    fun step(by: Double): Double = (((level ?: 1.0) + by) * 100).roundToInt().coerceIn(1, 100) / 100.0

    /** What it will be after this change, before the computer says so. */
    fun with(field: String, value: Any): Lamp = when (field) {
        "on" -> copy(isOn = value as Boolean)
        "level" -> copy(isOn = true, level = value as Double)
        "temperature" -> copy(isOn = true, temperature = value as Double, colour = null)
        "color" -> copy(isOn = true, temperature = null, colour = colourOf(value as JSONObject))
        else -> this
    }

    fun json(): JSONObject = JSONObject().put("id", id).put("name", name).put("available", isAvailable).put("on", isOn)
        .putOpt("level", level).putOpt("temperature", temperature)
        .putOpt("color", colour?.let { JSONObject().put("hue", it.hue).put("saturation", it.saturation) })
        .put("has_level", hasLevel).put("has_temperature", hasTemperature).put("has_color", hasColour)

    companion object {
        /** White from the warmest to the coldest, and the colours, as in the web client. */
        private val WHITES = intArrayOf(0xffd050, 0xffe487, 0xffeeb0, 0xfff7de, 0xffffff, 0xe4f4ff)
        private val HUES = listOf(0.0, 30.0, 120.0, 220.0, 275.0, 330.0)
        private const val OPAQUE = 0xff000000.toInt()

        fun of(json: JSONObject): Lamp? {
            fun number(name: String) = json.optDouble(name).takeUnless { it.isNaN() }
            return Lamp(
                id = json.optString("id").ifEmpty { return null },
                name = json.optString("name"),
                isAvailable = json.optBoolean("available"),
                isOn = json.optBoolean("on"),
                level = number("level"),
                temperature = number("temperature"),
                colour = json.optJSONObject("color")?.let(::colourOf),
                hasLevel = json.optBoolean("has_level"),
                hasTemperature = json.optBoolean("has_temperature"),
                hasColour = json.optBoolean("has_color"),
            )
        }

        fun all(list: JSONArray): List<Lamp> = List(list.length()) { list.optJSONObject(it)?.let(::of) }.filterNotNull()

        private fun colourOf(json: JSONObject) = Colour(json.optDouble("hue", 0.0), json.optDouble("saturation", 0.0))

        /** What it looks like when it is on. How bright it is has to be shown in another way. */
        fun shadeOf(temperature: Double?, colour: Colour?): Int {
            if (colour != null) return colourOf(colour)
            val place = (temperature ?: 0.5).coerceIn(0.0, 1.0) * (WHITES.size - 1)
            val at = min(WHITES.size - 2, floor(place).toInt())
            return blend(WHITES[at + 1], WHITES[at], place - at)
        }

        /** A screen shows full colours harder than a lamp does, so a little white stays in them. */
        private fun colourOf(colour: Colour): Int {
            fun part(from: Int): Int {
                val at = (from + colour.hue / 60) % 6
                return ((1 - colour.saturation * 0.85 * max(0.0, min(min(at, 4 - at), 1.0))) * 255).roundToInt()
            }
            return OPAQUE or (part(5) shl 16) or (part(3) shl 8) or part(1)
        }

        fun blend(over: Int, under: Int, share: Double): Int = OPAQUE or listOf(16, 8, 0).sumOf { at ->
            (((over shr at and 255) * share + (under shr at and 255) * (1 - share)).roundToInt()) shl at
        }

        /** Whether dark writing can be read on it better than white. */
        fun isPale(shade: Int): Boolean {
            val (red, green, blue) = listOf(16, 8, 0).map { ((shade shr it and 255) / 255.0).pow(2.2) }
            return 0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.2
        }
    }
}
