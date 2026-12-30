package io.github.jusbenny0.remoteanything

/**
 * Whether the buttons of headphones are for the computer. Music of the phone
 * comes first, so they are only while something plays at the computer, or after
 * this phone paused it. For the main thread only.
 */
class Buttons {
    private var isPlaying = false
    private var isPausedHere = false
    private var isPhoneBusy = false
    private var askedAt: Long? = null

    val areForComputer get() = !isPhoneBusy && (isPlaying || isPausedHere)

    /** Somebody pressed this on the phone, at the time [now] in milliseconds. */
    fun pressed(press: Press, now: Long) {
        if (press == Press.PAUSE || press == Press.PLAY_PAUSE && isPlaying) askedAt = now
        if (press == Press.PLAY) askedAt = null
    }

    /** What the computer tells about itself. */
    fun seen(playing: Playing?, now: Long) {
        val isPlayingNow = playing?.isPlaying == true
        if (playing == null || isPlayingNow) isPausedHere = false
        else if (isPlaying) isPausedHere = !isPhoneBusy && askedAt?.let { now - it < PATIENCE } == true
        if (!isPlayingNow) askedAt = null
        isPlaying = isPlayingNow
    }

    /** The phone plays something itself. What was paused at the computer before is over then. */
    fun phone(isBusy: Boolean) {
        isPhoneBusy = isBusy
        if (isBusy) isPausedHere = false
    }

    private companion object {
        /** For the way to the computer and back. A pause that comes later is of somebody else. */
        const val PATIENCE = 15_000L
    }
}
