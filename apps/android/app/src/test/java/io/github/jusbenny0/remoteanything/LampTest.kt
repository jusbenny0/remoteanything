package io.github.jusbenny0.remoteanything

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LampTest {
    private val lamp = Lamp.of(
        JSONObject("""{"id":"a","name":"Desk","available":true,"on":true,"level":0.7,"temperature":0.2,"has_level":true,"has_temperature":true,"has_color":true}"""),
    )!!

    @Test
    fun `a light stays the same when it is kept`() {
        assertEquals(lamp, Lamp.of(lamp.json()))
        val red = lamp.with("color", JSONObject().put("hue", 0).put("saturation", 1))
        assertEquals(red, Lamp.of(red.json()))
        assertNull(red.temperature)
    }

    @Test
    fun `what is no light is left out`() =
        assertEquals(listOf(lamp), Lamp.all(JSONArray().put(lamp.json()).put("text").put(JSONObject())))

    @Test
    fun `steps never turn it off`() {
        assertEquals(0.5, lamp.step(-0.2), 0.0)
        assertEquals(1.0, lamp.step(0.5), 0.0)
        assertEquals(0.01, lamp.step(-0.9), 0.0)
        assertTrue(lamp.with("on", false).with("level", 0.3).isOn)
    }

    @Test
    fun `whites come before colours, and nothing for a light with neither`() {
        assertEquals("temperature" to 0.0, lamp.ready.first().fields())
        assertEquals("color", lamp.copy(hasTemperature = false).ready.first().fields().first)
        assertEquals(emptyList<Lamp.Ready>(), lamp.copy(hasTemperature = false, hasColour = false).ready)
    }

    @Test
    fun `writing is dark on white and not on blue`() {
        assertTrue(Lamp.isPale(Lamp.shadeOf(1.0, null)))
        assertFalse(Lamp.isPale(Lamp.shadeOf(null, Lamp.Colour(240.0, 1.0))))
    }

    @Test
    fun `a song is shown until its end`() {
        val song = Playing("Song", null, isPlaying = true, position = 60_000, length = 200_000)
        assertEquals(142_000, Seen.lasts(song))
        assertEquals(300_000, Seen.lasts(song.copy(length = -1)))
        assertEquals(600_000, Seen.lasts(song.copy(isPlaying = false)))
        assertEquals(0, Seen.lasts(null))
    }
}
