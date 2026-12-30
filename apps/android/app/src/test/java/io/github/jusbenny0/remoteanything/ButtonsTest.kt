package io.github.jusbenny0.remoteanything

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ButtonsTest {
    private val buttons = Buttons()
    private fun seen(isPlaying: Boolean, now: Long = 0) = buttons.seen(Playing("Song", null, isPlaying, 0, 0), now)

    @Test
    fun `they are for the computer only while it plays`() {
        assertFalse(buttons.areForComputer)
        seen(false)
        assertFalse(buttons.areForComputer)
        seen(true)
        assertTrue(buttons.areForComputer)
        seen(false)
        assertFalse(buttons.areForComputer)
        seen(true)
        buttons.seen(null, 0)
        assertFalse(buttons.areForComputer)
    }

    @Test
    fun `what this phone paused can go on from here`() {
        for (press in listOf(Press.PAUSE, Press.PLAY_PAUSE)) {
            seen(true)
            buttons.pressed(press, 1_000)
            // News from before the press.
            seen(true, 1_100)
            seen(false, 1_200)
            assertTrue(buttons.areForComputer)
            seen(false, 60_000)
            assertTrue(buttons.areForComputer)
            buttons.seen(null, 61_000)
            assertFalse(buttons.areForComputer)
        }
    }

    @Test
    fun `a pause at the computer is not of this phone`() {
        seen(true)
        buttons.pressed(Press.NEXT, 1_000)
        seen(false, 1_100)
        assertFalse(buttons.areForComputer)
        // The press never arrived, and somebody else paused much later.
        seen(true)
        buttons.pressed(Press.PAUSE, 2_000)
        seen(false, 60_000)
        assertFalse(buttons.areForComputer)
    }

    @Test
    fun `music of the phone comes first`() {
        seen(true)
        buttons.phone(true)
        assertFalse(buttons.areForComputer)
        seen(true)
        assertFalse(buttons.areForComputer)
        buttons.phone(false)
        assertTrue(buttons.areForComputer)
        buttons.pressed(Press.PAUSE, 0)
        seen(false)
        buttons.phone(true)
        buttons.phone(false)
        assertFalse(buttons.areForComputer)
    }
}
