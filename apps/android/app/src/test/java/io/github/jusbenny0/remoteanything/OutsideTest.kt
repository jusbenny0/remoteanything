package io.github.jusbenny0.remoteanything

import java.io.IOException
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class OutsideTest {
    private fun playing(json: String) = Playing.of(JSONArray(json))

    @Test
    fun `the player that a command goes to is shown`() {
        val paused = """{"id":"1","name":"Films","status":"paused","title":"A film"}"""
        val stopped = """{"id":"2","name":"Radio","status":"stopped"}"""
        val plays = """{"id":"3","name":"Music","status":"playing","title":"Song","artists":["One","Two"],"position_ms":1000,"length_ms":5000}"""
        assertEquals(Playing("Song", "One, Two", true, 1000, 5000), playing("[$paused,$stopped,$plays]"))
        assertEquals("A film", playing("[$stopped,$paused]")?.title)
        assertNull(playing("[$stopped]"))
        assertNull(playing("[]"))
    }

    @Test
    fun `a player without a title is shown by its name`() {
        val seen = playing("""[{"id":"1","name":"Films","status":"paused","artists":[]}]""")!!
        assertEquals("Films", seen.title)
        assertNull(seen.artist)
    }

    @Test
    fun `a button cannot lock the computer or put it to sleep`() {
        assertFalse(Press.LOCK in Presses.ALLOWED || Press.SLEEP in Presses.ALLOWED)
        assertEquals(setOf("media.control", "volume.set"), Presses.ALLOWED.map { it.type }.toSet())
    }

    @Test
    fun `a person learns what to do`() {
        assertEquals(R.string.pair_first, Outside.explain(Refused("unauthorized")))
        assertEquals(R.string.pair_first, Outside.explain(Unpaired()))
        assertEquals(R.string.old_webview, Outside.explain(Unguarded()))
        assertEquals(R.string.not_allowed, Outside.explain(Refused("forbidden")))
        assertEquals(R.string.lost, Outside.explain(IOException("timeout")))
    }
}
