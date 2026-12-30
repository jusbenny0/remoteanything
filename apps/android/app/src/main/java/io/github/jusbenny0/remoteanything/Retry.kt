package io.github.jusbenny0.remoteanything

/**
 * The next try to reach the computer. There is one at most, and none while
 * nobody sees the app. [post] runs a task after a pause, [cancel] takes it back.
 */
class Retry(
    private val post: (Runnable, Long) -> Unit,
    private val cancel: (Runnable) -> Unit,
    private val attempt: () -> Unit,
) {
    private val task = Runnable { now() }
    var isSeen = false
        private set

    /** Does not wait for the pause that was left. */
    fun shown() {
        isSeen = true
        now()
    }

    fun hidden() {
        isSeen = false
        cancel(task)
    }

    fun now() {
        cancel(task)
        if (isSeen) attempt()
    }

    fun later() {
        cancel(task)
        if (isSeen) post(task, PAUSE)
    }

    companion object {
        const val PAUSE = 4_000L
    }
}
