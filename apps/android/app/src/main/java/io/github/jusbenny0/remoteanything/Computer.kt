package io.github.jusbenny0.remoteanything

/** One address of the computer. Those that a person wrote are never dropped. */
data class Place(val address: Address, val isOwn: Boolean = false)

/**
 * The one computer that this app talks to. It is known by its certificate; the
 * [places] only say where to look for it, and may be wrong.
 */
data class Computer(
    val fingerprint: Fingerprint,
    /** What the page is opened by. The key of the phone is stored under it, so it never changes. */
    val authority: String,
    val places: List<Place>,
    /** Taken away by a person, so that the computer does not bring them back. */
    val removed: Set<Address> = emptySet(),
) {
    val name get() = places.firstOrNull()?.address?.toString() ?: authority

    /** As a browser writes it, without the usual port. */
    val origin = "https://" + authority.removeSuffix(":443")

    /** An older agent, which does not know the fixed name, allows only the address it was paired at. */
    val isFixed = authority != authorityOf(fingerprint)

    fun owns(url: String) = url == origin || url.startsWith("$origin/")

    /** The same with the addresses that the computer or its network told. */
    fun learned(told: List<Address>): Computer {
        val known = places.map { it.address }.toSet()
        val new = told.distinct().filter { it !in known && it !in removed }.map(::Place)
        val old = places.filter { !it.isOwn }
        // Old ones cost only a try, but not without end.
        val dropped = old.filter { it.address !in told }.takeLast(maxOf(0, old.size + new.size - LIMIT)).toSet()
        return copy(places = new + (places - dropped))
    }

    fun added(address: Address) =
        copy(places = places.filter { it.address != address } + Place(address, isOwn = true), removed = removed - address)

    fun without(address: Address) =
        copy(places = places.filter { it.address != address }, removed = removed + address)

    /** One line each, for the store. */
    fun written() = places.map { (if (it.isOwn) "own " else "told ") + it.address } + removed.map { "removed $it" }

    companion object {
        private const val LIMIT = 8

        /** The name that is right at every address, see `Host` in docs/PROTOCOL.md. */
        fun authorityOf(fingerprint: Fingerprint) = "${fingerprint.id}.remoteanything.internal:443"

        fun read(fingerprint: Fingerprint, authority: String, lines: List<String>): Computer {
            val all = lines.mapNotNull { line -> Address.parse(line.substringAfter(" "))?.let { line.substringBefore(" ") to it } }
            return Computer(
                fingerprint,
                authority,
                all.filter { it.first != "removed" }.map { Place(it.second, it.first == "own") },
                all.filter { it.first == "removed" }.map { it.second }.toSet(),
            )
        }
    }
}
