package io.github.jusbenny0.remoteanything

/** Who an address is from. The names are those in the store. */
enum class Source {
    /** A person wrote it. It is never dropped. */
    OWN,
    /** The computer itself, or its code. */
    TOLD,
    /** The network around, after the computer answered there. */
    FOUND,
}

/** One address of the computer. */
data class Place(val address: Address, val source: Source = Source.TOLD)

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

    /** The same with the addresses that the computer told. */
    fun learned(told: List<Address>): Computer {
        // One that was found before is as good as the others now.
        val places = places.map { if (it.source == Source.FOUND && it.address in told) Place(it.address) else it }
        val known = places.map { it.address }.toSet()
        val new = told.distinct().filter { it !in known && it !in removed }.map { Place(it) }
        val old = places.filter { it.source == Source.TOLD }
        // Old ones cost only a try, but not without end.
        val dropped = old.filter { it.address !in told }.takeLast(maxOf(0, old.size + new.size - LIMIT)).toSet()
        return copy(places = new + (places - dropped))
    }

    /** The same with an address where it was found. It only takes the place of others that were found. */
    fun found(address: Address): Computer {
        if (address in removed || places.any { it.address == address }) return this
        val (old, others) = places.partition { it.source == Source.FOUND }
        return copy(places = listOf(Place(address, Source.FOUND)) + old.take(FOUND_LIMIT - 1) + others)
    }

    fun added(address: Address) =
        copy(places = places.filter { it.address != address } + Place(address, Source.OWN), removed = removed - address)

    fun without(address: Address) =
        copy(places = places.filter { it.address != address }, removed = removed + address)

    /** One line each, for the store. */
    fun written() = places.map { "${it.source.name.lowercase()} ${it.address}" } + removed.map { "removed $it" }

    companion object {
        private const val LIMIT = 8
        private const val FOUND_LIMIT = 2

        /** The name that is right at every address, see `Host` in docs/PROTOCOL.md. */
        fun authorityOf(fingerprint: Fingerprint) = "${fingerprint.id}.remoteanything.internal:443"

        fun read(fingerprint: Fingerprint, authority: String, lines: List<String>): Computer {
            val all = lines.mapNotNull { line -> Address.parse(line.substringAfter(" "))?.let { line.substringBefore(" ") to it } }
            val sources = Source.entries.associateBy { it.name.lowercase() }
            return Computer(
                fingerprint,
                authority,
                all.filter { it.first != "removed" }.map { Place(it.second, sources[it.first] ?: Source.TOLD) },
                all.filter { it.first == "removed" }.map { it.second }.toSet(),
            )
        }
    }
}
