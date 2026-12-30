package io.github.jusbenny0.remoteanything

/** Where a computer answers, as somebody wrote it: a name or an address, and a port. */
data class Address(val host: String, val port: Int) {
    override fun toString() = if (':' in host) "[$host]:$port" else "$host:$port"

    /** In the ranges that Tailscale gives out, or one of its names. */
    val isTailscale = isTailscale(host) || host.endsWith(".ts.net", ignoreCase = true)

    companion object {
        private const val PORT = 9797
        private val NAME = Regex("[A-Za-z0-9]([A-Za-z0-9.-]{0,251}[A-Za-z0-9])?")
        private val NUMBERS = Regex("[0-9A-Fa-f:.]*:[0-9A-Fa-f:.]*")
        private val WHOLE = Regex("""\[([^\[\]]+)](?::([0-9]{1,5}))?|([^:\[\]]+)(?::([0-9]{1,5}))?""")

        /** `null` if there is no address in it, or one without encryption. */
        fun parse(written: String): Address? {
            val rest = written.trim().replace(Regex("^https://", RegexOption.IGNORE_CASE), "")
            if ("://" in rest) return null
            return split(rest.replace(Regex("[/?#].*$"), ""), PORT)
        }

        internal fun split(text: String, usual: Int?): Address? {
            val (six, sixPort, name, namePort) = WHOLE.matchEntire(text)?.destructured ?: return null
            val host = six.ifEmpty { name }
            val port = (sixPort + namePort).ifEmpty { null }?.toInt() ?: usual
            val isRight = if (six.isEmpty()) name.matches(NAME) else six.matches(NUMBERS)
            return if (isRight && port != null && port in 1..65535) Address(host.lowercase(), port) else null
        }

        fun isTailscale(number: String): Boolean {
            if (number.startsWith("fd7a:115c:a1e0:", ignoreCase = true)) return true
            val parts = number.split(".").map { it.toIntOrNull() ?: return false }
            return parts.size == 4 && parts[0] == 100 && parts[1] in 64..127
        }
    }
}
